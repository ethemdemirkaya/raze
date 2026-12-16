//! Snapshot-safe removal: every item is backed up before it is removed, and every operation can
//! be undone from its manifest.
//!
//! Layout of one backup:
//! ```text
//! <data>\backups\<op-id>\manifest.json
//!                        files\<n>\<leaf>      moved files and folders
//!                        reg\<n>.reg           exported keys and services
//!                        tasks\<n>.xml         exported scheduled tasks
//! ```

use std::fs;
use std::path::{Path, PathBuf};

use raze_core::leftover::{is_protected, Leftover, TraceKind};
use raze_core::shred::{self, Method};
use serde::{Deserialize, Serialize};

use crate::{reg, services, sys, tasks};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "snake_case")]
pub enum Restore {
    /// Move `backup` back to `original`.
    Move { original: String, backup: String },
    /// `reg import <file>`.
    RegImport { file: String },
    /// Re-create one value with its exact type and bytes.
    RegValue {
        key: String,
        name: String,
        vtype: u32,
        data_hex: String,
    },
    /// `schtasks /create /xml <file>`.
    Task { path: String, file: String },
    /// Nothing can bring it back (shredded or deleted without backup).
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub kind: TraceKind,
    pub path: String,
    pub value: Option<String>,
    pub size_bytes: u64,
    pub outcome: String,
    pub restore: Restore,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub operation_id: i64,
    pub label: String,
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub undone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposal {
    /// Keep a restorable copy (default).
    Backup,
    /// Delete without a copy.
    Delete,
    /// Overwrite files before deleting. Implies no copy.
    Shred(Method),
}

pub fn backups_root() -> PathBuf {
    sys::data_dir().join("backups")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

fn reg_export(key: &str, file: &Path) -> std::io::Result<()> {
    let f = file.to_string_lossy();
    let (ok, out) = sys::run_capture("reg.exe", &["export", key, &f, "/y"])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out.trim().to_string()))
    }
}

fn reg_import(file: &str) -> std::io::Result<()> {
    let (ok, out) = sys::run_capture("reg.exe", &["import", file])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out.trim().to_string()))
    }
}

/// Move a path into the backup folder: rename when on the same volume, copy+delete otherwise.
fn move_into(src: &Path, dest: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dest.parent().expect("dest has parent"))?;
    if fs::rename(src, dest).is_ok() {
        return Ok(());
    }
    copy_tree(src, dest)?;
    remove_path(src)
}

fn copy_tree(src: &Path, dest: &Path) -> std::io::Result<()> {
    if src.is_dir() {
        for e in walkdir::WalkDir::new(src) {
            let e = e.map_err(std::io::Error::other)?;
            let rel = e.path().strip_prefix(src).expect("walk stays under src");
            let target = dest.join(rel);
            if e.file_type().is_dir() {
                fs::create_dir_all(&target)?;
            } else {
                fs::copy(e.path(), &target)?;
            }
        }
        Ok(())
    } else {
        fs::copy(src, dest).map(|_| ())
    }
}

fn clear_readonly(p: &Path) {
    for e in walkdir::WalkDir::new(p).into_iter().flatten() {
        if let Ok(m) = e.metadata() {
            let mut perms = m.permissions();
            if perms.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                perms.set_readonly(false);
                let _ = fs::set_permissions(e.path(), perms);
            }
        }
    }
}

fn remove_path(p: &Path) -> std::io::Result<()> {
    let first = if p.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    };
    if first.is_ok() {
        return Ok(());
    }
    clear_readonly(p);
    if p.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    }
}

/// Last resort for a locked or permission-protected path: take ownership, retry, and if it is
/// still in use, schedule deletion at reboot. Returns the outcome text.
fn force_remove(p: &Path, first_err: std::io::Error) -> Result<String, String> {
    if !sys::is_elevated() {
        return Err(format!("failed: {first_err} (run elevated to force)"));
    }
    let _ = sys::take_ownership(p, p.is_dir());
    if remove_path(p).is_ok() {
        return Ok("removed".into());
    }
    let mut scheduled = true;
    if p.is_dir() {
        for e in walkdir::WalkDir::new(p)
            .contents_first(true)
            .into_iter()
            .flatten()
        {
            scheduled &= sys::delete_on_reboot(e.path()).is_ok();
        }
    } else {
        scheduled = sys::delete_on_reboot(p).is_ok();
    }
    if scheduled {
        Ok("scheduled for reboot".into())
    } else {
        Err(format!("failed: {first_err}"))
    }
}

/// Remove the selected leftovers. Unselected and protected items are never touched.
pub fn remove(items: &[Leftover], operation_id: i64, label: &str, disposal: Disposal) -> Manifest {
    let dir = backups_root().join(operation_id.to_string());
    let mut m = Manifest {
        operation_id,
        label: label.to_string(),
        ..Default::default()
    };
    for (n, item) in items.iter().enumerate().filter(|(_, i)| i.selected) {
        let mut entry = Entry {
            kind: item.kind,
            path: item.path.clone(),
            value: item.value.clone(),
            size_bytes: item.size_bytes,
            outcome: String::new(),
            restore: Restore::None,
        };
        let protected_target = match item.kind {
            TraceKind::RegistryValue | TraceKind::Startup if item.value.is_some() => false,
            kind => is_protected(kind, &item.path),
        };
        if protected_target {
            entry.outcome = "skipped: protected".into();
            m.entries.push(entry);
            continue;
        }
        let result = remove_one(item, n, &dir, disposal);
        match result {
            Ok((outcome, restore)) => {
                entry.outcome = outcome;
                entry.restore = restore;
            }
            Err(e) => entry.outcome = e,
        }
        m.entries.push(entry);
    }
    if disposal == Disposal::Backup
        || m.entries
            .iter()
            .any(|e| !matches!(e.restore, Restore::None))
    {
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(
            dir.join("manifest.json"),
            serde_json::to_vec_pretty(&m).unwrap_or_default(),
        );
    }
    m
}

fn remove_one(
    item: &Leftover,
    n: usize,
    dir: &Path,
    disposal: Disposal,
) -> Result<(String, Restore), String> {
    let backup = disposal == Disposal::Backup;
    match item.kind {
        TraceKind::File | TraceKind::Folder | TraceKind::Shortcut => {
            let p = Path::new(&item.path);
            if !p.exists() {
                return Ok(("already gone".into(), Restore::None));
            }
            match disposal {
                Disposal::Backup => {
                    let leaf = p.file_name().map(|s| s.to_os_string()).unwrap_or_default();
                    let dest = dir.join("files").join(n.to_string()).join(leaf);
                    match move_into(p, &dest) {
                        Ok(()) => Ok((
                            "removed".into(),
                            Restore::Move {
                                original: item.path.clone(),
                                backup: dest.to_string_lossy().into(),
                            },
                        )),
                        Err(e) => force_remove(p, e).map(|o| (o, Restore::None)),
                    }
                }
                Disposal::Delete => match remove_path(p) {
                    Ok(()) => Ok(("removed".into(), Restore::None)),
                    Err(e) => force_remove(p, e).map(|o| (o, Restore::None)),
                },
                Disposal::Shred(method) => {
                    let r = if p.is_dir() {
                        shred::shred_tree(p, method).map(|_| ())
                    } else {
                        shred::shred_file(p, method).map(|_| ())
                    };
                    r.map(|_| ("shredded".into(), Restore::None))
                        .map_err(|e| format!("failed: {e}"))
                }
            }
        }
        TraceKind::RegistryKey => {
            if !reg::exists(&item.path) {
                return Ok(("already gone".into(), Restore::None));
            }
            let mut restore = Restore::None;
            if backup {
                let file = dir.join("reg").join(format!("{n}.reg"));
                fs::create_dir_all(file.parent().expect("has parent"))
                    .map_err(|e| format!("failed: {e}"))?;
                reg_export(&item.path, &file).map_err(|e| format!("failed: backup: {e}"))?;
                restore = Restore::RegImport {
                    file: file.to_string_lossy().into(),
                };
            }
            if let Err(first) = reg::delete_tree(&item.path) {
                // Keys locked down by an installer or owned by TrustedInstaller: take them over.
                if !sys::is_elevated() {
                    return Err(format!("failed: {first} (run elevated to force)"));
                }
                sys::seize_key_tree(&item.path).map_err(|e| format!("failed: {first}; {e}"))?;
                reg::delete_tree(&item.path).map_err(|e| format!("failed: {e}"))?;
            }
            Ok(("removed".into(), restore))
        }
        TraceKind::RegistryValue | TraceKind::Startup | TraceKind::Firewall => {
            let Some(name) = &item.value else {
                return Err("failed: no value name".into());
            };
            let key = reg::open(&item.path).map_err(|e| format!("failed: {e}"))?;
            let Ok(v) = key.get_raw_value(name) else {
                return Ok(("already gone".into(), Restore::None));
            };
            let restore = Restore::RegValue {
                key: item.path.clone(),
                name: name.clone(),
                vtype: reg::vtype_code(&v),
                data_hex: hex(&v.bytes),
            };
            reg::delete_value(&item.path, name).map_err(|e| format!("failed: {e}"))?;
            Ok((
                "removed".into(),
                if backup { restore } else { Restore::None },
            ))
        }
        TraceKind::Service => {
            let key = format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{}", item.path);
            let mut restore = Restore::None;
            if backup && reg::exists(&key) {
                let file = dir.join("reg").join(format!("{n}.reg"));
                fs::create_dir_all(file.parent().expect("has parent"))
                    .map_err(|e| format!("failed: {e}"))?;
                reg_export(&key, &file).map_err(|e| format!("failed: backup: {e}"))?;
                restore = Restore::RegImport {
                    file: file.to_string_lossy().into(),
                };
            }
            services::stop_and_delete(&item.path).map_err(|e| format!("failed: {e}"))?;
            Ok(("removed".into(), restore))
        }
        TraceKind::ScheduledTask => {
            let mut restore = Restore::None;
            if backup {
                let xml =
                    tasks::export_xml(&item.path).map_err(|e| format!("failed: backup: {e}"))?;
                let file = dir.join("tasks").join(format!("{n}.xml"));
                fs::create_dir_all(file.parent().expect("has parent"))
                    .map_err(|e| format!("failed: {e}"))?;
                fs::write(&file, xml).map_err(|e| format!("failed: {e}"))?;
                restore = Restore::Task {
                    path: item.path.clone(),
                    file: file.to_string_lossy().into(),
                };
            }
            tasks::delete(&item.path).map_err(|e| format!("failed: {e}"))?;
            Ok(("removed".into(), restore))
        }
    }
}

/// Restore everything a manifest removed, newest first. Returns (restored, failed messages).
pub fn undo(m: &mut Manifest) -> (usize, Vec<String>) {
    let mut ok = 0;
    let mut errors = Vec::new();
    for e in m.entries.iter().rev() {
        let r: std::io::Result<()> = match &e.restore {
            Restore::None => continue,
            Restore::Move { original, backup } => {
                let orig = Path::new(original);
                if orig.exists() {
                    Err(std::io::Error::other(format!(
                        "{original} exists again; not overwriting"
                    )))
                } else {
                    move_into(Path::new(backup), orig)
                }
            }
            Restore::RegImport { file } => reg_import(file),
            Restore::RegValue {
                key,
                name,
                vtype,
                data_hex,
            } => {
                let (hkey, sub) = match reg::split(key) {
                    Ok(x) => x,
                    Err(e) => {
                        errors.push(e.to_string());
                        continue;
                    }
                };
                winreg::RegKey::predef(hkey)
                    .create_subkey_with_flags(
                        sub,
                        winreg::enums::KEY_ALL_ACCESS | winreg::enums::KEY_WOW64_64KEY,
                    )
                    .and_then(|(k, _)| {
                        k.set_raw_value(
                            name,
                            &winreg::RegValue {
                                bytes: unhex(data_hex),
                                vtype: reg::vtype_from_code(*vtype),
                            },
                        )
                    })
            }
            Restore::Task { path, file } => tasks::create_from_xml(path, Path::new(file)),
        };
        match r {
            Ok(()) => ok += 1,
            Err(err) => errors.push(format!("{}: {err}", e.path)),
        }
    }
    m.undone = true;
    let path = backups_root()
        .join(m.operation_id.to_string())
        .join("manifest.json");
    let _ = fs::write(path, serde_json::to_vec_pretty(m).unwrap_or_default());
    (ok, errors)
}

pub fn load_manifest(operation_id: i64) -> std::io::Result<Manifest> {
    let p = backups_root()
        .join(operation_id.to_string())
        .join("manifest.json");
    let bytes = fs::read(&p)?;
    serde_json::from_slice(&bytes).map_err(std::io::Error::other)
}

/// Backups on disk: (operation id, label, entries, bytes, undone).
pub fn list_backups() -> Vec<(i64, String, usize, u64, bool)> {
    let mut out: Vec<_> = fs::read_dir(backups_root())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id: i64 = e.file_name().to_string_lossy().parse().ok()?;
            let m = load_manifest(id).ok()?;
            let size = raze_core::scan::size_of(&e.path());
            Some((id, m.label, m.entries.len(), size, m.undone))
        })
        .collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.0));
    out
}

/// Delete a backup permanently (after the user is confident the removal was right).
pub fn purge(operation_id: i64) -> std::io::Result<()> {
    fs::remove_dir_all(backups_root().join(operation_id.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: TraceKind, path: &Path) -> Leftover {
        Leftover {
            kind,
            path: path.to_string_lossy().into(),
            value: None,
            size_bytes: 0,
            confidence: 99,
            reasons: vec![],
            selected: true,
        }
    }

    #[test]
    fn hex_roundtrip() {
        assert_eq!(unhex(&hex(&[0, 1, 254, 255])), vec![0, 1, 254, 255]);
    }

    #[test]
    fn remove_then_undo_files_and_registry() {
        // Point the data dir at a temp folder so the test never touches real backups.
        let tmp = tempfile::tempdir().unwrap();
        std::env::set_var("LOCALAPPDATA", tmp.path());
        let m = raze_testkit::FakeMachine::new();
        let folder = m.dir("Program Files/Leftover");
        m.file("Program Files/Leftover/a.txt", 10);
        let lone = m.file("ProgramData/lone.txt", 5);
        let key = r"HKCU\Software\RazeTest\Leftover";
        let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .create_subkey(r"Software\RazeTest\Leftover")
            .unwrap();
        k.set_value("v", &"data").unwrap();

        let items = vec![
            item(TraceKind::Folder, &folder),
            item(TraceKind::File, &lone),
            Leftover {
                kind: TraceKind::RegistryKey,
                path: key.into(),
                ..item(TraceKind::RegistryKey, &folder)
            },
            Leftover {
                selected: false,
                ..item(TraceKind::File, Path::new(r"C:\Windows\notepad.exe"))
            },
        ];
        let id = 990_000 + (std::process::id() as i64 % 1000);
        let mut manifest = remove(&items, id, "test", Disposal::Backup);
        assert_eq!(
            manifest.entries.len(),
            3,
            "unselected item must not be touched"
        );
        assert!(
            manifest.entries.iter().all(|e| e.outcome == "removed"),
            "{:?}",
            manifest.entries
        );
        assert!(!folder.exists() && !lone.exists() && !reg::exists(key));

        let (restored, errors) = undo(&mut manifest);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(restored, 3);
        assert!(folder.join("a.txt").exists() && lone.exists() && reg::exists(key));
        let _ = reg::delete_tree(r"HKCU\Software\RazeTest");
    }

    #[test]
    fn protected_items_are_skipped() {
        let items = vec![item(TraceKind::Folder, Path::new(r"C:\Program Files"))];
        let tmp = tempfile::tempdir().unwrap();
        std::env::set_var("LOCALAPPDATA", tmp.path());
        let m = remove(&items, 1, "t", Disposal::Delete);
        assert_eq!(m.entries[0].outcome, "skipped: protected");
        assert!(Path::new(r"C:\Program Files").exists());
    }
}
