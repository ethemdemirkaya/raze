//! Windows leftover scan: filesystem roots, registry, services, scheduled tasks and autoruns,
//! fed through `raze_core::scan::rank`.

use std::path::PathBuf;

use raze_core::leftover::{Leftover, TraceKind};
use raze_core::model::{Depth, InstalledApp, Source};
use raze_core::scan::{fs_candidates, name_related, rank, Found, ScanRoot};
use raze_core::scoring::Fingerprint;
use raze_core::text::squash;

use crate::{reg, sys, tasks};

/// Folders whose children are checked for traces, for the current user (and, when elevated and
/// `all_users` is set, every profile on the machine).
pub fn scan_roots(depth: Depth, all_users: bool) -> Vec<ScanRoot> {
    let mut roots = Vec::new();
    let mut add = |p: Option<PathBuf>, d: usize| {
        if let Some(p) = p.filter(|p| p.is_dir()) {
            roots.push(ScanRoot::new(p, d));
        }
    };
    add(sys::env_path("ProgramFiles"), 1);
    add(sys::env_path("ProgramFiles(x86)"), 1);
    add(sys::env_path("ProgramW6432"), 1);
    add(sys::env_path("CommonProgramFiles"), 1);
    add(sys::env_path("CommonProgramFiles(x86)"), 1);
    add(sys::env_path("ProgramData"), 1);
    add(
        sys::env_path("ProgramData").map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs")),
        1,
    );
    if let Some(pub_) = sys::env_path("PUBLIC") {
        add(Some(pub_.join("Desktop")), 1);
    }

    let mut profiles: Vec<PathBuf> = vec![];
    if all_users && sys::is_elevated() {
        profiles.extend(
            reg::user_profiles()
                .into_iter()
                .map(|(_, p)| PathBuf::from(p)),
        );
    }
    if let Some(me) = sys::env_path("USERPROFILE") {
        if !profiles.iter().any(|p| p.eq(&me)) {
            profiles.push(me);
        }
    }
    for home in profiles {
        add(Some(home.join(r"AppData\Roaming")), 1);
        add(Some(home.join(r"AppData\Local")), 1);
        add(Some(home.join(r"AppData\LocalLow")), 1);
        add(Some(home.join(r"AppData\Local\Programs")), 1);
        add(
            Some(home.join(r"AppData\Roaming\Microsoft\Windows\Start Menu\Programs")),
            1,
        );
        add(Some(home.join("Desktop")), 1);
        add(Some(home.join(r"AppData\Local\Temp")), 1);
        if depth == Depth::Advanced {
            add(Some(home.join("Documents")), 1);
            add(
                Some(home.join(r"AppData\Local\VirtualStore\Program Files")),
                1,
            );
            add(
                Some(home.join(r"AppData\Local\VirtualStore\Program Files (x86)")),
                1,
            );
        }
    }
    roots
}

/// Registry keys whose children are name-checked: (key, descend-into-publisher?).
fn registry_roots(depth: Depth) -> Vec<String> {
    let mut r = vec![
        r"HKLM\SOFTWARE".to_string(),
        r"HKLM\SOFTWARE\WOW6432Node".to_string(),
        r"HKCU\Software".to_string(),
    ];
    for sid in reg::other_user_sids() {
        r.push(format!(r"HKU\{sid}\Software"));
    }
    if depth == Depth::Advanced {
        r.push(r"HKCU\Software\Classes".into());
        r.push(r"HKLM\SOFTWARE\Classes\Applications".into());
        r.push(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths".into());
    }
    r
}

fn registry_candidates(fp: &Fingerprint, app: &InstalledApp, depth: Depth, out: &mut Vec<Found>) {
    // The app's own uninstall entry, if the vendor uninstaller left it behind.
    if let Source::Registry { key, .. } = &app.source {
        if reg::exists(key) {
            let mut f = Found::new(TraceKind::RegistryKey, key.clone());
            f.candidate.references = fp.install_location.iter().cloned().collect();
            f.candidate.display_name = Some(app.name.clone());
            out.push(f);
        }
    }

    for root in registry_roots(depth) {
        for name in reg::subkeys(&root) {
            if !name_related(fp, &name) {
                continue;
            }
            let path = format!(r"{root}\{name}");
            out.push(Found::new(TraceKind::RegistryKey, path.clone()));
            // Publisher key: look one level inside for the product key.
            if fp.publisher_squashed.as_deref() == Some(squash(&name).as_str()) {
                for child in reg::subkeys(&path) {
                    if name_related(fp, &child) {
                        out.push(Found::new(
                            TraceKind::RegistryKey,
                            format!(r"{path}\{child}"),
                        ));
                    }
                }
            }
        }
    }

    if depth >= Depth::Moderate {
        autorun_values(fp, out);
    }
    if depth == Depth::Advanced {
        values_pointing_into(
            fp,
            r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache",
            out,
        );
        values_pointing_into(
            fp,
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\SharedDLLs",
            out,
        );
        values_pointing_into(
            fp,
            r"HKLM\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules",
            out,
        );
        values_pointing_into(
            fp,
            r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store",
            out,
        );
    }
}

pub const RUN_KEYS: &[&str] = &[
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce",
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce",
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce",
];

fn autorun_values(fp: &Fingerprint, out: &mut Vec<Found>) {
    for key in RUN_KEYS {
        let Ok(k) = reg::open(key) else { continue };
        for (name, v) in reg::values(&k) {
            let data = reg::render(&v);
            let lower = data.to_lowercase();
            let related = name_related(fp, &name)
                || fp
                    .install_location
                    .as_ref()
                    .is_some_and(|l| lower.contains(l.as_str()))
                || fp.executables.iter().any(|e| lower.contains(e.as_str()));
            if !related {
                continue;
            }
            let mut f = Found::new(TraceKind::Startup, key.to_string());
            f.value = Some(name.clone());
            f.candidate.display_name = Some(name);
            f.candidate.references = vec![data];
            // Score against the value name, not the key: put the name in the path's leaf.
            f.candidate.path = format!(r"{key}\{}", f.value.as_deref().unwrap_or(""));
            out.push(f);
        }
    }
}

/// Values in `key` whose *name or data* points into the app's install folder.
fn values_pointing_into(fp: &Fingerprint, key: &str, out: &mut Vec<Found>) {
    let Some(loc) = &fp.install_location else {
        return;
    };
    let Ok(k) = reg::open(key) else { return };
    for (name, v) in reg::values(&k) {
        let data = reg::render(&v);
        let hit = name.to_lowercase().contains(loc.as_str())
            || data.to_lowercase().contains(loc.as_str());
        if hit {
            let mut f = Found::new(TraceKind::RegistryValue, key.to_string());
            f.value = Some(name.clone());
            f.candidate.path = key.to_string();
            f.candidate.references = vec![name, data];
            out.push(f);
        }
    }
}

fn service_candidates(fp: &Fingerprint, out: &mut Vec<Found>) {
    let base = r"HKLM\SYSTEM\CurrentControlSet\Services";
    for name in reg::subkeys(base) {
        let Ok(k) = reg::open(&format!(r"{base}\{name}")) else {
            continue;
        };
        // Only Win32 services (own/shared process), not drivers.
        let ty = reg::dword(&k, "Type").unwrap_or(0);
        if ty & 0x30 == 0 {
            continue;
        }
        let image = reg::string(&k, "ImagePath")
            .map(|p| sys::expand_env(&p))
            .unwrap_or_default();
        let display = reg::string(&k, "DisplayName");
        let related = name_related(fp, &name)
            || display.as_deref().is_some_and(|d| name_related(fp, d))
            || fp
                .install_location
                .as_ref()
                .is_some_and(|l| image.to_lowercase().contains(l.as_str()));
        if !related {
            continue;
        }
        let mut f = Found::new(TraceKind::Service, name);
        f.candidate.references = vec![image];
        f.candidate.display_name = display;
        out.push(f);
    }
}

fn task_candidates(fp: &Fingerprint, out: &mut Vec<Found>) {
    for t in tasks::list() {
        let leaf = t.path.rsplit('\\').next().unwrap_or(&t.path).to_string();
        let related = name_related(fp, &leaf)
            || fp
                .install_location
                .as_ref()
                .is_some_and(|l| t.command.to_lowercase().contains(l.as_str()))
            || fp
                .executables
                .iter()
                .any(|e| t.command.to_lowercase().contains(e.as_str()));
        if related {
            let mut f = Found::new(TraceKind::ScheduledTask, t.path.clone());
            f.candidate.references = vec![t.command.clone()];
            out.push(f);
        }
    }
}

/// Full leftover scan for one app, after (or instead of) its uninstaller ran.
///
/// `others` are all *other* installed apps, for sibling correlation.
pub fn scan(
    app: &InstalledApp,
    others: &[InstalledApp],
    depth: Depth,
    all_users: bool,
) -> Vec<Leftover> {
    let fp = Fingerprint::of(app);
    let other_fps: Vec<Fingerprint> = others
        .iter()
        .filter(|o| o.id != app.id)
        .map(Fingerprint::of)
        .collect();

    let t = std::time::Instant::now();
    let mut found = fs_candidates(&fp, &scan_roots(depth, all_users), depth);
    tracing::debug!("scan: files {:?}", t.elapsed());
    registry_candidates(&fp, app, depth, &mut found);
    tracing::debug!("scan: registry {:?}", t.elapsed());
    if depth >= Depth::Moderate {
        service_candidates(&fp, &mut found);
        tracing::debug!("scan: services {:?}", t.elapsed());
        task_candidates(&fp, &mut found);
        tracing::debug!("scan: tasks {:?}", t.elapsed());
    }
    let mut leftovers = rank(found, &fp, &other_fps, depth);
    tracing::debug!("scan: rank {:?}", t.elapsed());
    // Startup entries were scored with a synthetic `<key>\<value>` path; restore the real key.
    for l in &mut leftovers {
        if l.kind == TraceKind::Startup {
            if let Some(v) = &l.value {
                if let Some(stripped) = l.path.strip_suffix(&format!(r"\{v}")) {
                    l.path = stripped.to_string();
                }
            }
        }
    }
    // Uninstall entries belong to exactly one product each (including hidden system components
    // that never appear in the app list): only the target's own entry may be offered.
    let own_key = fp.uninstall_key.clone().unwrap_or_default();
    leftovers.retain(|l| {
        let p = l.path.to_lowercase();
        let under_uninstall = p.contains(r"\currentversion\uninstall\");
        !(l.kind == TraceKind::RegistryKey && under_uninstall && p != own_key)
    });
    prune_publisher_containers(&mut leftovers, &fp);
    fold_into_selected_parents(&mut leftovers);
    leftovers
}

/// Drop items that a selected folder or key already covers (sizes would be counted twice).
pub fn fold_into_selected_parents(items: &mut Vec<Leftover>) {
    let parents: Vec<(TraceKind, String)> = items
        .iter()
        .filter(|l| l.selected && matches!(l.kind, TraceKind::Folder | TraceKind::RegistryKey))
        .map(|l| (l.kind, l.path.to_lowercase()))
        .collect();
    items.retain(|l| {
        let p = l.path.to_lowercase();
        !parents.iter().any(|(k, pp)| {
            let family = if *k == TraceKind::Folder {
                matches!(
                    l.kind,
                    TraceKind::Folder | TraceKind::File | TraceKind::Shortcut
                )
            } else {
                l.kind.is_registry()
            };
            family && p.starts_with(&format!("{pp}\\"))
        })
    });
}

/// Publisher folders and keys (`Program Files\Adobe`, `HKCU\Software\Adobe`) hold other
/// products too. Offer one only when everything inside it is already selected for removal,
/// i.e. it would be left empty; then removing it is safe and it is preselected. Otherwise drop it.
fn prune_publisher_containers(items: &mut Vec<Leftover>, fp: &Fingerprint) {
    let Some(publisher) = fp.publisher_squashed.as_deref() else {
        return;
    };
    let selected: Vec<(TraceKind, String)> = items
        .iter()
        .filter(|l| l.selected)
        .map(|l| (l.kind, l.path.to_lowercase()))
        .collect();
    let covered = |kind: TraceKind, child: &str| {
        let c = child.to_lowercase();
        selected.iter().any(|(k, p)| {
            let family = if kind == TraceKind::Folder {
                matches!(k, TraceKind::Folder | TraceKind::File | TraceKind::Shortcut)
            } else {
                *k == TraceKind::RegistryKey
            };
            family && (c == *p || c.starts_with(&format!("{p}\\")))
        })
    };
    items.retain_mut(|l| {
        if !matches!(l.kind, TraceKind::Folder | TraceKind::RegistryKey) {
            return true;
        }
        let leaf = l
            .path
            .trim_end_matches('\\')
            .rsplit('\\')
            .next()
            .unwrap_or("");
        if squash(leaf) != publisher {
            return true;
        }
        let children: Vec<String> = if l.kind == TraceKind::Folder {
            std::fs::read_dir(&l.path)
                .map(|rd| {
                    rd.flatten()
                        .map(|e| e.path().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            reg::subkeys(&l.path)
                .into_iter()
                .map(|k| format!("{}\\{k}", l.path))
                .collect()
        };
        if children.iter().all(|c| covered(l.kind, c)) {
            l.selected = true;
            l.reasons
                .push("publisher folder that will be empty after removal".into());
            true
        } else {
            false
        }
    });
}

/// A synthetic app for forced removal of something with no (or a broken) uninstall entry:
/// the user gives a name and optionally a folder.
pub fn synthetic_app(name: &str, folder: Option<&str>, publisher: Option<&str>) -> InstalledApp {
    use raze_core::model::{Arch, Hive};
    InstalledApp {
        id: format!("forced:{name}"),
        name: name.to_string(),
        version: None,
        publisher: publisher.map(str::to_string),
        install_date: None,
        install_location: folder.map(str::to_string),
        uninstall_command: None,
        quiet_uninstall_command: None,
        size_bytes: None,
        arch: Arch::Any,
        source: Source::Registry {
            hive: Hive::Hklm,
            view: Arch::Any,
            key: String::new(),
        },
        icon_path: None,
        system_component: false,
        user_scope: None,
        managed_by: None,
    }
}
