//! Scheduled tasks via `schtasks.exe`. CSV columns are positional because headers are localised.

use crate::sys;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Full task path, e.g. `\Vendor\UpdateTask`.
    pub path: String,
    pub command: String,
    pub enabled: bool,
}

/// A task with what Raze needs: action, state and whether it runs at sign-in or boot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskInfo {
    pub path: String,
    pub command: String,
    pub enabled: bool,
    pub logon: bool,
    pub boot: bool,
}

/// Every non-Microsoft task, cached for 30 s (scans and the startup screen ask repeatedly).
/// Read straight from the task store's XML files when Raze is elevated, which takes a few
/// milliseconds; otherwise falls back to `schtasks`, which takes seconds.
/// Whether the last read came from the task store (which carries trigger information).
static STORE_READABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static CACHE: std::sync::Mutex<Option<(std::time::Instant, Vec<TaskInfo>)>> =
    std::sync::Mutex::new(None);

/// Forget cached tasks after Raze changed one.
fn invalidate() {
    if let Ok(mut c) = CACHE.lock() {
        *c = None;
    }
}

pub fn all() -> Vec<TaskInfo> {
    use std::time::{Duration, Instant};
    if let Ok(c) = CACHE.lock() {
        if let Some((at, v)) = c.as_ref() {
            if at.elapsed() < Duration::from_secs(30) {
                return v.clone();
            }
        }
    }
    let store = from_task_store();
    STORE_READABLE.store(store.is_some(), std::sync::atomic::Ordering::Relaxed);
    let v = store.unwrap_or_else(|| {
        let Ok((true, out)) =
            sys::run_capture("schtasks.exe", &["/query", "/fo", "csv", "/v", "/nh"])
        else {
            return Vec::new();
        };
        parse_csv(&out)
            .into_iter()
            .map(|t| TaskInfo {
                path: t.path,
                command: t.command,
                enabled: t.enabled,
                logon: false,
                boot: false,
            })
            .collect()
    });
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((Instant::now(), v.clone()));
    }
    v
}

/// Parse every task XML under `%SystemRoot%\System32\Tasks` (needs elevation).
fn from_task_store() -> Option<Vec<TaskInfo>> {
    let root = sys::env_path("SystemRoot")?.join(r"System32\Tasks");
    let mut out = Vec::new();
    let mut readable = false;
    for e in walkdir::WalkDir::new(&root)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !e.file_type().is_file() {
            continue;
        }
        let rel = e
            .path()
            .strip_prefix(&root)
            .ok()?
            .to_string_lossy()
            .to_string();
        if rel.to_lowercase().starts_with("microsoft\\") {
            continue;
        }
        let Ok(bytes) = std::fs::read(e.path()) else {
            continue;
        };
        readable = true;
        if let Some(t) = parse_task_xml(&format!("\\{rel}"), &decode(&bytes)) {
            out.push(t);
        }
    }
    readable.then_some(out)
}

/// Task files are UTF-16 LE with a BOM; tolerate UTF-8 too.
fn decode(b: &[u8]) -> String {
    if b.starts_with(&[0xFF, 0xFE]) {
        let w: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&w)
    } else {
        String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)).into_owned()
    }
}

fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{name}>"))? + start;
    Some(&xml[start..end])
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

pub fn parse_task_xml(path: &str, xml: &str) -> Option<TaskInfo> {
    let exec = tag(xml, "Exec");
    let command = match exec {
        Some(e) => {
            let prog = unescape(tag(e, "Command").unwrap_or("").trim());
            let args = unescape(tag(e, "Arguments").unwrap_or("").trim());
            let prog = prog.trim_matches('"');
            if args.is_empty() {
                format!("\"{prog}\"")
            } else {
                format!("\"{prog}\" {args}")
            }
        }
        None => String::new(),
    };
    let settings = tag(xml, "Settings").unwrap_or("");
    let enabled = tag(settings, "Enabled")
        .map(|v| v.trim() != "false")
        .unwrap_or(true);
    let triggers = tag(xml, "Triggers").unwrap_or("");
    Some(TaskInfo {
        path: path.to_string(),
        command,
        enabled,
        logon: triggers.contains("<LogonTrigger"),
        boot: triggers.contains("<BootTrigger"),
    })
}

/// All tasks visible to the current user. Microsoft's own tasks are excluded.
pub fn list() -> Vec<Task> {
    all()
        .into_iter()
        .map(|t| Task {
            path: t.path,
            command: t.command,
            enabled: t.enabled,
        })
        .collect()
}

/// Columns of `schtasks /query /fo csv /v`: 0 HostName, 1 TaskName, 3 Status, 8 Task To Run.
pub fn parse_csv(out: &str) -> Vec<Task> {
    let mut seen = std::collections::HashSet::new();
    out.lines()
        .filter_map(|line| {
            let cols = split_csv_line(line);
            if cols.len() < 9 {
                return None;
            }
            let path = cols[1].clone();
            if !path.starts_with('\\') || path.to_lowercase().starts_with(r"\microsoft\") {
                return None;
            }
            if !seen.insert(path.clone()) {
                return None; // one row per trigger; keep the first
            }
            let status = cols[3].to_lowercase();
            Some(Task {
                path,
                command: cols[8].clone(),
                enabled: !(status.contains("disabled") || status.contains("devre dışı")),
            })
        })
        .collect()
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => cols.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    cols.push(cur);
    cols
}

/// Tasks that start at sign-in or at boot: (full task path, is_boot, enabled, command).
/// Trigger class names (`MSFT_TaskLogonTrigger`, `MSFT_TaskBootTrigger`) are not localised,
/// unlike `schtasks` output.
pub fn startup_tasks() -> Vec<(String, bool, bool, String)> {
    let tasks = all();
    if !STORE_READABLE.load(std::sync::atomic::Ordering::Relaxed) {
        return startup_tasks_ps();
    }
    tasks
        .into_iter()
        .filter(|t| t.logon || t.boot)
        .map(|t| (t.path, t.boot, t.enabled, t.command))
        .collect()
}

/// PowerShell fallback for trigger detection when the task store is not readable.
fn startup_tasks_ps() -> Vec<(String, bool, bool, String)> {
    let script = "Get-ScheduledTask | Where-Object { $_.TaskPath -notlike '\\Microsoft\\*' } | ForEach-Object { \
        $k = @($_.Triggers | ForEach-Object { $_.CimClass.CimClassName }); \
        if ($k -contains 'MSFT_TaskLogonTrigger' -or $k -contains 'MSFT_TaskBootTrigger') { \
          $a = @($_.Actions | Where-Object { $_.Execute } | Select-Object -First 1); \
          [pscustomobject]@{ Path = $_.TaskPath + $_.TaskName; Boot = ($k -contains 'MSFT_TaskBootTrigger'); \
            Enabled = ($_.State -ne 'Disabled'); Command = if ($a) { ('\"' + $a.Execute.Trim([char]34) + '\" ' + $a.Arguments).Trim() } else { '' } } } } \
        | ConvertTo-Json -Compress";
    let Ok((true, out)) = sys::powershell(script) else {
        return Vec::new();
    };
    parse_startup_json(&out)
}

pub fn parse_startup_json(out: &str) -> Vec<(String, bool, bool, String)> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(out.trim()) else {
        return Vec::new();
    };
    let items = match v {
        serde_json::Value::Array(a) => a,
        o @ serde_json::Value::Object(_) => vec![o],
        _ => return Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|t| {
            Some((
                t.get("Path")?.as_str()?.to_string(),
                t.get("Boot").and_then(|b| b.as_bool()).unwrap_or(false),
                t.get("Enabled").and_then(|b| b.as_bool()).unwrap_or(true),
                t.get("Command")
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string(),
            ))
        })
        .collect()
}

pub fn export_xml(path: &str) -> std::io::Result<String> {
    let (ok, out) = sys::run_capture("schtasks.exe", &["/query", "/tn", path, "/xml", "ONE"])?;
    if ok {
        Ok(out)
    } else {
        Err(std::io::Error::other(out))
    }
}

pub fn delete(path: &str) -> std::io::Result<()> {
    invalidate();
    let (ok, out) = sys::run_capture("schtasks.exe", &["/delete", "/tn", path, "/f"])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out))
    }
}

pub fn create_from_xml(path: &str, xml_file: &std::path::Path) -> std::io::Result<()> {
    invalidate();
    let f = xml_file.to_string_lossy();
    let (ok, out) = sys::run_capture("schtasks.exe", &["/create", "/tn", path, "/xml", &f, "/f"])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out))
    }
}

/// Register (or replace) a task from an XML definition.
pub fn register(path: &str, xml: &str) -> std::io::Result<()> {
    let file = std::env::temp_dir().join(format!(
        "raze-task-{}-{}.xml",
        std::process::id(),
        path.len()
    ));
    // schtasks reads UTF-16 with a BOM most reliably.
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(|u| u.to_le_bytes()));
    std::fs::write(&file, bytes)?;
    let r = create_from_xml(path, &file);
    let _ = std::fs::remove_file(&file);
    r
}

/// `<value>` with XML's five special characters escaped.
pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// `DOMAIN\user` of the signed-in account, for task triggers and principals.
pub fn current_user() -> String {
    format!(
        "{}\\{}",
        sys::env("USERDOMAIN").unwrap_or_default(),
        sys::env("USERNAME").unwrap_or_default()
    )
}

pub fn set_enabled(path: &str, enabled: bool) -> std::io::Result<()> {
    invalidate();
    let flag = if enabled { "/enable" } else { "/disable" };
    let (ok, out) = sys::run_capture("schtasks.exe", &["/change", "/tn", path, flag])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_task_store_xml() {
        let xml = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task><Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
<Settings><Enabled>false</Enabled></Settings>
<Actions><Exec><Command>"C:\Program Files\Acme\up.exe"</Command><Arguments>--quiet &amp; more</Arguments></Exec></Actions></Task>"#;
        let t = parse_task_xml(r"\Acme Updater", xml).unwrap();
        assert_eq!(
            t.command,
            r#""C:\Program Files\Acme\up.exe" --quiet & more"#
        );
        assert!(!t.enabled && t.logon && !t.boot);
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(xml.encode_utf16().flat_map(|u| u.to_le_bytes()))
            .collect();
        assert!(decode(&utf16).contains("<LogonTrigger>"));
    }

    #[test]
    fn parses_startup_task_json() {
        let one =
            r#"{"Path":"\\Acme Updater","Boot":false,"Enabled":true,"Command":"\"C:\\a.exe\" /x"}"#;
        let t = parse_startup_json(one);
        assert_eq!(
            t,
            vec![(
                r"\Acme Updater".to_string(),
                false,
                true,
                r#""C:\a.exe" /x"#.to_string()
            )]
        );
        assert_eq!(parse_startup_json(&format!("[{one},{one}]")).len(), 2);
    }

    #[test]
    fn parses_positional_csv_and_skips_microsoft() {
        let out = concat!(
            r#""PC","\Acme\Updater","N/A","Ready","Interactive","N/A","0","me","""C:\Program Files\Acme\up.exe"" /check","x""#,
            "\n",
            r#""PC","\Acme\Updater","N/A","Ready","Interactive","N/A","0","me","dup","x""#,
            "\n",
            r#""PC","\Microsoft\Windows\Defrag\ScheduledDefrag","N/A","Ready","x","N/A","0","me","defrag.exe","x""#,
            "\n",
            r#""PC","\Off","N/A","Disabled","x","N/A","0","me","off.exe","x""#,
            "\n",
        );
        let t = parse_csv(out);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].command, r#""C:\Program Files\Acme\up.exe" /check"#);
        assert!(t[0].enabled);
        assert!(!t[1].enabled);
    }
}
