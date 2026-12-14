//! Installed application inventory from every source, merged into one list.

use std::collections::HashMap;

use raze_core::model::{Arch, Hive, InstalledApp, Source};
use raze_core::text::{base_name, squash};

use crate::{adapters, reg};

/// Options for [`list`].
#[derive(Debug, Clone, Copy)]
pub struct ListOptions {
    /// Include system components, updates and hotfixes.
    pub include_system: bool,
    /// Query package managers (WinGet, Chocolatey, Scoop) and MSIX packages. Slower.
    pub include_packages: bool,
}

impl Default for ListOptions {
    fn default() -> Self {
        ListOptions {
            include_system: false,
            include_packages: true,
        }
    }
}

/// Everything installed on this machine, sorted by name.
pub fn list(opts: ListOptions) -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    collect_uninstall_key(&mut apps, reg::UNINSTALL_64, Hive::Hklm, Arch::X64, None);
    collect_uninstall_key(&mut apps, reg::UNINSTALL_32, Hive::Hklm, Arch::X86, None);
    collect_uninstall_key(&mut apps, reg::UNINSTALL_USER, Hive::Hkcu, Arch::Any, None);

    // Other users whose hives are loaded (multi-user machines, fast user switching).
    for sid in reg::other_user_sids() {
        let path = format!(r"HKU\{sid}\Software\Microsoft\Windows\CurrentVersion\Uninstall");
        collect_uninstall_key(&mut apps, &path, Hive::Hku, Arch::Any, Some(sid));
    }

    if !opts.include_system {
        apps.retain(|a| !a.system_component);
    }
    dedupe(&mut apps);

    if opts.include_packages {
        let mut managed = Vec::new();
        managed.extend(adapters::winget());
        managed.extend(adapters::chocolatey());
        managed.extend(adapters::scoop());
        merge_managed(&mut apps, managed);
        apps.extend(adapters::msix());
    }

    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    apps
}

fn collect_uninstall_key(
    out: &mut Vec<InstalledApp>,
    base: &str,
    hive: Hive,
    view: Arch,
    sid: Option<String>,
) {
    for sub in reg::subkeys(base) {
        let path = format!(r"{base}\{sub}");
        if let Some(app) = read_entry(&path, &sub, hive, view, sid.clone()) {
            out.push(app);
        }
    }
}

/// Read one `Uninstall\<key>` entry. `None` when it has no display name (not a real app).
pub fn read_entry(
    path: &str,
    key_name: &str,
    hive: Hive,
    view: Arch,
    sid: Option<String>,
) -> Option<InstalledApp> {
    let k = reg::open(path).ok()?;
    let name = reg::string(&k, "DisplayName")?;
    let release = reg::string(&k, "ReleaseType")
        .unwrap_or_default()
        .to_lowercase();
    let system_component = reg::dword(&k, "SystemComponent") == Some(1)
        || reg::string(&k, "ParentKeyName").is_some()
        || release.contains("update")
        || release.contains("hotfix");
    let install_date = reg::string(&k, "InstallDate").and_then(|d| normalise_date(&d));
    let size_bytes = reg::dword(&k, "EstimatedSize").map(|kb| kb as u64 * 1024);
    let icon_path = reg::string(&k, "DisplayIcon").map(|s| {
        let s = s.trim_matches('"');
        s.rsplit_once(',')
            .map(|(p, _)| p.to_string())
            .unwrap_or_else(|| s.to_string())
    });
    let install_location = reg::string(&k, "InstallLocation")
        .map(|l| l.trim_matches('"').to_string())
        .filter(|l| !l.is_empty());
    let hive_label = match hive {
        Hive::Hklm => "HKLM",
        Hive::Hkcu => "HKCU",
        Hive::Hku => "HKU",
    };
    Some(InstalledApp {
        id: format!("win32:{hive_label}:{view}:{key_name}"),
        name,
        version: reg::string(&k, "DisplayVersion"),
        publisher: reg::string(&k, "Publisher"),
        install_date,
        install_location,
        uninstall_command: reg::string(&k, "UninstallString"),
        quiet_uninstall_command: reg::string(&k, "QuietUninstallString"),
        size_bytes,
        arch: view,
        source: Source::Registry {
            hive,
            view,
            key: path.to_string(),
        },
        icon_path,
        system_component,
        user_scope: sid,
        managed_by: None,
    })
}

/// `20261102` -> `2026-11-02`. Other formats vendors write (`11/2/2026`) are best-effort.
pub fn normalise_date(raw: &str) -> Option<String> {
    let d: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if raw.len() == 8 && d.len() == 8 {
        return Some(format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..8]));
    }
    let parts: Vec<&str> = raw.split(['/', '-', '.']).collect();
    if parts.len() == 3 {
        let (a, b, c) = (parts[0], parts[1], parts[2]);
        if a.len() == 4 {
            return Some(format!("{a}-{b:0>2}-{c:0>2}"));
        }
        if c.len() == 4 {
            return Some(format!("{c}-{a:0>2}-{b:0>2}"));
        }
    }
    None
}

/// MSI products sometimes appear in both views or under several keys; keep one row per
/// (name, version, publisher), preferring the entry with the most information.
fn dedupe(apps: &mut Vec<InstalledApp>) {
    let mut best: HashMap<(String, Option<String>, Option<String>), usize> = HashMap::new();
    let mut keep = vec![true; apps.len()];
    let richness = |a: &InstalledApp| {
        a.install_location.is_some() as u8
            + a.size_bytes.is_some() as u8
            + a.uninstall_command.is_some() as u8
    };
    for (i, a) in apps.iter().enumerate() {
        let key = (
            a.name.to_lowercase(),
            a.version.clone(),
            a.publisher.clone(),
        );
        match best.get(&key) {
            Some(&j) if richness(&apps[j]) >= richness(a) => keep[i] = false,
            Some(&j) => {
                keep[j] = false;
                best.insert(key, i);
            }
            None => {
                best.insert(key, i);
            }
        }
    }
    let mut i = 0;
    apps.retain(|_| {
        i += 1;
        keep[i - 1]
    });
}

/// Attach package-manager records to the registry entries they manage; keep unmatched ones
/// (e.g. portable Scoop apps) as their own rows.
fn merge_managed(apps: &mut Vec<InstalledApp>, managed: Vec<InstalledApp>) {
    for m in managed {
        let m_sq = squash(&base_name(m.name.trim_end_matches('…')));
        let hit = apps.iter_mut().find(|a| {
            if a.managed_by.is_some() {
                return false;
            }
            let a_sq = squash(&base_name(&a.name));
            m_sq.len() >= 3 && (a_sq == m_sq || (m.name.ends_with('…') && a_sq.starts_with(&m_sq)))
        });
        match hit {
            Some(a) => a.managed_by = Some(m.source),
            None if matches!(m.source, Source::Scoop { .. }) => apps.push(m),
            None => {}
        }
    }
}

/// Find the installed app that owns a file: hunter mode. Matches the deepest install folder
/// containing the path, then falls back to the executable named in the uninstall command.
pub fn owner_of<'a>(apps: &'a [InstalledApp], file: &std::path::Path) -> Option<&'a InstalledApp> {
    let target = file.to_string_lossy().to_lowercase().replace('/', "\\");
    apps.iter()
        .filter_map(|a| {
            let loc = a.install_location.as_deref()?.to_lowercase();
            let loc = loc.trim_end_matches('\\');
            (loc.len() > 3 && (target == loc || target.starts_with(&format!("{loc}\\"))))
                .then_some((loc.len(), a))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, a)| a)
        .or_else(|| {
            let parent = file.parent()?.to_string_lossy().to_lowercase();
            apps.iter().find(|a| {
                [&a.uninstall_command, &a.icon_path]
                    .into_iter()
                    .flatten()
                    .any(|c| c.to_lowercase().replace('/', "\\").contains(&parent))
            })
        })
}

/// CSV of the app list with a UTF-8 BOM so Excel shows non-ASCII names correctly.
pub fn to_csv(apps: &[InstalledApp]) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut out = String::from("\u{feff}Name,Version,Publisher,Size (bytes),Installed,Architecture,Source,Folder,Uninstall command\r\n");
    for a in apps {
        let row = [
            q(&a.name),
            q(a.version.as_deref().unwrap_or("")),
            q(a.publisher.as_deref().unwrap_or("")),
            a.size_bytes.map(|b| b.to_string()).unwrap_or_default(),
            q(a.install_date.as_deref().unwrap_or("")),
            a.arch.to_string(),
            a.source.label().to_string(),
            q(a.install_location.as_deref().unwrap_or("")),
            q(a.uninstall_command.as_deref().unwrap_or("")),
        ];
        out.push_str(&row.join(","));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_fields() {
        let a = crate::leftovers::synthetic_app("Say \"hi\", app", None, None);
        let csv = to_csv(&[a]);
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("\"Say \"\"hi\"\", app\""));
    }

    #[test]
    fn dates() {
        assert_eq!(normalise_date("20261102").as_deref(), Some("2026-11-02"));
        assert_eq!(normalise_date("11/2/2026").as_deref(), Some("2026-11-02"));
        assert_eq!(normalise_date("2026-1-5").as_deref(), Some("2026-01-05"));
        assert_eq!(normalise_date("garbage"), None);
    }

    #[test]
    fn lists_real_apps_without_panicking() {
        let apps = list(ListOptions {
            include_system: false,
            include_packages: false,
        });
        // Any Windows machine running these tests has at least one registered app.
        assert!(!apps.is_empty());
        assert!(apps.iter().all(|a| !a.name.is_empty()));
    }
}
