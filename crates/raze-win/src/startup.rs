//! Autorun manager: Run keys, Startup folders, logon tasks and auto-start services.
//!
//! Enable/disable uses the same `StartupApproved` flags Task Manager writes, so the change is
//! non-destructive and shows up consistently in Windows' own UI.

use std::path::{Path, PathBuf};

use raze_core::leftover::{Leftover, TraceKind};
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
    for (path, boot, enabled, command) in tasks::startup_tasks() {
        let loc = if boot {
            StartupLocation::ScheduledTaskBoot
        } else {
            StartupLocation::ScheduledTaskLogon
        };
        out.push(make(path.clone(), loc, path, command, enabled));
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

/// The entry in the removal engine's terms, so deleting it gets a backup and an undo.
pub fn as_leftover(a: &StartupEntry) -> Leftover {
    let (kind, path, value) = match a.location {
        StartupLocation::RunKeyMachine | StartupLocation::RunKeyUser | StartupLocation::RunOnce => {
            (TraceKind::Startup, a.source.clone(), Some(a.name.clone()))
        }
        StartupLocation::StartupFolder => (
            TraceKind::File,
            Path::new(&a.source).join(&a.name).to_string_lossy().into(),
            None,
        ),
        StartupLocation::ScheduledTaskLogon | StartupLocation::ScheduledTaskBoot => {
            (TraceKind::ScheduledTask, a.source.clone(), None)
        }
        StartupLocation::Service => (TraceKind::Service, a.source.clone(), None),
    };
    Leftover {
        kind,
        path,
        value,
        size_bytes: 0,
        confidence: 100,
        reasons: vec!["startup entry chosen by the user".into()],
        selected: true,
    }
}

/// Task folder for entries Raze has moved to a delayed start.
pub const DELAYED_FOLDER: &str = r"\Raze\Delayed\";

/// Start an entry later than logon so the desktop is usable sooner.
///
/// Services switch to Windows' own delayed auto-start. Run-key and Startup-folder entries become
/// a logon task with the given delay, and the original is disabled (not deleted), so turning it
/// back on is one switch away.
pub fn delay(a: &StartupEntry, seconds: u32) -> std::io::Result<String> {
    match a.location {
        StartupLocation::Service => {
            crate::services::set_start(&a.source, "delayed-auto")?;
            Ok(a.source.clone())
        }
        StartupLocation::RunKeyMachine
        | StartupLocation::RunKeyUser
        | StartupLocation::StartupFolder => {
            let (program, args) = if a.location == StartupLocation::StartupFolder {
                let item = Path::new(&a.source).join(&a.name);
                (
                    "explorer.exe".to_string(),
                    format!("\"{}\"", item.display()),
                )
            } else {
                let c = crate::uninstall::split_command(&a.command)
                    .ok_or_else(|| std::io::Error::other("empty command"))?;
                (c.program, c.args)
            };
            let all_users = a.location == StartupLocation::RunKeyMachine
                || a.source.to_lowercase().contains("programdata");
            let xml = delayed_task_xml(&a.name, &program, &args, seconds, all_users);
            let task = format!("{DELAYED_FOLDER}{}", task_name(&a.name));
            let file = std::env::temp_dir().join(format!("raze-delay-{}.xml", std::process::id()));
            // schtasks reads UTF-16 with a BOM most reliably.
            let mut bytes = vec![0xFF, 0xFE];
            bytes.extend(xml.encode_utf16().flat_map(|u| u.to_le_bytes()));
            std::fs::write(&file, bytes)?;
            let r = tasks::create_from_xml(&task, &file);
            let _ = std::fs::remove_file(&file);
            r?;
            set_enabled(a, false)?;
            Ok(task)
        }
        _ => Err(std::io::Error::other(
            "this entry already has its own trigger",
        )),
    }
}

fn task_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    s.trim().chars().take(120).collect()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn delayed_task_xml(
    name: &str,
    program: &str,
    args: &str,
    seconds: u32,
    all_users: bool,
) -> String {
    // Per-user entries trigger for this user only; machine-wide ones for anyone who signs in.
    let (trigger_user, principal) = if all_users {
        (String::new(), "<GroupId>S-1-5-32-545</GroupId>".to_string())
    } else {
        let user = format!(
            "{}\\{}",
            sys::env("USERDOMAIN").unwrap_or_default(),
            sys::env("USERNAME").unwrap_or_default()
        );
        let u = xml_escape(&user);
        (
            format!("<UserId>{u}</UserId>"),
            format!("<UserId>{u}</UserId><LogonType>InteractiveToken</LogonType>"),
        )
    };
    let args = if args.trim().is_empty() {
        String::new()
    } else {
        format!("<Arguments>{}</Arguments>", xml_escape(args.trim()))
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>Raze</Author><Description>Delayed start of {desc}</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled>{trigger_user}<Delay>PT{seconds}S</Delay></LogonTrigger></Triggers>
  <Principals><Principal id="Author">{principal}<RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>{program}</Command>{args}</Exec></Actions>
</Task>"#,
        desc = xml_escape(name),
        program = xml_escape(program),
    )
}

/// Add a program to this user's Run key.
pub fn add(name: &str, program: &str, args: &str) -> std::io::Result<()> {
    let name = name.trim();
    if name.is_empty() || program.trim().is_empty() {
        return Err(std::io::Error::other("a name and a program are required"));
    }
    if !Path::new(program).exists() {
        return Err(std::io::Error::other(format!("{program}: not found")));
    }
    let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")?;
    let cmd = if args.trim().is_empty() {
        format!("\"{program}\"")
    } else {
        format!("\"{program}\" {}", args.trim())
    };
    k.set_value(name, &cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_xml_is_escaped_and_carries_the_delay() {
        let x = delayed_task_xml("A & B", r"C:\p\a.exe", "--x <y>", 45, true);
        assert!(x.contains("<Delay>PT45S</Delay>"));
        assert!(x.contains("Delayed start of A &amp; B"));
        assert!(x.contains("<Arguments>--x &lt;y&gt;</Arguments>"));
        assert!(x.contains("S-1-5-32-545"));
    }

    #[test]
    fn task_names_drop_path_characters() {
        assert_eq!(task_name(r"a\b:c"), "a_b_c");
    }

    #[test]
    fn run_entries_map_to_registry_values() {
        let e = StartupEntry {
            name: "Thing".into(),
            location: StartupLocation::RunKeyUser,
            source: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".into(),
            command: "x".into(),
            image: None,
            image_size: None,
            publisher: None,
            enabled: true,
        };
        let l = as_leftover(&e);
        assert_eq!(l.kind, TraceKind::Startup);
        assert_eq!(l.value.as_deref(), Some("Thing"));
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// Touches the real registry and task store; run by hand with `--ignored`.
    #[test]
    #[ignore]
    fn add_then_delay_round_trip() {
        let notepad = format!(r"{}\System32\notepad.exe", sys::env("SystemRoot").unwrap());
        add("RazeLiveTest", &notepad, "").unwrap();
        let found = list()
            .into_iter()
            .find(|a| a.entry.name == "RazeLiveTest")
            .expect("added entry is listed");
        let task = delay(&found.entry, 30).unwrap();
        let after = list();
        assert!(after
            .iter()
            .any(|a| a.entry.name == "RazeLiveTest" && !a.entry.enabled));
        let xml = tasks::export_xml(&task).unwrap();
        assert!(xml.contains("PT30S"), "{xml}");
        // Clean up.
        tasks::delete(&task).unwrap();
        let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let _ = k
            .open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Run",
                winreg::enums::KEY_ALL_ACCESS,
            )
            .and_then(|r| r.delete_value("RazeLiveTest"));
        let _ = k
            .open_subkey_with_flags(APPROVED_RUN, winreg::enums::KEY_ALL_ACCESS)
            .and_then(|r| r.delete_value("RazeLiveTest"));
    }
}
