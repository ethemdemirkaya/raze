//! Autorun manager: Run keys, Startup folders, logon tasks and auto-start services.
//!
//! Enable/disable uses the same `StartupApproved` flags Task Manager writes, so the change is
//! non-destructive and shows up consistently in Windows' own UI.

use std::path::{Path, PathBuf};

use raze_core::startup::{impact, Impact, StartupEntry, StartupLocation};
use serde::Serialize;

use crate::{reg, sys, tasks};

#[derive(Debug, Clone, Serialize)]
pub struct Autorun {
    pub entry: StartupEntry,
    pub impact: Impact,
}

const APPROVED_RUN: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const APPROVED_RUN32: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";
const APPROVED_FOLDER: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";

fn approved_key(hive: &str, location_key: &str, folder: bool) -> String {
    let sub = if folder {
        APPROVED_FOLDER
    } else if location_key.contains("WOW6432Node") {
        APPROVED_RUN32
    } else {
        APPROVED_RUN
    };
    format!(r"{hive}\{sub}")
}

/// Byte 0 of a StartupApproved value: even = enabled, odd = disabled.
fn approved(hive: &str, location_key: &str, folder: bool, name: &str) -> bool {
    let key = approved_key(hive, location_key, folder);
    reg::open(&key)
        .ok()
        .and_then(|k| k.get_raw_value(name).ok())
        .and_then(|v| v.bytes.first().copied())
        .map(|b| b & 1 == 0)
        .unwrap_or(true)
}

/// First executable path in a command line, expanded.
pub fn image_of(command: &str) -> Option<PathBuf> {
    let c = crate::uninstall::split_command(command)?;
    let p = PathBuf::from(sys::expand_env(&c.program));
    p.exists().then_some(p)
}

fn make(
    name: String,
    location: StartupLocation,
    source: String,
    command: String,
    enabled: bool,
) -> Autorun {
    let image = image_of(&command);
    let entry = StartupEntry {
        name,
        location,
        source,
        image_size: image
            .as_ref()
            .and_then(|p| p.metadata().ok())
            .map(|m| m.len()),
        image: image.map(|p| p.to_string_lossy().into()),
        command,
        publisher: None,
        enabled,
    };
    let impact = impact(&entry);
    Autorun { entry, impact }
}

pub fn list() -> Vec<Autorun> {
    let mut out = Vec::new();
    for key in crate::leftovers::RUN_KEYS {
        let Ok(k) = reg::open(key) else { continue };
        let hive = &key[..4];
        let loc = if key.ends_with("RunOnce") {
            StartupLocation::RunOnce
        } else if hive == "HKLM" {
            StartupLocation::RunKeyMachine
        } else {
            StartupLocation::RunKeyUser
        };
        for (name, v) in reg::values(&k) {
            let enabled = approved(hive, key, false, &name);
            out.push(make(name, loc, key.to_string(), reg::render(&v), enabled));
        }
    }
    for (hive, folder) in startup_folders() {
        for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let enabled = approved(hive, "", true, &name);
            let target = e.path().to_string_lossy().to_string();
            out.push(make(
                name,
                StartupLocation::StartupFolder,
                folder.to_string_lossy().into(),
                target,
                enabled,
            ));
        }
    }
    for t in tasks::list() {
        // Without parsing triggers we cannot tell logon tasks apart; show updater-like tasks.
        let leaf = t.path.rsplit('\\').next().unwrap_or("").to_lowercase();
        if leaf.contains("update")
            || leaf.contains("logon")
            || leaf.contains("startup")
            || leaf.contains("launch")
        {
            out.push(make(
                t.path.clone(),
                StartupLocation::ScheduledTaskLogon,
                t.path.clone(),
                t.command,
                t.enabled,
            ));
        }
    }
    out.extend(third_party_services());
    out.sort_by(|a, b| {
        b.impact
            .est_ms
            .cmp(&a.impact.est_ms)
            .then(a.entry.name.cmp(&b.entry.name))
    });
    out
}

fn startup_folders() -> Vec<(&'static str, PathBuf)> {
    let mut v = Vec::new();
    if let Some(r) = sys::env_path("APPDATA") {
        v.push((
            "HKCU",
            r.join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
        ));
    }
    if let Some(p) = sys::env_path("ProgramData") {
        v.push((
            "HKLM",
            p.join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
        ));
    }
    v
}

/// Auto-start Win32 services whose image lives outside the Windows folder.
fn third_party_services() -> Vec<Autorun> {
    let base = r"HKLM\SYSTEM\CurrentControlSet\Services";
    let windir = sys::env("SystemRoot")
        .unwrap_or_else(|| r"C:\Windows".into())
        .to_lowercase();
    let mut out = Vec::new();
    for name in reg::subkeys(base) {
        let Ok(k) = reg::open(&format!(r"{base}\{name}")) else {
            continue;
        };
        if reg::dword(&k, "Type").unwrap_or(0) & 0x30 == 0 || reg::dword(&k, "Start") != Some(2) {
            continue;
        }
        let image = reg::string(&k, "ImagePath")
            .map(|p| sys::expand_env(&p))
            .unwrap_or_default();
        let lower = image.to_lowercase();
        if lower.is_empty()
            || lower.contains(&windir)
            || lower.starts_with(r"\systemroot")
            || lower.starts_with("system32")
        {
            continue;
        }
        let display = reg::string(&k, "DisplayName")
            .filter(|d| !d.starts_with('@'))
            .unwrap_or(name.clone());
        out.push(make(display, StartupLocation::Service, name, image, true));
    }
    out
}

/// Enable or disable an entry the way Task Manager does.
pub fn set_enabled(a: &StartupEntry, enabled: bool) -> std::io::Result<()> {
    match a.location {
        StartupLocation::RunKeyMachine | StartupLocation::RunKeyUser | StartupLocation::RunOnce => {
            write_approved(&a.source[..4], &a.source, false, &a.name, enabled)
        }
        StartupLocation::StartupFolder => {
            let hive = if a.source.to_lowercase().contains("programdata") {
                "HKLM"
            } else {
                "HKCU"
            };
            write_approved(hive, "", true, &a.name, enabled)
        }
        StartupLocation::ScheduledTaskLogon | StartupLocation::ScheduledTaskBoot => {
            tasks::set_enabled(&a.source, enabled)
        }
        StartupLocation::Service => {
            crate::services::set_start(&a.source, if enabled { "auto" } else { "demand" })
        }
    }
}

fn write_approved(
    hive: &str,
    location_key: &str,
    folder: bool,
    name: &str,
    enabled: bool,
) -> std::io::Result<()> {
    let key = approved_key(hive, location_key, folder);
    let (root, sub) = reg::split(&key)?;
    let (k, _) = winreg::RegKey::predef(root).create_subkey_with_flags(
        sub,
        winreg::enums::KEY_ALL_ACCESS | winreg::enums::KEY_WOW64_64KEY,
    )?;
    let mut bytes = vec![if enabled { 0x02 } else { 0x03 }, 0, 0, 0];
    // Bytes 4..12: FILETIME of the change (Task Manager shows it as "disabled on").
    let ft = filetime_now();
    bytes.extend_from_slice(&ft.to_le_bytes());
    k.set_raw_value(
        name,
        &winreg::RegValue {
            bytes,
            vtype: winreg::enums::REG_BINARY,
        },
    )
}

fn filetime_now() -> u64 {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() / 100)
        .unwrap_or(0) as u64;
    unix + 116_444_736_000_000_000
}

pub fn is_shortcut(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
}
