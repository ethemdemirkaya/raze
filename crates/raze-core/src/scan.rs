//! Leftover scan engine: gather candidates, score them against the target app and every other
//! installed app, and turn the result into an ordered, preselected list of leftovers.
//!
//! Filesystem candidate generation lives here (pure std + walkdir, testable on any OS).
//! `raze-win` contributes registry, service, task and startup candidates and calls [`rank`].

use std::path::{Path, PathBuf};

use crate::leftover::{is_protected, Leftover, TraceKind};
use crate::model::Depth;
use crate::scoring::{score, Candidate, Fingerprint};
use crate::text::{squash, token_overlap, tokens};

/// A folder whose children are checked for traces, e.g. `%APPDATA%`.
#[derive(Debug, Clone)]
pub struct ScanRoot {
    pub path: PathBuf,
    /// How many levels below `path` to look at names. 1 = direct children only.
    pub depth: usize,
}

impl ScanRoot {
    pub fn new(path: impl Into<PathBuf>, depth: usize) -> Self {
        ScanRoot {
            path: path.into(),
            depth,
        }
    }
}

/// A candidate plus facts needed to present it.
#[derive(Debug, Clone)]
pub struct Found {
    pub candidate: Candidate,
    pub size_bytes: u64,
    pub value: Option<String>,
}

impl Found {
    pub fn new(kind: TraceKind, path: impl Into<String>) -> Self {
        Found {
            candidate: Candidate {
                kind: Some(kind),
                path: path.into(),
                ..Default::default()
            },
            size_bytes: 0,
            value: None,
        }
    }
}

/// Is this name worth scoring at all? Cheap prefilter so we never score all of `%APPDATA%`.
pub fn name_related(fp: &Fingerprint, name: &str) -> bool {
    let sq = squash(name.trim_end_matches(".lnk"));
    if sq.len() < 2 {
        return false;
    }
    if sq == fp.base_squashed || sq == fp.name_squashed {
        return true;
    }
    if fp.publisher_squashed.as_deref() == Some(sq.as_str()) {
        return true;
    }
    if fp.base_squashed.len() >= 4
        && (sq.contains(&fp.base_squashed) || (sq.len() >= 4 && fp.base_squashed.contains(&sq)))
    {
        return true;
    }
    token_overlap(&fp.name_tokens, &tokens(name)) > 0.0
}

/// Total size of a file or folder tree. Unreadable entries count as zero. Symlinks and
/// junctions are not followed. Subfolders are measured in parallel, so a deep tree with
/// hundreds of thousands of files (a busy `%TEMP%`) uses every core.
pub fn size_of(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() => dir_size(path),
        _ => 0,
    }
}

fn dir_size(dir: &Path) -> u64 {
    use rayon::prelude::*;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut files = 0u64;
    let mut subdirs = Vec::new();
    for e in rd.flatten() {
        // On Windows DirEntry::file_type and metadata come from the directory listing itself.
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            subdirs.push(e.path());
        } else if let Ok(m) = e.metadata() {
            files += m.len();
        }
    }
    files + subdirs.par_iter().map(|d| dir_size(d)).sum::<u64>()
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn sums_nested_trees() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("a/b/c")).unwrap();
        std::fs::write(d.path().join("x"), vec![0u8; 10]).unwrap();
        std::fs::write(d.path().join("a/y"), vec![0u8; 20]).unwrap();
        std::fs::write(d.path().join("a/b/c/z"), vec![0u8; 30]).unwrap();
        assert_eq!(size_of(d.path()), 60);
        assert_eq!(size_of(&d.path().join("x")), 10);
        assert_eq!(size_of(&d.path().join("missing")), 0);
    }
}

fn created_day(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let t = meta.created().or_else(|_| meta.modified()).ok()?;
    let dt: chrono::DateTime<chrono::Utc> = t.into();
    Some(dt.format("%Y-%m-%d").to_string())
}

/// Filesystem candidates under the given roots, plus the install folder itself if it survived.
pub fn fs_candidates(fp: &Fingerprint, roots: &[ScanRoot], depth: Depth) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |p: &Path, out: &mut Vec<Found>| {
        let display = p.to_string_lossy().replace('/', "\\");
        if !seen.insert(display.to_lowercase()) {
            return;
        }
        let is_dir = p.is_dir();
        let kind = if is_dir {
            TraceKind::Folder
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            TraceKind::Shortcut
        } else {
            TraceKind::File
        };
        let mut f = Found::new(kind, display);
        f.candidate.created = created_day(p);
        out.push(f);
    };

    if let Some(loc) = &fp.install_location_display {
        let p = Path::new(loc);
        if p.exists() && !is_protected(TraceKind::Folder, loc) {
            push(p, &mut out);
        }
    }

    let extra = match depth {
        Depth::Safe => 0,
        Depth::Moderate => 0,
        Depth::Advanced => 1,
    };
    for root in roots {
        // Temp folders hold tens of thousands of entries; one level is enough there.
        let is_temp = root
            .path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("temp"));
        let max_depth = root.depth + if is_temp { 0 } else { extra };
        let mut walker = walkdir::WalkDir::new(&root.path)
            .min_depth(1)
            .max_depth(max_depth)
            .into_iter();
        while let Some(entry) = walker.next() {
            let Ok(entry) = entry else { continue };
            let name = entry.file_name().to_string_lossy();
            if name_related(fp, &name) {
                push(entry.path(), &mut out);
                if entry.file_type().is_dir() {
                    // A publisher folder: the product folder usually sits one level inside.
                    let is_publisher =
                        fp.publisher_squashed.as_deref() == Some(squash(&name).as_str());
                    if is_publisher {
                        if let Ok(children) = std::fs::read_dir(entry.path()) {
                            for child in children.flatten() {
                                if name_related(fp, &child.file_name().to_string_lossy()) {
                                    push(&child.path(), &mut out);
                                }
                            }
                        }
                    }
                    walker.skip_current_dir();
                }
            }
        }
    }
    out
}

/// Score candidates, apply sibling correlation, thresholds and nesting, and return leftovers
/// sorted by kind then path.
pub fn rank(
    found: Vec<Found>,
    target: &Fingerprint,
    others: &[Fingerprint],
    depth: Depth,
) -> Vec<Leftover> {
    let mut scored: Vec<Leftover> = Vec::new();
    for mut f in found {
        let leaf_sq = squash(
            f.candidate
                .path
                .trim_end_matches(['\\', '/'])
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or(""),
        );
        let path_lower = f.candidate.path.to_lowercase();
        // Another installed app's own folder or uninstall entry is never ours.
        let owned_elsewhere = others.iter().any(|o| {
            o.uninstall_key.as_deref() == Some(path_lower.as_str())
                || o.install_location.as_deref().is_some_and(|l| {
                    (path_lower == l || path_lower.starts_with(&format!("{l}\\")))
                        && !target.install_location.as_deref().is_some_and(|t| {
                            path_lower == t || path_lower.starts_with(&format!("{t}\\"))
                        })
                })
        });
        if owned_elsewhere {
            continue;
        }
        let own = score(target, &f.candidate);
        // If some other app is clearly the better owner, the item is theirs: drop it.
        let best_other = others
            .iter()
            .map(|o| score(o, &f.candidate))
            .max_by_key(|s| s.confidence);
        if let Some(b) = &best_other {
            let stronger_kind = b.location && !own.location;
            if (b.confidence > own.confidence.saturating_add(5) && !own.location) || stronger_kind {
                continue;
            }
        }
        // Sibling correlation: how many other installed apps would also claim this item?
        // A claim only counts if it is at least as strong in kind as ours: another app merely
        // sharing the name does not outweigh the item sitting in *our* install folder.
        let own_location = own.location;
        f.candidate.claimed_by_others = others
            .iter()
            .filter(|o| {
                if o.publisher_squashed.is_some()
                    && o.publisher_squashed.as_deref() == Some(leaf_sq.as_str())
                {
                    return true;
                }
                let theirs = score(o, &f.candidate);
                theirs.confidence >= 50 && (theirs.location || !own_location)
            })
            .count();
        let s = score(target, &f.candidate);
        if s.confidence < depth.show_threshold() {
            continue;
        }
        scored.push(Leftover {
            kind: f.candidate.kind.unwrap_or(TraceKind::Folder),
            path: f.candidate.path,
            value: f.value,
            size_bytes: f.size_bytes,
            confidence: s.confidence,
            reasons: s.reasons,
            selected: s.confidence >= depth.preselect_threshold(),
        });
    }

    // Drop items nested inside a folder or key that is itself selected: removing the parent
    // removes them. Keep nested items whose parent is *not* selected, so users can pick them.
    let parents: Vec<(TraceKind, String)> = scored
        .iter()
        .filter(|l| l.selected && matches!(l.kind, TraceKind::Folder | TraceKind::RegistryKey))
        .map(|l| (l.kind, l.path.to_lowercase()))
        .collect();
    scored.retain(|l| {
        let p = l.path.to_lowercase();
        !parents.iter().any(|(pk, pp)| {
            let family = match pk {
                TraceKind::Folder => matches!(
                    l.kind,
                    TraceKind::Folder | TraceKind::File | TraceKind::Shortcut
                ),
                _ => l.kind.is_registry(),
            };
            family
                && (p.starts_with(&format!("{pp}\\"))
                    || (l.kind == TraceKind::RegistryValue && p == *pp))
        })
    });

    // Measure only what survived ranking, in parallel: sizing every candidate up front was the
    // slowest part of a scan.
    {
        use rayon::prelude::*;
        scored.par_iter_mut().for_each(|l| {
            if l.size_bytes == 0
                && matches!(
                    l.kind,
                    TraceKind::Folder | TraceKind::File | TraceKind::Shortcut
                )
            {
                l.size_bytes = size_of(Path::new(&l.path));
            }
        });
    }
    scored.sort_by_key(|l| l.sort_key());
    scored
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Arch, Hive, InstalledApp, Source};
    use raze_testkit::FakeMachine;

    fn app(name: &str, publisher: &str, loc: Option<String>) -> InstalledApp {
        InstalledApp {
            id: format!("win32:{name}"),
            name: name.into(),
            version: None,
            publisher: Some(publisher.into()),
            install_date: None,
            install_location: loc,
            uninstall_command: None,
            quiet_uninstall_command: None,
            size_bytes: None,
            arch: Arch::X64,
            source: Source::Registry {
                hive: Hive::Hklm,
                view: Arch::X64,
                key: name.into(),
            },
            icon_path: None,
            system_component: false,
            user_scope: None,
            managed_by: None,
        }
    }

    fn roots(m: &FakeMachine) -> Vec<ScanRoot> {
        vec![
            ScanRoot::new(m.path("Program Files"), 1),
            ScanRoot::new(m.path("ProgramData"), 1),
            ScanRoot::new(m.appdata_roaming(), 1),
            ScanRoot::new(m.appdata_local(), 1),
        ]
    }

    #[test]
    fn finds_and_ranks_leftovers_on_a_fake_machine() {
        let m = FakeMachine::new();
        // Leftovers of the removed app.
        let install = m.dir("Program Files/Frobnicator");
        m.file("Program Files/Frobnicator/cache.bin", 1000);
        m.file(
            "Users/tester/AppData/Roaming/Quux Labs/Frobnicator/settings.json",
            200,
        );
        m.file("ProgramData/Frobnicator/log.txt", 50);
        // Shared publisher folder: another Quux Labs app is still installed.
        m.file("Users/tester/AppData/Roaming/Quux Labs/Zapper/z.json", 10);
        // Unrelated.
        m.file("Users/tester/AppData/Local/Spotify/x", 10);

        let target = app(
            "Frobnicator 2.1",
            "Quux Labs",
            Some(install.to_string_lossy().into()),
        );
        let other = app("Zapper", "Quux Labs", None);
        let fp = Fingerprint::of(&target);
        let others = vec![Fingerprint::of(&other)];

        let found = fs_candidates(&fp, &roots(&m), Depth::Moderate);
        let leftovers = rank(found, &fp, &others, Depth::Moderate);
        let paths: Vec<String> = leftovers
            .iter()
            .map(|l| {
                l.path
                    .replace('\\', "/")
                    .rsplit_once(m.root().to_str().unwrap().replace('\\', "/").as_str())
                    .map(|(_, r)| r.to_string())
                    .unwrap_or_else(|| l.path.clone())
            })
            .collect();

        assert!(
            paths
                .iter()
                .any(|p| p.ends_with("Program Files/Frobnicator")),
            "{paths:?}"
        );
        assert!(
            paths.iter().any(|p| p.ends_with("Quux Labs/Frobnicator")),
            "{paths:?}"
        );
        assert!(
            paths.iter().any(|p| p.ends_with("ProgramData/Frobnicator")),
            "{paths:?}"
        );
        assert!(!paths.iter().any(|p| p.contains("Zapper")), "{paths:?}");
        assert!(!paths.iter().any(|p| p.contains("Spotify")), "{paths:?}");
        // The shared publisher folder may be shown, but never preselected.
        for l in &leftovers {
            if l.path.ends_with("Quux Labs") {
                assert!(!l.selected, "{l:?}");
            }
        }
        // Nested cache.bin is folded into its selected parent.
        assert!(!paths.iter().any(|p| p.ends_with("cache.bin")), "{paths:?}");
        let install_item = leftovers
            .iter()
            .find(|l| l.path.ends_with("Frobnicator") && l.confidence >= 97)
            .unwrap();
        assert_eq!(install_item.size_bytes, 1000);
        assert!(install_item.selected);
    }

    #[test]
    fn own_install_folder_beats_a_same_named_sibling() {
        let m = FakeMachine::new();
        let old = m.dir("Program Files (x86)/7-Zip");
        let new = m.dir("Program Files/7-Zip");
        let target = app(
            "7-Zip 22.01",
            "Igor Pavlov",
            Some(old.to_string_lossy().into()),
        );
        let sibling = app(
            "7-Zip 25.00 (x64)",
            "Igor Pavlov",
            Some(new.to_string_lossy().into()),
        );
        let fp = Fingerprint::of(&target);
        let found = fs_candidates(&fp, &roots(&m), Depth::Moderate);
        let ranked = rank(found, &fp, &[Fingerprint::of(&sibling)], Depth::Moderate);
        let mine = ranked
            .iter()
            .find(|l| l.path.contains("(x86)"))
            .expect("own folder listed");
        assert!(mine.selected && mine.confidence >= 90, "{mine:?}");
        // The sibling's folder must never be preselected.
        assert!(
            ranked
                .iter()
                .filter(|l| !l.path.contains("(x86)"))
                .all(|l| !l.selected),
            "{ranked:?}"
        );
    }

    #[test]
    fn safe_depth_hides_weak_matches() {
        let m = FakeMachine::new();
        m.dir("Users/tester/AppData/Roaming/Frobnicator Helper Tools");
        let target = app("Frobnicator", "Quux Labs", None);
        let fp = Fingerprint::of(&target);
        let found = fs_candidates(&fp, &roots(&m), Depth::Safe);
        let safe = rank(found.clone(), &fp, &[], Depth::Safe);
        let adv = rank(found, &fp, &[], Depth::Advanced);
        assert!(safe.is_empty(), "{safe:?}");
        assert_eq!(adv.len(), 1);
    }
}
