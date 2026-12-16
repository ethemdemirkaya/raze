//! Install tracing via the snapshot diff engine: capture, run the installer, capture, diff,
//! journal. No driver, no hooks: precise for anything the installer leaves on disk or in the
//! registry, regardless of which process wrote it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use raze_core::snapshot::{diff, is_noise, Delta, FileMeta, Snapshot};
use serde::Serialize;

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

/// How far a snapshot has got, for a progress bar.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct CaptureProgress {
    /// Roots (folders, registry hives, services, tasks) finished so far.
    pub done: usize,
    pub total: usize,
    /// Files and registry keys read so far.
    pub items: usize,
}

/// Shared counters for one capture; `report` is called from worker threads.
struct Counter<'a> {
    done: AtomicUsize,
    items: AtomicUsize,
    total: usize,
    report: &'a (dyn Fn(CaptureProgress) + Sync),
}

impl Counter<'_> {
    fn now(&self) -> CaptureProgress {
        CaptureProgress {
            done: self.done.load(Ordering::Relaxed),
            total: self.total,
            items: self.items.load(Ordering::Relaxed),
        }
    }
    /// One more item; report every few thousand so the callback stays cheap.
    fn item(&self) {
        if self.items.fetch_add(1, Ordering::Relaxed) % 4096 == 0 {
            (self.report)(self.now());
        }
    }
    fn root_done(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
        (self.report)(self.now());
    }
}

fn walk_registry(
    path: &str,
    out: &mut BTreeMap<String, BTreeMap<String, String>>,
    depth: usize,
    c: &Counter,
) {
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
    c.item();
    for sub in k.enum_keys().filter_map(Result::ok) {
        walk_registry(&format!(r"{path}\{sub}"), out, depth + 1, c);
    }
}

fn walk_files(root: &Path, out: &mut BTreeMap<String, FileMeta>, c: &Counter) {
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
        c.item();
    }
}

pub fn capture(scope: &Scope) -> Snapshot {
    capture_with(scope, &|_| {})
}

/// Take a snapshot, walking every root in parallel and reporting progress as it goes.
pub fn capture_with(scope: &Scope, report: &(dyn Fn(CaptureProgress) + Sync)) -> Snapshot {
    use rayon::prelude::*;
    let c = Counter {
        done: AtomicUsize::new(0),
        items: AtomicUsize::new(0),
        total: scope.folders.len()
            + scope.registry.len()
            + usize::from(scope.services)
            + usize::from(scope.tasks),
        report,
    };
    report(c.now());
    let mut s = Snapshot::default();
    let (files, registry) = rayon::join(
        || {
            scope
                .folders
                .par_iter()
                .map(|f| {
                    let mut m = BTreeMap::new();
                    walk_files(f, &mut m, &c);
                    c.root_done();
                    m
                })
                .collect::<Vec<_>>()
        },
        || {
            scope
                .registry
                .par_iter()
                .map(|r| {
                    let mut m = BTreeMap::new();
                    walk_registry(r, &mut m, 0, &c);
                    c.root_done();
                    m
                })
                .collect::<Vec<_>>()
        },
    );
    for m in files {
        s.files.extend(m);
    }
    for m in registry {
        s.registry.extend(m);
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
        c.root_done();
    }
    if scope.tasks {
        for t in tasks::list() {
            s.tasks.insert(t.path.to_lowercase(), t.command);
        }
        c.root_done();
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

/// [`diff_against`], reporting the second snapshot's progress.
pub fn diff_against_with(
    before: &Snapshot,
    scope: &Scope,
    report: &(dyn Fn(CaptureProgress) + Sync),
) -> Delta {
    diff(before, &capture_with(scope, report))
}

#[cfg(test)]
mod timing {
    /// Times a real default-scope snapshot; run by hand with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn default_scope_snapshot() {
        let t = std::time::Instant::now();
        let last = std::sync::Mutex::new(None);
        let s = super::capture_with(&super::Scope::default(), &|p| {
            *last.lock().unwrap() = Some(p);
        });
        let p = last.lock().unwrap().unwrap();
        println!(
            "{} files, {} keys in {:?}; progress {}/{} roots, {} items",
            s.files.len(),
            s.registry.len(),
            t.elapsed(),
            p.done,
            p.total,
            p.items
        );
        assert_eq!(p.done, p.total);
    }
}
