//! Install log library: portable install traces that can be shared between machines.
//!
//! A log records what an installer added, with machine-specific folders replaced by
//! environment tokens (`%LOCALAPPDATA%\Vendor`). Logs live in `<data>\library\*.json`. When an
//! app is uninstalled, a log whose app name matches is expanded on this machine and every item
//! that exists here becomes a high-confidence leftover.

use std::path::{Path, PathBuf};

use raze_core::leftover::{Leftover, TraceKind};
use raze_core::model::InstalledApp;
use raze_core::snapshot::{Change, ChangeKind, Domain};
use raze_core::text::{base_name, squash};
use serde::{Deserialize, Serialize};

use crate::{reg, sys};

pub const SCHEMA: &str = "raze.trace/1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogItem {
    pub domain: Domain,
    /// Path with environment tokens, e.g. `%PROGRAMFILES%\Vendor\App`.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstallLog {
    pub schema: String,
    pub app_name: String,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    pub created: String,
    pub items: Vec<LogItem>,
}

pub fn library_dir() -> PathBuf {
    sys::data_dir().join("library")
}

/// Machine folders, most specific first, and the token that replaces each.
fn tokens() -> Vec<(String, &'static str)> {
    let mut v: Vec<(String, &'static str)> = [
        ("LOCALAPPDATA", "%LOCALAPPDATA%"),
        ("APPDATA", "%APPDATA%"),
        ("ProgramData", "%PROGRAMDATA%"),
        ("ProgramFiles(x86)", "%PROGRAMFILES(X86)%"),
        ("ProgramFiles", "%PROGRAMFILES%"),
        ("CommonProgramFiles(x86)", "%COMMONPROGRAMFILES(X86)%"),
        ("CommonProgramFiles", "%COMMONPROGRAMFILES%"),
        ("PUBLIC", "%PUBLIC%"),
        ("USERPROFILE", "%USERPROFILE%"),
        ("SystemRoot", "%SYSTEMROOT%"),
    ]
    .into_iter()
    .filter_map(|(var, token)| {
        sys::env(var).map(|v| (v.to_lowercase().trim_end_matches('\\').to_string(), token))
    })
    .collect();
    v.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
    v
}

/// `c:\users\me\appdata\local\vendor` -> `%LOCALAPPDATA%\vendor`; `HKU\<sid>\...` -> `HKCU\...`.
pub fn tokenize(path: &str, tokens: &[(String, &'static str)]) -> String {
    let lower = path.to_lowercase();
    for (prefix, token) in tokens {
        if lower == *prefix || lower.starts_with(&format!("{prefix}\\")) {
            return format!("{token}{}", &path[prefix.len()..]);
        }
    }
    if lower.starts_with("hku\\") {
        // HKU\<sid>\tail -> HKCU\tail, keeping the original casing of the tail.
        if let Some((_, tail)) = path[4..].split_once('\\') {
            return format!("HKCU\\{tail}");
        }
    }
    path.to_string()
}

/// Turn the recorded changes of a trace into a portable log (added items only).
pub fn from_changes(
    app_name: &str,
    publisher: Option<&str>,
    version: Option<&str>,
    changes: &[Change],
) -> InstallLog {
    let t = tokens();
    let mut items: Vec<LogItem> = changes
        .iter()
        .filter(|c| c.kind == ChangeKind::Added)
        .map(|c| LogItem {
            domain: c.domain,
            path: tokenize(&c.path, &t),
            value: c.value.clone(),
        })
        .collect();
    items.sort_by(|a, b| (a.domain, &a.path, &a.value).cmp(&(b.domain, &b.path, &b.value)));
    items.dedup();
    InstallLog {
        schema: SCHEMA.into(),
        app_name: app_name.into(),
        publisher: publisher.map(str::to_string),
        version: version.map(str::to_string),
        created: chrono::Utc::now().format("%Y-%m-%d").to_string(),
        items,
    }
}

pub fn save_to(log: &InstallLog, path: &Path) -> std::io::Result<()> {
    std::fs::write(
        path,
        serde_json::to_vec_pretty(log).map_err(std::io::Error::other)?,
    )
}

/// Validate a log file and copy it into the library. Returns the stored log.
pub fn import(path: &Path) -> std::io::Result<InstallLog> {
    let log: InstallLog =
        serde_json::from_slice(&std::fs::read(path)?).map_err(std::io::Error::other)?;
    if log.schema != SCHEMA {
        return Err(std::io::Error::other(format!(
            "not a Raze install log (schema {})",
            log.schema
        )));
    }
    let dir = library_dir();
    std::fs::create_dir_all(&dir)?;
    let name = format!(
        "{}.json",
        squash(&base_name(&log.app_name))
            .chars()
            .take(60)
            .collect::<String>()
    );
    save_to(&log, &dir.join(name))?;
    Ok(log)
}

pub fn list() -> Vec<InstallLog> {
    let mut v: Vec<InstallLog> = std::fs::read_dir(library_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .filter(|l: &InstallLog| l.schema == SCHEMA)
        .collect();
    v.sort_by_key(|l| l.app_name.to_lowercase());
    v
}

pub fn remove(app_name: &str) -> std::io::Result<()> {
    let name = format!(
        "{}.json",
        squash(&base_name(app_name))
            .chars()
            .take(60)
            .collect::<String>()
    );
    std::fs::remove_file(library_dir().join(name))
}

/// The library log for an app, matched by its name without version or architecture.
pub fn for_app(app: &InstalledApp) -> Option<InstallLog> {
    let want = squash(&base_name(&app.name));
    list()
        .into_iter()
        .find(|l| squash(&base_name(&l.app_name)) == want)
}

fn kind_of(domain: Domain) -> TraceKind {
    match domain {
        Domain::File => TraceKind::File,
        Domain::Folder => TraceKind::Folder,
        Domain::RegistryKey => TraceKind::RegistryKey,
        Domain::RegistryValue => TraceKind::RegistryValue,
        Domain::Service => TraceKind::Service,
        Domain::Task => TraceKind::ScheduledTask,
    }
}

fn exists(kind: TraceKind, path: &str, value: Option<&str>) -> bool {
    match kind {
        TraceKind::File | TraceKind::Folder | TraceKind::Shortcut => Path::new(path).exists(),
        TraceKind::RegistryKey => reg::exists(path),
        TraceKind::RegistryValue => reg::open(path)
            .ok()
            .zip(value)
            .is_some_and(|(k, v)| k.get_raw_value(v).is_ok()),
        TraceKind::Service => {
            reg::exists(&format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{path}"))
        }
        TraceKind::ScheduledTask => crate::tasks::list()
            .iter()
            .any(|t| t.path.eq_ignore_ascii_case(path)),
        _ => false,
    }
}

/// Leftovers a log describes that exist on this machine, with the given reason.
pub fn leftovers_from(
    log_items: impl IntoIterator<Item = (Domain, String, Option<String>)>,
    confidence: u8,
    reason: &str,
) -> Vec<Leftover> {
    let mut out = Vec::new();
    for (domain, raw_path, value) in log_items {
        let kind = kind_of(domain);
        let path = sys::expand_env(&raw_path);
        if !exists(kind, &path, value.as_deref()) {
            continue;
        }
        let size = if matches!(kind, TraceKind::File | TraceKind::Folder) {
            raze_core::scan::size_of(Path::new(&path))
        } else {
            0
        };
        out.push(Leftover {
            kind,
            path,
            value,
            size_bytes: size,
            confidence,
            reasons: vec![reason.to_string()],
            selected: true,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_most_specific_folder_first() {
        let t = vec![
            (r"c:\users\me\appdata\local".to_string(), "%LOCALAPPDATA%"),
            (r"c:\users\me".to_string(), "%USERPROFILE%"),
        ];
        assert_eq!(
            tokenize(r"C:\Users\me\AppData\Local\Vendor\App", &t),
            r"%LOCALAPPDATA%\Vendor\App"
        );
        assert_eq!(
            tokenize(r"C:\Users\me\Desktop\App.lnk", &t),
            r"%USERPROFILE%\Desktop\App.lnk"
        );
        assert_eq!(
            tokenize(r"HKU\S-1-5-21-1\Software\Vendor", &t),
            r"HKCU\Software\Vendor"
        );
        assert_eq!(tokenize(r"D:\Games\App", &t), r"D:\Games\App");
    }

    #[test]
    fn logs_keep_only_added_items_sorted() {
        let changes = vec![
            Change {
                domain: Domain::Folder,
                kind: ChangeKind::Added,
                path: r"C:\B".into(),
                value: None,
            },
            Change {
                domain: Domain::File,
                kind: ChangeKind::Modified,
                path: r"C:\x".into(),
                value: None,
            },
            Change {
                domain: Domain::Folder,
                kind: ChangeKind::Added,
                path: r"C:\A".into(),
                value: None,
            },
        ];
        let log = from_changes("App 1.0", None, None, &changes);
        assert_eq!(log.items.len(), 2);
        assert_eq!(log.items[0].path, r"C:\A");
        assert_eq!(log.schema, SCHEMA);
    }
}
