//! Junk cleaner, browser cleaner, privacy sweep and evidence remover.
//!
//! Every target is declarative: a folder plus a filter. `plan` lists exactly what would be
//! removed (that list *is* the dry run); `execute` removes exactly that list, nothing more.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{reg, sys};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Junk,
    Browser,
    Privacy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Target {
    pub id: &'static str,
    pub group: Group,
    pub label: &'static str,
    pub detail: &'static str,
    /// Off by default: signs you out, loses history, or needs a deliberate choice.
    pub opt_in: bool,
    pub needs_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedItem {
    pub target: &'static str,
    pub path: String,
    pub size_bytes: u64,
    /// Registry value name, for registry-backed privacy targets.
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Result {
    pub removed: u64,
    pub bytes: u64,
    pub failed: Vec<String>,
}

/// The catalogue. Order is the display order.
pub const TARGETS: &[Target] = &[
    Target {
        id: "user-temp",
        group: Group::Junk,
        label: "Your temp folder",
        detail: "Files programs left in %TEMP%. Items in use are skipped.",
        opt_in: false,
        needs_admin: false,
    },
    Target {
        id: "windows-temp",
        group: Group::Junk,
        label: "Windows temp folder",
        detail: "C:\\Windows\\Temp.",
        opt_in: false,
        needs_admin: true,
    },
    Target {
        id: "crash-dumps",
        group: Group::Junk,
        label: "Crash dumps",
        detail: "Memory dumps from crashed programs.",
        opt_in: false,
        needs_admin: false,
    },
    Target {
        id: "error-reports",
        group: Group::Junk,
        label: "Windows error reports",
        detail: "Queued and archived WER reports.",
        opt_in: false,
        needs_admin: false,
    },
    Target {
        id: "thumbnail-cache",
        group: Group::Junk,
        label: "Thumbnail cache",
        detail: "Rebuilt automatically. Explorer may hold some files open.",
        opt_in: false,
        needs_admin: false,
    },
    Target {
        id: "installer-leftovers",
        group: Group::Junk,
        label: "Installer leftovers",
        detail: "Downloaded installer caches in %LOCALAPPDATA%\\Package Cache older than 30 days.",
        opt_in: true,
        needs_admin: false,
    },
    Target {
        id: "delivery-optimization",
        group: Group::Junk,
        label: "Delivery Optimization cache",
        detail: "Windows Update peer cache.",
        opt_in: false,
        needs_admin: true,
    },
    Target {
        id: "chromium-cache",
        group: Group::Browser,
        label: "Chrome, Edge, Brave, Vivaldi, Opera: cache",
        detail: "Page, code and GPU caches. Close the browser first.",
        opt_in: false,
        needs_admin: false,
    },
    Target {
        id: "firefox-cache",
        group: Group::Browser,
        label: "Firefox: cache",
        detail: "cache2 for every profile.",
        opt_in: false,
        needs_admin: false,
    },
    Target {
        id: "chromium-cookies",
        group: Group::Browser,
        label: "Chromium browsers: cookies",
        detail: "Signs you out of every site.",
        opt_in: true,
        needs_admin: false,
    },
    Target {
        id: "chromium-history",
        group: Group::Browser,
        label: "Chromium browsers: history",
        detail: "Browsing and download history.",
        opt_in: true,
        needs_admin: false,
    },
    Target {
        id: "firefox-cookies",
        group: Group::Browser,
        label: "Firefox: cookies",
        detail: "Signs you out of every site.",
        opt_in: true,
        needs_admin: false,
    },
    Target {
        id: "firefox-history",
        group: Group::Browser,
        label: "Firefox: history",
        detail: "places.sqlite also holds bookmarks; Firefox restores them from its backups.",
        opt_in: true,
        needs_admin: false,
    },
    Target {
        id: "recent-docs",
        group: Group::Privacy,
        label: "Recent items",
        detail: "Shortcuts in the Recent folder and Explorer's RecentDocs list.",
        opt_in: false,
        needs_admin: false,
    },
    Target {
        id: "jump-lists",
        group: Group::Privacy,
        label: "Jump lists",
        detail: "Recent and pinned items on taskbar jump lists (pins are lost too).",
        opt_in: true,
        needs_admin: false,
    },
    Target {
        id: "run-history",
        group: Group::Privacy,
        label: "Run dialog and Explorer address history",
        detail: "RunMRU and TypedPaths.",
        opt_in: false,
        needs_admin: false,
    },
    Target {
        id: "prefetch",
        group: Group::Privacy,
        label: "Prefetch",
        detail:
            "Records of which programs ran. Windows rebuilds it; the next boot is slightly slower.",
        opt_in: true,
        needs_admin: true,
    },
    Target {
        id: "event-logs",
        group: Group::Privacy,
        label: "Event logs",
        detail: "Clears Application, System and Setup logs. Security needs a deliberate choice.",
        opt_in: true,
        needs_admin: true,
    },
];

pub fn target(id: &str) -> Option<&'static Target> {
    TARGETS.iter().find(|t| t.id == id)
}

const CHROMIUM_ROOTS: &[&str] = &[
    r"Google\Chrome\User Data",
    r"Microsoft\Edge\User Data",
    r"BraveSoftware\Brave-Browser\User Data",
    r"Vivaldi\User Data",
    r"Chromium\User Data",
];

fn local() -> Option<PathBuf> {
    sys::env_path("LOCALAPPDATA")
}
fn roaming() -> Option<PathBuf> {
    sys::env_path("APPDATA")
}

/// Chromium profile folders: `Default`, `Profile 1`, ... plus Opera's single-profile layout.
fn chromium_profiles() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(l) = local() {
        for r in CHROMIUM_ROOTS {
            let root = l.join(r);
            for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n == "Default" || n.starts_with("Profile ") || n == "Guest Profile" {
                    out.push(e.path());
                }
            }
        }
    }
    if let Some(r) = roaming() {
        for opera in [
            r"Opera Software\Opera Stable",
            r"Opera Software\Opera GX Stable",
        ] {
            if r.join(opera).is_dir() {
                out.push(r.join(opera));
            }
        }
    }
    out
}

fn firefox_profiles(base: Option<PathBuf>) -> Vec<PathBuf> {
    base.map(|b| b.join(r"Mozilla\Firefox\Profiles"))
        .and_then(|p| std::fs::read_dir(p).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

/// Files and folders a target covers.
fn paths_for(id: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    let windir = sys::env_path("SystemRoot").unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    match id {
        "user-temp" => v.extend(children(&std::env::temp_dir())),
        "windows-temp" => v.extend(children(&windir.join("Temp"))),
        "crash-dumps" => {
            if let Some(l) = local() {
                v.extend(children(&l.join("CrashDumps")));
            }
        }
        "error-reports" => {
            for base in [local().map(|l| l.join(r"Microsoft\Windows\WER")), sys::env_path("ProgramData").map(|p| p.join(r"Microsoft\Windows\WER"))]
                .into_iter()
                .flatten()
            {
                v.extend(children(&base.join("ReportArchive")));
                v.extend(children(&base.join("ReportQueue")));
            }
        }
        "thumbnail-cache" => {
            if let Some(l) = local() {
                v.extend(children(&l.join(r"Microsoft\Windows\Explorer")).into_iter().filter(|p| {
                    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    (n.starts_with("thumbcache_") || n.starts_with("iconcache_")) && n.ends_with(".db")
                }));
            }
        }
        "installer-leftovers" => {
            if let Some(l) = local() {
                let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(30 * 86_400);
                v.extend(children(&l.join("Package Cache")).into_iter().filter(|p| {
                    p.metadata().and_then(|m| m.modified()).map(|t| t < cutoff).unwrap_or(false)
                }));
            }
        }
        "delivery-optimization" => v.extend(children(&windir.join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache"))),
        "chromium-cache" => {
            for p in chromium_profiles() {
                for sub in ["Cache", "Code Cache", "GPUCache", r"Service Worker\CacheStorage", "DawnGraphiteCache", "DawnWebGPUCache"] {
                    v.extend(children(&p.join(sub)));
                }
            }
            if let Some(l) = local() {
                for r in CHROMIUM_ROOTS {
                    v.extend(children(&l.join(r).join("ShaderCache")));
                    v.extend(children(&l.join(r).join("GrShaderCache")));
                }
            }
        }
        "firefox-cache" => {
            for p in firefox_profiles(local()) {
                v.extend(children(&p.join("cache2")));
                v.extend(children(&p.join("startupCache")));
            }
        }
        "chromium-cookies" => {
            for p in chromium_profiles() {
                for f in [r"Network\Cookies", r"Network\Cookies-journal", "Cookies", "Cookies-journal"] {
                    v.push(p.join(f));
                }
            }
        }
        "chromium-history" => {
            for p in chromium_profiles() {
                for f in ["History", "History-journal", "Visited Links", "Top Sites", "Top Sites-journal"] {
                    v.push(p.join(f));
                }
            }
        }
        "firefox-cookies" => {
            for p in firefox_profiles(roaming()) {
                v.push(p.join("cookies.sqlite"));
                v.push(p.join("cookies.sqlite-wal"));
            }
        }
        "firefox-history" => {
            for p in firefox_profiles(roaming()) {
                v.push(p.join("places.sqlite"));
                v.push(p.join("places.sqlite-wal"));
                v.push(p.join("formhistory.sqlite"));
            }
        }
        "recent-docs" => {
            if let Some(r) = roaming() {
                v.extend(children(&r.join(r"Microsoft\Windows\Recent")).into_iter().filter(|p| p.is_file()));
            }
        }
        "jump-lists" => {
            if let Some(r) = roaming() {
                v.extend(children(&r.join(r"Microsoft\Windows\Recent\AutomaticDestinations")));
                v.extend(children(&r.join(r"Microsoft\Windows\Recent\CustomDestinations")));
            }
        }
        "prefetch" => v.extend(children(&windir.join("Prefetch")).into_iter().filter(|p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pf"))
        })),
        _ => {}
    }
    v.retain(|p| p.exists());
    v
}

/// Registry keys a privacy target clears: every value (and subkey) inside them.
fn registry_for(id: &str) -> Vec<String> {
    match id {
        "recent-docs" => {
            vec![r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\RecentDocs".into()]
        }
        "run-history" => vec![
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\RunMRU".into(),
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\TypedPaths".into(),
        ],
        "office-mru" => office_mru_keys(),
        _ => vec![],
    }
}

/// `HKCU\Software\Microsoft\Office\<version>\<app>\{File,Place} MRU`, including the
/// per-account `User MRU\<id>\...` lists newer Office versions use.
fn office_mru_keys() -> Vec<String> {
    let base = r"HKCU\Software\Microsoft\Office";
    let mut out = Vec::new();
    for ver in reg::subkeys(base)
        .into_iter()
        .filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()))
    {
        for app in reg::subkeys(&format!(r"{base}\{ver}")) {
            let app_key = format!(r"{base}\{ver}\{app}");
            for list in ["File MRU", "Place MRU"] {
                let k = format!(r"{app_key}\{list}");
                if reg::exists(&k) {
                    out.push(k);
                }
            }
            for user in reg::subkeys(&format!(r"{app_key}\User MRU")) {
                for list in ["File MRU", "Place MRU"] {
                    let k = format!(r"{app_key}\User MRU\{user}\{list}");
                    if reg::exists(&k) {
                        out.push(k);
                    }
                }
            }
        }
    }
    out
}

const EVENT_LOGS: &[&str] = &["Application", "System", "Setup"];

fn children(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}

/// What `execute` would remove for these targets. This is the dry run.
///
/// Targets are measured in parallel, and so are the entries inside each target: a 20 GB temp
/// folder with thousands of children is the slow case, and it spreads over every core.
pub fn plan(ids: &[&str]) -> Vec<PlannedItem> {
    use rayon::prelude::*;
    let mut out: Vec<PlannedItem> = ids
        .par_iter()
        .filter_map(|id| target(id))
        .flat_map(|t| plan_target(t).into_par_iter())
        .collect();
    // Stable output regardless of thread scheduling.
    let order = |id: &str| ids.iter().position(|x| *x == id).unwrap_or(usize::MAX);
    out.sort_by(|a, b| {
        order(a.target)
            .cmp(&order(b.target))
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.value.cmp(&b.value))
    });
    out
}

/// Plan one target.
pub fn plan_target(t: &'static Target) -> Vec<PlannedItem> {
    use rayon::prelude::*;
    let mut out: Vec<PlannedItem> = paths_for(t.id)
        .into_par_iter()
        .map(|p| PlannedItem {
            target: t.id,
            size_bytes: crate::fastsize::size_of(&p),
            path: p.to_string_lossy().into(),
            value: None,
        })
        .collect();
    for key in registry_for(t.id) {
        let key = key.as_str();
        if let Ok(k) = reg::open(key) {
            for (name, _) in reg::values(&k) {
                out.push(PlannedItem {
                    target: t.id,
                    path: key.to_string(),
                    size_bytes: 0,
                    value: Some(name),
                });
            }
            for sub in k.enum_keys().filter_map(|r| r.ok()) {
                out.push(PlannedItem {
                    target: t.id,
                    path: format!(r"{key}\{sub}"),
                    size_bytes: 0,
                    value: None,
                });
            }
        }
    }
    if t.id == "event-logs" {
        for log in EVENT_LOGS {
            out.push(PlannedItem {
                target: t.id,
                path: format!("eventlog:{log}"),
                size_bytes: 0,
                value: None,
            });
        }
    }
    out
}

/// Remove exactly the planned items. Locked files are skipped and reported, never forced.
pub fn execute(items: &[PlannedItem]) -> Result {
    let mut r = Result {
        removed: 0,
        bytes: 0,
        failed: Vec::new(),
    };
    for it in items {
        let outcome: std::io::Result<()> = if let Some(log) = it.path.strip_prefix("eventlog:") {
            sys::run_capture("wevtutil.exe", &["cl", log]).and_then(|(ok, out)| {
                if ok {
                    Ok(())
                } else {
                    Err(std::io::Error::other(out.trim().to_string()))
                }
            })
        } else if it.path.starts_with("HKCU\\") || it.path.starts_with("HKLM\\") {
            match &it.value {
                Some(v) => reg::delete_value(&it.path, v),
                None => reg::delete_tree(&it.path),
            }
        } else {
            let p = Path::new(&it.path);
            if p.is_dir() {
                std::fs::remove_dir_all(p)
            } else {
                std::fs::remove_file(p)
            }
        };
        match outcome {
            Ok(()) => {
                r.removed += 1;
                r.bytes += it.size_bytes;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => r.failed.push(format!("{}: {e}", it.path)),
        }
    }
    r
}

/// Evidence remover: overwrite the free space of a volume so deleted files cannot be carved
/// back. Uses Windows' own `cipher /w`, which writes zeros, ones, then random data.
pub fn wipe_free_space(volume: &str) -> std::io::Result<String> {
    let dir = format!("{}\\", volume.trim_end_matches(['\\', '/']));
    let (ok, out) = sys::run_capture("cipher.exe", &[&format!("/w:{dir}")])?;
    if ok {
        Ok(out)
    } else {
        Err(std::io::Error::other(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_ids_are_unique_and_resolvable() {
        let mut ids: Vec<&str> = TARGETS.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), TARGETS.len());
        assert!(target("user-temp").is_some());
    }

    #[test]
    fn plan_only_lists_requested_targets() {
        let p = plan(&["thumbnail-cache", "recent-docs"]);
        assert!(p
            .iter()
            .all(|i| i.target == "thumbnail-cache" || i.target == "recent-docs"));
    }

    #[test]
    fn execute_removes_only_planned_items() {
        let m = raze_testkit::FakeMachine::new();
        let a = m.file("junk/a.tmp", 10);
        let b = m.file("junk/b.tmp", 20);
        let items = vec![PlannedItem {
            target: "user-temp",
            path: a.to_string_lossy().into(),
            size_bytes: 10,
            value: None,
        }];
        let r = execute(&items);
        assert_eq!((r.removed, r.bytes), (1, 10));
        assert!(!a.exists() && b.exists());
    }
}
