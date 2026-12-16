//! User settings, stored as JSON next to the journal, plus backup retention.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use raze_core::model::Depth;
use serde::{Deserialize, Serialize};

use crate::{quarantine, sys};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Depth the removal wizard starts on.
    pub default_depth: Depth,
    /// Delete backups older than this many days at start-up. 0 keeps them forever.
    pub backup_retention_days: u32,
    /// Ask Windows for a restore point before real removals (needs elevation).
    pub restore_points: bool,
    /// Run the vendor uninstaller silently when it supports it.
    pub quiet_uninstall: bool,
    /// Scan every user profile on the machine, not just the current one (needs elevation).
    pub scan_all_users: bool,
    /// Folders whose contents the "Your folders" cleaner target empties.
    pub custom_clean_folders: Vec<String>,
    /// In those folders, only remove items not modified for this many days. 0 removes everything.
    pub custom_clean_age_days: u32,
    /// "off", "daily" or "weekly".
    pub clean_schedule: String,
    /// Cleaner targets the scheduled run cleans.
    pub clean_schedule_targets: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            default_depth: Depth::Moderate,
            backup_retention_days: 30,
            restore_points: true,
            quiet_uninstall: false,
            scan_all_users: false,
            custom_clean_folders: Vec::new(),
            custom_clean_age_days: 0,
            clean_schedule: "off".into(),
            clean_schedule_targets: Vec::new(),
        }
    }
}

fn path() -> PathBuf {
    sys::data_dir().join("settings.json")
}

pub fn load() -> Settings {
    std::fs::read(path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(s: &Settings) -> std::io::Result<()> {
    let p = path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(
        p,
        serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?,
    )
}

/// Purge backups older than the retention period. Returns (backups removed, bytes freed).
pub fn apply_retention(s: &Settings) -> (usize, u64) {
    if s.backup_retention_days == 0 {
        return (0, 0);
    }
    let cutoff =
        SystemTime::now() - Duration::from_secs(u64::from(s.backup_retention_days) * 86_400);
    let mut removed = 0;
    let mut bytes = 0;
    for e in std::fs::read_dir(quarantine::backups_root())
        .into_iter()
        .flatten()
        .flatten()
    {
        let Ok(id) = e.file_name().to_string_lossy().parse::<i64>() else {
            continue;
        };
        let manifest = e.path().join("manifest.json");
        let old = std::fs::metadata(&manifest)
            .and_then(|m| m.modified())
            .map(|t| t < cutoff)
            .unwrap_or(false);
        if old {
            let size = raze_core::scan::size_of(&e.path());
            if quarantine::purge(id).is_ok() {
                removed += 1;
                bytes += size;
            }
        }
    }
    (removed, bytes)
}

/// Delete every backup. Returns bytes freed.
pub fn purge_all_backups() -> u64 {
    let mut bytes = 0;
    for (id, _, _, size, _) in quarantine::list_backups() {
        if quarantine::purge(id).is_ok() {
            bytes += size;
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_fill_missing_fields() {
        let s: Settings = serde_json::from_str(r#"{"backup_retention_days": 7}"#).unwrap();
        assert_eq!(s.backup_retention_days, 7);
        assert_eq!(s.default_depth, Depth::Moderate);
        assert!(s.restore_points);
    }
}
