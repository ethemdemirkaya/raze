//! Install tracing via the snapshot diff engine: capture, run the installer, capture, diff,
//! journal. No driver, no hooks: precise for anything the installer leaves on disk or in the
//! registry, regardless of which process wrote it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use raze_core::snapshot::{diff, is_noise, Delta, FileMeta, Snapshot};

use crate::{reg, sys, tasks};

/// What to capture. Defaults cover where installers write; the full drive is opt-in.
#[derive(Debug, Clone)]
pub struct Scope {
    pub folders: Vec<PathBuf>,
    pub registry: Vec<String>,
    pub services: bool,
    pub tasks: bool,
}

impl Default for Scope {
    fn default() -> Self {
        let mut folders = Vec::new();
        for v in [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramData",
            "APPDATA",
            "LOCALAPPDATA",
            "PUBLIC",
        ] {
            if let Some(p) = sys::env_path(v) {
                if !folders.contains(&p) {
                    folders.push(p);
                }
            }
        }
        if let Some(home) = sys::env_path("USERPROFILE") {
            folders.push(home.join("Desktop"));
        }
        if let Some(w) = sys::env_path("SystemRoot") {
            folders.push(w.join("System32"));
            folders.push(w.join("SysWOW64"));
        }
        Scope {
            folders,
            registry: vec![
                r"HKLM\SOFTWARE".into(),
                r"HKCU\Software".into(),
                r"HKLM\SYSTEM\CurrentControlSet\Services".into(),
            ],
            services: true,
            tasks: true,
        }
    }
}

/// Keys skipped during the registry walk: enormous, and churned by Windows itself.
fn skip_key(path_lower: &str) -> bool {
    const SKIP: &[&str] = &[
        r"hklm\software\classes",
        r"hklm\software\microsoft\windows\currentversion\installer\userdata",
        r"hklm\software\microsoft\windows defender",
        r"hklm\software\microsoft\windows nt\currentversion\notifications",
        r"hkcu\software\classes\local settings",
        r"hkcu\software\microsoft\windows\currentversion\cloudstore",
    ];
    SKIP.iter().any(|s| path_lower.starts_with(s)) || is_noise(&format!("{path_lower}\\"))
}

fn walk_registry(path: &str, out: &mut BTreeMap<String, BTreeMap<String, String>>, depth: usize) {
    let lower = path.to_lowercase();
    if depth > 24 || skip_key(&lower) {
        return;
    }
    let Ok(k) = reg::open(path) else { return };
    let values = reg::values(&k)
        .into_iter()
        .map(|(n, v)| (n.to_lowercase(), reg::render(&v)))
        .collect();
    out.insert(lower, values);
    for sub in k.enum_keys().filter_map(Result::ok) {
        walk_registry(&format!(r"{path}\{sub}"), out, depth + 1);
    }
}

fn walk_files(root: &Path, out: &mut BTreeMap<String, FileMeta>) {
    for e in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        let p = e.path().to_string_lossy().to_lowercase();
        if is_noise(&format!("{p}\\")) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        let modified = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.insert(
            p,
            FileMeta {
                size: if m.is_dir() { 0 } else { m.len() },
                modified,
                is_dir: m.is_dir(),
            },
        );
    }
}

pub fn capture(scope: &Scope) -> Snapshot {
    let mut s = Snapshot::default();
    for f in &scope.folders {
        walk_files(f, &mut s.files);
    }
    for r in &scope.registry {
        walk_registry(r, &mut s.registry, 0);
    }
    if scope.services {
        let base = r"HKLM\SYSTEM\CurrentControlSet\Services";
        for name in reg::subkeys(base) {
            if let Ok(k) = reg::open(&format!(r"{base}\{name}")) {
                if reg::dword(&k, "Type").unwrap_or(0) & 0x30 != 0 {
                    s.services.insert(
                        name.to_lowercase(),
                        reg::string(&k, "ImagePath").unwrap_or_default(),
                    );
                }
            }
        }
    }
    if scope.tasks {
        for t in tasks::list() {
            s.tasks.insert(t.path.to_lowercase(), t.command);
        }
    }
    s
}

/// Save a snapshot next to the journal, so a long install can be diffed later.
pub fn save(s: &Snapshot, path: &Path) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(path, serde_json::to_vec(s).map_err(std::io::Error::other)?)
}

pub fn load(path: &Path) -> std::io::Result<Snapshot> {
    serde_json::from_slice(&std::fs::read(path)?).map_err(std::io::Error::other)
}

/// The complete before/after for one installer run.
pub fn diff_against(before: &Snapshot, scope: &Scope) -> Delta {
    diff(before, &capture(scope))
}
