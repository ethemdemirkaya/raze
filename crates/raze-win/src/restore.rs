//! System restore points: requested before any real removal when running elevated.

use crate::sys;

/// Ask Windows for a restore point. Windows rate-limits these (by default one per 24 hours per
/// type), and System Protection may be off; both are reported, neither blocks the operation,
/// because Raze's own per-operation backup is always taken.
pub fn create(description: &str) -> Result<(), String> {
    if !sys::is_elevated() {
        return Err("restore points need administrator rights".into());
    }
    let desc = description.replace('\'', "''");
    let script = format!(
        "Checkpoint-Computer -Description 'Raze: {desc}' -RestorePointType APPLICATION_UNINSTALL -ErrorAction Stop"
    );
    match sys::powershell(&script) {
        Ok((true, _)) => Ok(()),
        Ok((false, out)) => Err(out
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("failed")
            .trim()
            .to_string()),
        Err(e) => Err(e.to_string()),
    }
}
