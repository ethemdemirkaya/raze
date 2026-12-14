//! Startup impact score: an estimate of how much boot time an autorun entry costs.
//!
//! Windows does not expose a reliable per-app boot cost without ETW boot tracing, so this is a
//! transparent heuristic. Inputs are cheap facts; the estimate and every factor are shown.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupLocation {
    RunKeyMachine,
    RunKeyUser,
    RunOnce,
    StartupFolder,
    ScheduledTaskLogon,
    ScheduledTaskBoot,
    Service,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupEntry {
    pub name: String,
    pub location: StartupLocation,
    /// Registry key, folder or task path that holds it.
    pub source: String,
    pub command: String,
    /// Resolved image path, if it exists.
    pub image: Option<String>,
    pub image_size: Option<u64>,
    pub publisher: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Impact {
    /// Estimated delay added to boot-to-usable-desktop, in milliseconds.
    pub est_ms: u32,
    pub level: ImpactLevel,
    pub factors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImpactLevel {
    None,
    Low,
    Medium,
    High,
}

/// Known heavyweight launchers: they pull a runtime or start a big UI at logon.
const HEAVY: &[(&str, u32, &str)] = &[
    ("electron", 900, "Electron app"),
    ("update.exe", 600, "Squirrel updater"),
    ("java", 800, "Java runtime"),
    ("javaw", 800, "Java runtime"),
    ("python", 400, "Python runtime"),
    ("node.exe", 500, "Node.js runtime"),
    ("powershell", 350, "PowerShell host"),
    ("pwsh", 350, "PowerShell host"),
    ("wscript", 150, "script host"),
    ("cscript", 150, "script host"),
    ("rundll32", 120, "rundll32 host"),
];

pub fn impact(e: &StartupEntry) -> Impact {
    let mut factors = Vec::new();
    if !e.enabled {
        return Impact {
            est_ms: 0,
            level: ImpactLevel::None,
            factors: vec!["disabled".into()],
        };
    }
    let mut ms: u32 = match e.location {
        StartupLocation::Service => 120,
        StartupLocation::ScheduledTaskBoot => 150,
        _ => 200,
    };
    factors.push("base cost of a logon process".into());

    let cmd = e.command.to_lowercase();
    for (needle, cost, label) in HEAVY {
        if cmd.contains(needle) {
            ms += cost;
            factors.push(format!("{label} (+{cost} ms)"));
            break;
        }
    }

    if let Some(size) = e.image_size {
        // Cold-start reads: ~1 ms per 2 MiB of image, capped; a proxy for how much has to load.
        let io = ((size / (2 << 20)) as u32).min(800);
        if io > 0 {
            ms += io;
            factors.push(format!("{} MiB image (+{io} ms)", size >> 20));
        }
    } else if e.image.is_none() {
        factors.push("target missing: costs a failed launch, safe to remove".into());
        ms = 50;
    }

    if matches!(
        e.location,
        StartupLocation::RunKeyMachine | StartupLocation::Service
    ) {
        factors.push("runs for every user".into());
    }
    if cmd.contains("--minimized")
        || cmd.contains("/background")
        || cmd.contains("-silent")
        || cmd.contains("--hidden")
    {
        factors.push("starts hidden in the tray".into());
    }

    let level = match ms {
        0..=99 => ImpactLevel::None,
        100..=399 => ImpactLevel::Low,
        400..=899 => ImpactLevel::Medium,
        _ => ImpactLevel::High,
    };
    Impact {
        est_ms: ms,
        level,
        factors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(cmd: &str, size: Option<u64>) -> StartupEntry {
        StartupEntry {
            name: "x".into(),
            location: StartupLocation::RunKeyUser,
            source: "HKCU\\...\\Run".into(),
            command: cmd.into(),
            image: Some(cmd.into()),
            image_size: size,
            publisher: None,
            enabled: true,
        }
    }

    #[test]
    fn heavy_launchers_rank_above_native_trays() {
        let i = impact(&entry(
            r"C:\Users\u\AppData\Local\Discord\Update.exe --processStart Discord.exe",
            Some(150 << 20),
        ));
        assert!(i.level >= ImpactLevel::Medium, "{i:?}");
        assert!(i.est_ms > 800, "{i:?}");
    }

    #[test]
    fn small_native_tray_is_low() {
        let i = impact(&entry(r"C:\Program Files\Tiny\tray.exe", Some(1 << 20)));
        assert_eq!(i.level, ImpactLevel::Low);
    }

    #[test]
    fn disabled_costs_nothing() {
        let mut e = entry("x.exe", Some(1 << 30));
        e.enabled = false;
        assert_eq!(impact(&e).est_ms, 0);
    }
}
