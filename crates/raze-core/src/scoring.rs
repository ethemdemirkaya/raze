//! Orphan Intelligence: how sure are we that a trace belongs to the app being removed?
//!
//! Each signal is an independent probability that the item belongs to the app. Signals are
//! combined with a noisy-OR (`1 - Π(1 - pᵢ)`), so two weak hints add up but never exceed a
//! strong one by much. Penalties multiply the result down. Every signal that fired is kept as a
//! human-readable reason, so the UI can always answer "why is this here?".

use crate::leftover::{is_protected, TraceKind};
use crate::model::InstalledApp;
use crate::text::{base_name, squash, token_overlap, tokens};

/// What we know about the app being removed, precomputed once per scan.
#[derive(Debug, Clone)]
pub struct Fingerprint {
    pub name_tokens: Vec<String>,
    pub name_squashed: String,
    /// Squashed base name with versions stripped (`"7zip"` for `"7-Zip 24.08 (x64)"`).
    pub base_squashed: String,
    pub publisher_tokens: Vec<String>,
    pub publisher_squashed: Option<String>,
    /// Lowercase, no trailing separator.
    pub install_location: Option<String>,
    /// Same folder with its original casing, for display and filesystem calls.
    pub install_location_display: Option<String>,
    /// `YYYY-MM-DD`.
    pub install_date: Option<String>,
    /// Lowercase executable names found in the install folder or the uninstall command.
    pub executables: Vec<String>,
    /// The app's own uninstall registry key, lowercase, when it has one.
    pub uninstall_key: Option<String>,
}

impl Fingerprint {
    pub fn of(app: &InstalledApp) -> Self {
        let base = base_name(&app.name);
        let display_location = app
            .install_location
            .as_deref()
            .map(|l| {
                l.trim()
                    .trim_matches('"')
                    .replace('/', "\\")
                    .trim_end_matches('\\')
                    .to_string()
            })
            .filter(|l| l.len() > 3);
        let publisher_squashed = app
            .publisher
            .as_deref()
            .map(|p| tokens(p).concat())
            .filter(|s| s.len() >= 3);
        let mut executables = Vec::new();
        for cmd in [&app.uninstall_command, &app.quiet_uninstall_command]
            .into_iter()
            .flatten()
        {
            if let Some(exe) = exe_name(cmd) {
                if !GENERIC_EXES.contains(&exe.as_str()) && !executables.contains(&exe) {
                    executables.push(exe);
                }
            }
        }
        Fingerprint {
            name_tokens: tokens(&base),
            name_squashed: squash(&app.name),
            base_squashed: squash(&base),
            publisher_tokens: app.publisher.as_deref().map(tokens).unwrap_or_default(),
            publisher_squashed,
            install_location: display_location.as_ref().map(|l| l.to_lowercase()),
            install_location_display: display_location,
            install_date: app.install_date.clone(),
            executables,
            uninstall_key: match &app.source {
                crate::model::Source::Registry { key, .. } if !key.is_empty() => {
                    Some(key.to_lowercase())
                }
                _ => None,
            },
        }
    }
}

/// Uninstaller executables that tell us nothing about the app.
const GENERIC_EXES: &[&str] = &[
    "msiexec.exe",
    "rundll32.exe",
    "cmd.exe",
    "powershell.exe",
    "uninstall.exe",
    "uninst.exe",
    "unins000.exe",
    "setup.exe",
    "update.exe",
    "uninstaller.exe",
];

fn exe_name(cmd: &str) -> Option<String> {
    let cmd = cmd.trim();
    let path = if let Some(rest) = cmd.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        let lower = cmd.to_ascii_lowercase();
        let end = lower.find(".exe").map(|i| i + 4).unwrap_or(cmd.len());
        &cmd[..end]
    };
    let leaf = path.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    leaf.ends_with(".exe").then_some(leaf)
}

/// One thing the scanner found, described in terms the scorer understands.
#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub kind: Option<TraceKind>,
    /// Full path (filesystem, registry key, task path) or service name.
    pub path: String,
    /// Paths this item points at: service `ImagePath`, task action, Run value data, shortcut target.
    pub references: Vec<String>,
    /// Display name / description, for services and tasks.
    pub display_name: Option<String>,
    /// Authenticode signer of the item (or of what it references).
    pub signer: Option<String>,
    /// `YYYY-MM-DD` creation date when known.
    pub created: Option<String>,
    /// How many *other* still-installed apps also match this candidate (sibling correlation).
    pub claimed_by_others: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub confidence: u8,
    pub reasons: Vec<String>,
    /// The item is inside, or points into, the app's install folder: the strongest evidence.
    pub location: bool,
}

struct Acc {
    keep: f32,
    penalty: f32,
    reasons: Vec<String>,
}

impl Acc {
    fn signal(&mut self, p: f32, reason: impl Into<String>) {
        self.keep *= 1.0 - p.clamp(0.0, 0.99);
        self.reasons.push(reason.into());
    }
    fn penalise(&mut self, factor: f32, reason: impl Into<String>) {
        self.penalty *= factor;
        self.reasons.push(reason.into());
    }
}

fn leaf(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
}

fn parent_leaf(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let (parent, _) = trimmed.rsplit_once(['\\', '/'])?;
    Some(leaf(parent))
}

fn is_under(path: &str, root: &str) -> bool {
    let p = path.trim_matches('"').to_lowercase().replace('/', "\\");
    p == root || p.starts_with(&format!("{root}\\"))
}

/// Score one candidate against one app.
pub fn score(fp: &Fingerprint, c: &Candidate) -> Score {
    let kind = c.kind.unwrap_or(TraceKind::Folder);
    if is_protected(kind, &c.path) {
        return Score {
            confidence: 0,
            reasons: vec!["protected system location".into()],
            location: false,
        };
    }

    let mut acc = Acc {
        keep: 1.0,
        penalty: 1.0,
        reasons: Vec::new(),
    };
    let leaf_name = leaf(&c.path);
    let leaf_sq = squash(leaf_name.trim_end_matches(".lnk").trim_end_matches(".exe"));
    let leaf_tokens = tokens(leaf_name);

    // 0. The app's own uninstall entry: proof.
    let mut location = false;
    if fp.uninstall_key.as_deref() == Some(c.path.to_lowercase().as_str()) {
        acc.signal(0.99, "the app's own uninstall entry");
        location = true;
    }

    // 1. Location: inside the recorded install folder is close to proof.
    if let Some(loc) = &fp.install_location {
        if is_under(&c.path, loc) {
            acc.signal(0.97, "inside the app's install folder");
            location = true;
        } else if c.references.iter().any(|r| is_under(r, loc)) {
            acc.signal(0.93, "points into the app's install folder");
            location = true;
        }
    }

    // 2. Name match on the item itself.
    if !fp.base_squashed.is_empty() && fp.base_squashed.len() >= 3 {
        if leaf_sq == fp.base_squashed || leaf_sq == fp.name_squashed {
            acc.signal(0.82, "name matches the app exactly");
        } else if !fp.name_tokens.is_empty() {
            let overlap = token_overlap(&fp.name_tokens, &leaf_tokens);
            if overlap >= 0.999 {
                acc.signal(0.65, "name contains every word of the app name");
            } else if overlap > 0.0 {
                acc.signal(
                    0.30 * overlap,
                    format!("name shares {:.0}% of the app name", overlap * 100.0),
                );
            } else if leaf_sq.len() >= 4 && fp.base_squashed.contains(&leaf_sq) {
                acc.signal(0.25, "name is an abbreviation of the app name");
            }
        }
    }

    // 3. Display name (services, tasks).
    if let Some(dn) = &c.display_name {
        let overlap = token_overlap(&fp.name_tokens, &tokens(dn));
        if overlap >= 0.999 {
            acc.signal(0.55, "display name mentions the app");
        }
    }

    // 4. Executables the app is known to ship.
    if !fp.executables.is_empty() {
        let hit = c.references.iter().any(|r| {
            let l = r.to_lowercase();
            fp.executables.iter().any(|e| l.contains(e.as_str()))
        });
        if hit {
            acc.signal(0.70, "launches one of the app's executables");
        }
    }

    // 5. Publisher: the parent folder or key is the vendor's.
    if let Some(pub_sq) = &fp.publisher_squashed {
        if parent_leaf(&c.path).map(squash).as_deref() == Some(pub_sq.as_str()) {
            acc.signal(0.20, "lives under the publisher's folder");
        }
        if leaf_sq == *pub_sq {
            if c.claimed_by_others == 0 {
                acc.signal(
                    0.45,
                    "publisher folder with no other app from this publisher installed",
                );
            } else {
                acc.penalise(0.3, "publisher folder shared with other installed apps");
            }
        }
        if let Some(signer) = &c.signer {
            if tokens(signer).concat().contains(pub_sq.as_str()) {
                acc.signal(0.25, "signed by the app's publisher");
            }
        }
    }

    // 6. Created on the install date.
    if let (Some(created), Some(installed)) = (&c.created, &fp.install_date) {
        if created == installed {
            acc.signal(0.15, "created on the day the app was installed");
        }
    }

    // 7. Sibling correlation: other installed apps also claim it.
    if c.claimed_by_others > 0 && leaf_sq != fp.publisher_squashed.clone().unwrap_or_default() {
        let factor = if c.claimed_by_others == 1 { 0.45 } else { 0.25 };
        acc.penalise(
            factor,
            format!(
                "also matches {} other installed app(s)",
                c.claimed_by_others
            ),
        );
    }

    let raw = (1.0 - acc.keep) * acc.penalty;
    Score {
        confidence: (raw * 100.0).round().clamp(0.0, 100.0) as u8,
        reasons: acc.reasons,
        location,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Arch, Hive, Source};

    fn app() -> InstalledApp {
        InstalledApp {
            id: "win32:Acme Widget".into(),
            name: "Acme Widget 3.2 (x64)".into(),
            version: Some("3.2".into()),
            publisher: Some("Acme Software, Inc.".into()),
            install_date: Some("2026-11-02".into()),
            install_location: Some(r"C:\Program Files\Acme\Widget\".into()),
            uninstall_command: Some(
                r#""C:\Program Files\Acme\Widget\widget-uninst.exe" /S"#.into(),
            ),
            quiet_uninstall_command: None,
            size_bytes: None,
            arch: Arch::X64,
            source: Source::Registry {
                hive: Hive::Hklm,
                view: Arch::X64,
                key: "AcmeWidget".into(),
            },
            icon_path: None,
            system_component: false,
            user_scope: None,
            managed_by: None,
        }
    }

    fn cand(kind: TraceKind, path: &str) -> Candidate {
        Candidate {
            kind: Some(kind),
            path: path.into(),
            ..Default::default()
        }
    }

    #[test]
    fn fingerprint_extracts_signals() {
        let fp = Fingerprint::of(&app());
        assert_eq!(fp.base_squashed, "acmewidget");
        assert_eq!(fp.publisher_squashed.as_deref(), Some("acme"));
        assert_eq!(
            fp.install_location.as_deref(),
            Some(r"c:\program files\acme\widget")
        );
        assert_eq!(fp.executables, ["widget-uninst.exe"]);
    }

    #[test]
    fn install_folder_is_near_certain() {
        let fp = Fingerprint::of(&app());
        let s = score(
            &fp,
            &cand(TraceKind::Folder, r"C:\Program Files\Acme\Widget\plugins"),
        );
        assert!(s.confidence >= 97, "{s:?}");
    }

    #[test]
    fn exact_name_under_publisher_is_high() {
        let fp = Fingerprint::of(&app());
        let s = score(
            &fp,
            &cand(
                TraceKind::Folder,
                r"C:\Users\u\AppData\Roaming\Acme\AcmeWidget",
            ),
        );
        assert!(s.confidence >= 85, "{s:?}");
    }

    #[test]
    fn shared_publisher_folder_is_low() {
        let fp = Fingerprint::of(&app());
        let mut c = cand(TraceKind::Folder, r"C:\Users\u\AppData\Roaming\Acme");
        c.claimed_by_others = 2;
        let s = score(&fp, &c);
        assert!(s.confidence < 30, "{s:?}");
        c.claimed_by_others = 0;
        let s = score(&fp, &c);
        assert!(s.confidence >= 40, "{s:?}");
    }

    #[test]
    fn unrelated_item_scores_zero() {
        let fp = Fingerprint::of(&app());
        let s = score(
            &fp,
            &cand(TraceKind::Folder, r"C:\Users\u\AppData\Local\Spotify"),
        );
        assert_eq!(s.confidence, 0);
    }

    #[test]
    fn protected_paths_always_zero() {
        let fp = Fingerprint::of(&app());
        let s = score(&fp, &cand(TraceKind::Folder, r"C:\Program Files"));
        assert_eq!(s.confidence, 0);
    }

    #[test]
    fn service_pointing_into_install_folder() {
        let fp = Fingerprint::of(&app());
        let mut c = cand(TraceKind::Service, "AcmeUpd");
        c.references = vec![r#""C:\Program Files\Acme\Widget\updater.exe" --service"#.into()];
        c.display_name = Some("Acme Widget Updater".into());
        let s = score(&fp, &c);
        assert!(s.confidence >= 95, "{s:?}");
    }
}
