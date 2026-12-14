//! Leftover items and the hard safety rules that apply to them regardless of score.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceKind {
    File,
    Folder,
    RegistryKey,
    /// `path` is `<key>` and `value` names the value inside it.
    RegistryValue,
    Service,
    ScheduledTask,
    /// A Run/RunOnce value or a Startup-folder shortcut.
    Startup,
    Shortcut,
    Firewall,
}

impl TraceKind {
    pub fn is_registry(self) -> bool {
        matches!(self, TraceKind::RegistryKey | TraceKind::RegistryValue)
    }
}

/// Something the scanner found that might belong to an uninstalled app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Leftover {
    pub kind: TraceKind,
    /// Filesystem path, registry key path (`HKLM\...`), service name or task path.
    pub path: String,
    /// For [`TraceKind::RegistryValue`] and [`TraceKind::Startup`] entries that live in the registry.
    pub value: Option<String>,
    pub size_bytes: u64,
    /// 0..=100, from [`crate::scoring`].
    pub confidence: u8,
    pub reasons: Vec<String>,
    /// Preselected for removal at the depth that produced it.
    pub selected: bool,
}

impl Leftover {
    /// Stable sort key: kind first, then path. Reports and diffs depend on this order.
    pub fn sort_key(&self) -> (TraceKind, String, Option<String>) {
        (self.kind, self.path.to_lowercase(), self.value.clone())
    }
}

/// Folders that must never be deleted as a whole, whatever any heuristic says.
/// Compared case-insensitively after environment expansion, without trailing separators.
const PROTECTED_DIR_SUFFIXES: &[&str] = &[
    r"\windows",
    r"\windows\system32",
    r"\windows\syswow64",
    r"\windows\winsxs",
    r"\program files",
    r"\program files (x86)",
    r"\program files\common files",
    r"\program files (x86)\common files",
    r"\programdata",
    r"\programdata\microsoft",
    r"\users",
    r"\users\public",
    r"\appdata",
    r"\appdata\local",
    r"\appdata\roaming",
    r"\appdata\locallow",
    r"\appdata\local\temp",
    r"\appdata\local\programs",
    r"\appdata\local\microsoft",
    r"\appdata\roaming\microsoft",
    r"\start menu\programs",
    r"\start menu\programs\startup",
    r"\documents",
    r"\desktop",
    r"\downloads",
];

/// Registry keys that must never be deleted as a whole.
const PROTECTED_KEYS: &[&str] = &[
    r"hklm",
    r"hkcu",
    r"hku",
    r"hklm\software",
    r"hkcu\software",
    r"hklm\software\wow6432node",
    r"hklm\software\microsoft",
    r"hkcu\software\microsoft",
    r"hklm\software\wow6432node\microsoft",
    r"hklm\software\classes",
    r"hkcu\software\classes",
    r"hklm\software\policies",
    r"hkcu\software\policies",
    r"hklm\system",
    r"hklm\system\currentcontrolset",
    r"hklm\system\currentcontrolset\services",
    r"hklm\software\microsoft\windows",
    r"hklm\software\microsoft\windows\currentversion",
    r"hklm\software\microsoft\windows\currentversion\uninstall",
    r"hklm\software\wow6432node\microsoft\windows\currentversion\uninstall",
    r"hkcu\software\microsoft\windows\currentversion\uninstall",
    r"hklm\software\microsoft\windows\currentversion\run",
    r"hklm\software\microsoft\windows\currentversion\runonce",
    r"hkcu\software\microsoft\windows\currentversion\run",
    r"hkcu\software\microsoft\windows\currentversion\runonce",
    r"hklm\software\microsoft\windows nt",
    r"hklm\software\microsoft\windows nt\currentversion",
];

/// Services that belong to Windows. A leftover scan must never offer them.
const PROTECTED_SERVICE_PREFIXES: &[&str] = &[
    "wuauserv",
    "windefend",
    "mpssvc",
    "bits",
    "cryptsvc",
    "trustedinstaller",
    "eventlog",
    "rpcss",
    "lsm",
    "schedule",
    "winmgmt",
    "dhcp",
    "dnscache",
    "netlogon",
    "sense",
    "wscsvc",
];

fn normalise_path(p: &str) -> String {
    let mut s = p.replace('/', "\\").to_lowercase();
    while s.ends_with('\\') {
        s.pop();
    }
    s
}

fn normalise_key(k: &str) -> String {
    let s = normalise_path(k);
    s.replacen("hkey_local_machine", "hklm", 1)
        .replacen("hkey_current_user", "hkcu", 1)
        .replacen("hkey_users", "hku", 1)
}

/// True if Raze must refuse to remove this item no matter what.
pub fn is_protected(kind: TraceKind, path: &str) -> bool {
    match kind {
        TraceKind::Folder | TraceKind::File | TraceKind::Shortcut => {
            let p = normalise_path(path);
            if p.len() <= 3 {
                return true; // drive roots like `c:` or `c:\`
            }
            // A user profile root: `<drive>\users\<name>`.
            let parts: Vec<&str> = p.split('\\').collect();
            if kind == TraceKind::Folder && parts.len() == 3 && parts[1] == "users" {
                return true;
            }
            // Store packages are managed by Windows: removed as packages, never as files.
            if p.contains(r"\program files\windowsapps") || p.contains(r"\windows\systemapps") {
                return true;
            }
            PROTECTED_DIR_SUFFIXES
                .iter()
                .any(|suffix| p.ends_with(suffix))
                || (kind == TraceKind::File && p.contains(r"\windows\system32\"))
        }
        TraceKind::RegistryKey => {
            let k = normalise_key(path);
            // Strip a `hku\<sid>` prefix so per-user keys get the same protection as HKCU.
            let k = match k.strip_prefix("hku\\") {
                Some(rest) => match rest.split_once('\\') {
                    Some((_sid, tail)) => format!("hkcu\\{tail}"),
                    None => return true,
                },
                None => k,
            };
            PROTECTED_KEYS.contains(&k.as_str())
        }
        TraceKind::Service => {
            let s = path.to_ascii_lowercase();
            PROTECTED_SERVICE_PREFIXES.iter().any(|p| s == *p)
        }
        TraceKind::RegistryValue
        | TraceKind::ScheduledTask
        | TraceKind::Startup
        | TraceKind::Firewall => {
            let p = normalise_path(path);
            kind == TraceKind::ScheduledTask && p.starts_with(r"\microsoft\")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_system_folders() {
        assert!(is_protected(TraceKind::Folder, r"C:\Program Files"));
        assert!(is_protected(TraceKind::Folder, r"C:\Program Files\"));
        assert!(is_protected(TraceKind::Folder, r"C:\Users\ethem"));
        assert!(is_protected(
            TraceKind::Folder,
            r"C:\Users\ethem\AppData\Roaming"
        ));
        assert!(is_protected(TraceKind::Folder, r"C:\"));
        assert!(!is_protected(TraceKind::Folder, r"C:\Program Files\Foo"));
        assert!(is_protected(
            TraceKind::Folder,
            r"C:\Program Files\WindowsApps\Vendor.App_1.0_x64__abc"
        ));
        assert!(!is_protected(
            TraceKind::Folder,
            r"C:\Users\ethem\AppData\Roaming\Foo"
        ));
    }

    #[test]
    fn protects_registry_roots() {
        assert!(is_protected(
            TraceKind::RegistryKey,
            r"HKEY_LOCAL_MACHINE\SOFTWARE"
        ));
        assert!(is_protected(
            TraceKind::RegistryKey,
            r"HKCU\Software\Microsoft"
        ));
        assert!(is_protected(
            TraceKind::RegistryKey,
            r"HKU\S-1-5-21-1\Software\Microsoft\Windows\CurrentVersion\Run"
        ));
        assert!(!is_protected(TraceKind::RegistryKey, r"HKCU\Software\Foo"));
    }

    #[test]
    fn protects_windows_tasks_and_services() {
        assert!(is_protected(
            TraceKind::ScheduledTask,
            r"\Microsoft\Windows\Defrag\ScheduledDefrag"
        ));
        assert!(!is_protected(TraceKind::ScheduledTask, r"\FooUpdater"));
        assert!(is_protected(TraceKind::Service, "WinDefend"));
        assert!(!is_protected(TraceKind::Service, "FooUpdateSvc"));
    }
}
