//! Windows services through `sc.exe` (stable, scriptable, and honours the SCM's own checks).

use crate::sys;

pub fn stop_and_delete(name: &str) -> std::io::Result<()> {
    // Stopping may fail if it is already stopped; that is fine.
    let _ = sys::run_capture("sc.exe", &["stop", name]);
    for _ in 0..20 {
        let (_, q) = sys::run_capture("sc.exe", &["query", name]).unwrap_or_default();
        // STATE line: "STATE : 1 STOPPED" (the number is not localised).
        if q.contains(": 1 ") || q.contains(":  1 ") || q.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let (ok, out) = sys::run_capture("sc.exe", &["delete", name])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out.trim().to_string()))
    }
}

pub fn set_start(name: &str, start: &str) -> std::io::Result<()> {
    let (ok, out) = sys::run_capture("sc.exe", &["config", name, "start=", start])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out.trim().to_string()))
    }
}
