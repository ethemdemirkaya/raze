//! Orphan scan: folders and settings keys that no installed app owns any more.
//!
//! Looks one level deep in the places installers write (Program Files, ProgramData, AppData),
//! and keeps a folder only when no installed app is related to it, nothing running lives in it,
//! and it is not a known Windows or shared-runtime folder. What survives is a candidate for the
//! review screen, never removed without the user's say.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use raze_core::leftover::{is_protected, Leftover, TraceKind};
use raze_core::model::InstalledApp;
use raze_core::scan::name_related;
use raze_core::scoring::Fingerprint;

use crate::{reg, sys};

/// Shared, system or runtime folders that look ownerless but are not.
const KEEP: &[&str] = &[
    "microsoft",
    "windows",
    "common files",
    "internet explorer",
    "microsoft.net",
    "dotnet",
    "packages",
    "temp",
    "programs",
    "package cache",
    "windowsapps",
    "modifiablewindowsapps",
    "reference assemblies",
    "msbuild",
    "powershell",
    "windowspowershell",
    "uninstall information",
    "windows defender",
    "windows defender advanced threat protection",
    "windows nt",
    "windows mail",
    "windows media player",
    "windows photo viewer",
    "windows sidebar",
    "windows security",
    "ssh",
    "usoshared",
    "usoprivate",
    "softwaredistribution",
    "comms",
    "connecteddevicesplatform",
    "d3dscache",
    "crashdumps",
    "publishers",
    "peerdistrepub",
    "placeholdertilelogofolder",
    "virtualstore",
    "application data",
    "history",
    "temporary internet files",
    "desktop.ini",
    "regid.1991-06.com.microsoft",
    "nvidia",
    "nvidia corporation",
    "intel",
    "amd",
    "realtek",
    "pip",
    "npm",
    "npm-cache",
    "python",
    "microsoft help",
    "microsoft sdks",
    "microsoft sql server",
    "microsoft visual studio",
    "microsoft analysis services",
    "windows kits",
    "iis",
    "iis express",
    "mozilla",
    "google",
    "packages cache",
    "fontcache",
    "identities",
    "local settings",
    "sun",
    "oracle",
    "java",
    "nuget",
    "gtk",
    "llvm",
    "git",
    "docker",
    "wsl",
    "lxss",
    "openssh",
    "start menu",
    "templates",
    "documents",
    "desktop",
    "favorites",
    "default",
    "public",
    "all users",
    "default user",
    "chocolatey",
    "scoop",
    "winget",
    "squirreltemp",
    "isolatedstorage",
    "diagnostics",
    "identitynexusintegration",
    "elevateddiagnostics",
];

fn kept(name: &str) -> bool {
    let n = name.to_lowercase();
    KEEP.contains(&n.as_str())
        || n.starts_with("windows")
        || n.starts_with("microsoft")
        || n.starts_with('.')
        || n.starts_with('{')
        || n.starts_with("regid.")
}

fn roots() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "ProgramData"]
        .iter()
        .filter_map(|k| sys::env_path(k))
        .collect();
    if let Some(home) = sys::env_path("USERPROFILE") {
        for sub in [
            r"AppData\Roaming",
            r"AppData\Local",
            r"AppData\LocalLow",
            r"AppData\Local\Programs",
        ] {
            v.push(home.join(sub));
        }
    }
    v.dedup();
    v.into_iter().filter(|p| p.is_dir()).collect()
}

/// Folders that running programs live in, lowercase.
fn running_dirs() -> Vec<String> {
    let mut seen = HashSet::new();
    crate::uninstall::process_table()
        .into_iter()
        .filter_map(|(pid, _)| crate::hunter::process_image(pid))
        .filter_map(|p| p.parent().map(|d| d.to_string_lossy().to_lowercase()))
        .filter(|d| seen.insert(d.clone()))
        .collect()
}

/// Folders that services, drivers and startup entries point into, lowercase: in use even when
/// nothing from them is running right now.
fn referenced_dirs() -> Vec<String> {
    let mut v = Vec::new();
    let base = r"HKLM\SYSTEM\CurrentControlSet\Services";
    for name in reg::subkeys(base) {
        if let Ok(k) = reg::open(&format!(r"{base}\{name}")) {
            if let Some(img) = reg::string(&k, "ImagePath") {
                if let Some(c) = crate::uninstall::split_command(&img) {
                    v.push(c.program.to_lowercase());
                }
            }
        }
    }
    // COM servers (audio effects, shell extensions) load from their folder without running.
    for root in [
        r"HKLM\SOFTWARE\Classes\CLSID",
        r"HKLM\SOFTWARE\WOW6432Node\Classes\CLSID",
    ] {
        for clsid in reg::subkeys(root) {
            if let Ok(k) = reg::open(&format!(r"{root}\{clsid}\InprocServer32")) {
                if let Some(dll) = reg::string(&k, "") {
                    v.push(sys::expand_env(dll.trim_matches('"')).to_lowercase());
                }
            }
        }
    }
    for a in crate::startup::list() {
        if let Some(c) = crate::uninstall::split_command(&a.entry.command) {
            v.push(c.program.to_lowercase());
        }
    }
    v
}

/// Driver packages install without an uninstall entry and still matter.
fn holds_drivers(dir: &Path) -> bool {
    walkdir::WalkDir::new(dir)
        .max_depth(3)
        .into_iter()
        .filter_map(Result::ok)
        .take(5000)
        .any(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("sys") || x.eq_ignore_ascii_case("inf"))
        })
}

/// Newest modification time among a folder and its direct children.
fn last_touched(dir: &Path) -> Option<SystemTime> {
    let own = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().and_then(|m| m.modified()).ok())
        .chain(own)
        .max()
}

fn owned(fps: &[Fingerprint], name: &str, lower_path: &str) -> bool {
    fps.iter().any(|fp| {
        name_related(fp, name)
            || fp.install_location.as_deref().is_some_and(|l| {
                l == lower_path
                    || l.starts_with(&format!("{lower_path}\\"))
                    || lower_path.starts_with(&format!("{l}\\"))
            })
    })
}

/// Ownerless folders (and, at low confidence, ownerless keys under `HKCU\Software`).
pub fn scan(apps: &[InstalledApp]) -> Vec<Leftover> {
    use rayon::prelude::*;
    let fps: Vec<Fingerprint> = apps.iter().map(Fingerprint::of).collect();
    let running = running_dirs();
    let referenced = referenced_dirs();
    let now = SystemTime::now();
    let year = Duration::from_secs(365 * 86_400);
    let month = Duration::from_secs(30 * 86_400);

    let candidates: Vec<(PathBuf, String)> = roots()
        .iter()
        .flat_map(|root| {
            std::fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| (e.path(), e.file_name().to_string_lossy().to_string()))
                .collect::<Vec<_>>()
        })
        .filter(|(p, name)| {
            let lower = p.to_string_lossy().to_lowercase();
            !kept(name)
                && !is_protected(TraceKind::Folder, &p.to_string_lossy())
                && !owned(&fps, name, &lower)
                && !running
                    .iter()
                    .any(|d| d == &lower || d.starts_with(&format!("{lower}\\")))
                && !referenced
                    .iter()
                    .any(|r| r.starts_with(&format!("{lower}\\")))
        })
        .collect();

    let mut out: Vec<Leftover> = candidates
        .into_par_iter()
        .filter_map(|(path, _)| {
            let touched = last_touched(&path);
            let age = touched.and_then(|t| now.duration_since(t).ok());
            // Written to in the last month: something still uses it.
            if age.is_some_and(|a| a < month) || holds_drivers(&path) {
                return None;
            }
            let size = crate::fastsize::size_of(&path);
            let empty = std::fs::read_dir(&path)
                .map(|mut d| d.next().is_none())
                .unwrap_or(false);
            let (confidence, reason) = if empty {
                (90, "empty folder, no installed app owns it")
            } else if age.is_some_and(|a| a > year) {
                (60, "no installed app owns it; untouched for over a year")
            } else {
                (45, "no installed app owns it")
            };
            Some(Leftover {
                kind: TraceKind::Folder,
                path: path.to_string_lossy().into(),
                value: None,
                size_bytes: size,
                confidence,
                reasons: vec![reason.into()],
                // Only empty folders are preselected; everything else is the user's call.
                selected: empty,
            })
        })
        .collect();

    // Settings keys: only per-user ones, and never preselected. Vendors keep machine-wide keys
    // for drivers and shared components that have no uninstall entry.
    let base = r"HKCU\Software";
    for vendor in reg::subkeys(base) {
        let key = format!(r"{base}\{vendor}");
        let guid_like =
            vendor.len() >= 32 && vendor.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        if kept(&vendor)
            || guid_like
            || [
                "classes",
                "policies",
                "wow6432node",
                "clients",
                "appdatalow",
                "registeredapplications",
            ]
            .contains(&vendor.to_lowercase().as_str())
            || is_protected(TraceKind::RegistryKey, &key)
        {
            continue;
        }
        let vendor_owned = fps.iter().any(|fp| name_related(fp, &vendor));
        if vendor_owned {
            continue;
        }
        // A vendor key is ownerless only if none of its product subkeys is owned either.
        let products = reg::subkeys(&key);
        if products
            .iter()
            .any(|p| fps.iter().any(|fp| name_related(fp, p)))
        {
            continue;
        }
        out.push(Leftover {
            kind: TraceKind::RegistryKey,
            path: key,
            value: None,
            size_bytes: 0,
            confidence: 30,
            reasons: vec!["settings key with no matching installed app".into()],
            selected: false,
        });
    }
    out.sort_by(|a, b| {
        b.confidence
            .cmp(&a.confidence)
            .then(b.size_bytes.cmp(&a.size_bytes))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_and_shared_folders_are_kept() {
        for n in [
            "Microsoft",
            "Windows Defender",
            "Common Files",
            "Package Cache",
            ".cargo",
            "{1234}",
            "NVIDIA Corporation",
        ] {
            assert!(kept(n), "{n}");
        }
        assert!(!kept("OldTool"));
    }

    #[test]
    fn a_folder_inside_an_install_location_is_owned() {
        let mut app =
            crate::leftovers::synthetic_app("Thing Studio", Some(r"C:\Program Files\Thing"), None);
        app.publisher = Some("Thing Corp".into());
        let fps = vec![Fingerprint::of(&app)];
        assert!(owned(&fps, "Thing", r"c:\program files\thing"));
        assert!(owned(
            &fps,
            "Thing Studio",
            r"c:\users\x\appdata\roaming\thing studio"
        ));
        assert!(!owned(&fps, "Unrelated", r"c:\program files\unrelated"));
    }
}

#[cfg(test)]
mod live {
    /// Prints what the scan finds on this machine; run by hand with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_orphans() {
        let apps = crate::apps::list(Default::default());
        let t = std::time::Instant::now();
        let found = super::scan(&apps);
        for l in &found {
            println!("{:>3} {:>12} {}", l.confidence, l.size_bytes, l.path);
        }
        println!(
            "{} apps, {} candidates in {:?}",
            apps.len(),
            found.len(),
            t.elapsed()
        );
    }
}
