//! Scheduled tasks via `schtasks.exe`. CSV columns are positional because headers are localised.

use crate::sys;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// Full task path, e.g. `\Vendor\UpdateTask`.
    pub path: String,
    pub command: String,
    pub enabled: bool,
}

/// All tasks visible to the current user. Microsoft's own tasks are excluded.
pub fn list() -> Vec<Task> {
    let Ok((true, out)) = sys::run_capture("schtasks.exe", &["/query", "/fo", "csv", "/v", "/nh"])
    else {
        return Vec::new();
    };
    parse_csv(&out)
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
    let (ok, out) = sys::run_capture("schtasks.exe", &["/delete", "/tn", path, "/f"])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out))
    }
}

pub fn create_from_xml(path: &str, xml_file: &std::path::Path) -> std::io::Result<()> {
    let f = xml_file.to_string_lossy();
    let (ok, out) = sys::run_capture("schtasks.exe", &["/create", "/tn", path, "/xml", &f, "/f"])?;
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other(out))
    }
}

pub fn set_enabled(path: &str, enabled: bool) -> std::io::Result<()> {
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
