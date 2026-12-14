//! Domain model shared by every Raze front end.

use serde::{Deserialize, Serialize};

/// Where an installed application was discovered.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// A classic `...\CurrentVersion\Uninstall\<key>` entry (MSI or EXE installer).
    Registry {
        hive: Hive,
        view: Arch,
        key: String,
    },
    Winget {
        id: String,
    },
    Chocolatey {
        id: String,
    },
    Scoop {
        bucket: String,
    },
    Msix {
        package_full_name: String,
    },
}

impl Source {
    pub fn label(&self) -> &'static str {
        match self {
            Source::Registry { .. } => "win32",
            Source::Winget { .. } => "winget",
            Source::Chocolatey { .. } => "choco",
            Source::Scoop { .. } => "scoop",
            Source::Msix { .. } => "msix",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Hive {
    Hklm,
    Hkcu,
    /// Another user's hive, mounted under `HKEY_USERS\<sid>`.
    Hku,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    X64,
    X86,
    Arm64,
    Any,
}

impl std::fmt::Display for Arch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Arch::X64 => "x64",
            Arch::X86 => "x86",
            Arch::Arm64 => "arm64",
            Arch::Any => "any",
        })
    }
}

/// One installed application, normalised across every source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstalledApp {
    /// Stable identifier: `<source-label>:<source key>`.
    pub id: String,
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    /// `YYYY-MM-DD` when known.
    pub install_date: Option<String>,
    pub install_location: Option<String>,
    pub uninstall_command: Option<String>,
    pub quiet_uninstall_command: Option<String>,
    pub size_bytes: Option<u64>,
    pub arch: Arch,
    pub source: Source,
    pub icon_path: Option<String>,
    /// True for system components and updates hidden from the classic Control Panel.
    pub system_component: bool,
    /// SID or user name when the app is installed for a single user.
    pub user_scope: Option<String>,
    /// A package manager that also tracks this app (WinGet, Chocolatey, Scoop). Uninstalling
    /// through it keeps the manager's own database consistent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_by: Option<Source>,
}

impl InstalledApp {
    pub fn is_msi(&self) -> bool {
        self.uninstall_command
            .as_deref()
            .map(|c| c.to_ascii_lowercase().contains("msiexec"))
            .unwrap_or(false)
    }
}

/// How hard Raze looks for traces after the vendor uninstaller has finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Depth {
    /// Only exact hits: the install folder, the uninstall key, items named exactly like the app.
    Safe,
    /// Adds publisher folders, per-user data, services and tasks. The default.
    Moderate,
    /// Adds fuzzy name matches and deep registry walks. Everything still needs a confidence score.
    Advanced,
}

impl Depth {
    /// Minimum confidence an item must reach to be *preselected* for removal at this depth.
    pub fn preselect_threshold(self) -> u8 {
        match self {
            Depth::Safe => 90,
            Depth::Moderate => 75,
            Depth::Advanced => 60,
        }
    }

    /// Minimum confidence an item must reach to be *shown* at all.
    pub fn show_threshold(self) -> u8 {
        match self {
            Depth::Safe => 80,
            Depth::Moderate => 50,
            Depth::Advanced => 30,
        }
    }
}

impl std::str::FromStr for Depth {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "safe" => Ok(Depth::Safe),
            "moderate" => Ok(Depth::Moderate),
            "advanced" => Ok(Depth::Advanced),
            other => Err(format!("unknown depth `{other}` (safe|moderate|advanced)")),
        }
    }
}
