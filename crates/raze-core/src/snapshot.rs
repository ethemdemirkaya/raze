//! Snapshot diff engine: capture state before and after an install, compare, get an exact delta.
//!
//! Snapshots are plain data. `raze-win` fills them from the real filesystem, registry and service
//! control manager; tests fill them by hand. The diff itself is pure and deterministic.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileMeta {
    pub size: u64,
    /// Seconds since the Unix epoch.
    pub modified: i64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Key: lowercase absolute path.
    pub files: BTreeMap<String, FileMeta>,
    /// Key: lowercase registry key path. Value: value name -> rendered data.
    pub registry: BTreeMap<String, BTreeMap<String, String>>,
    /// Service name (lowercase) -> image path.
    pub services: BTreeMap<String, String>,
    /// Task path (lowercase) -> action command line.
    pub tasks: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    File,
    Folder,
    RegistryKey,
    RegistryValue,
    Service,
    Task,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Change {
    pub domain: Domain,
    pub kind: ChangeKind,
    pub path: String,
    /// Value name for [`Domain::RegistryValue`].
    pub value: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delta {
    pub changes: Vec<Change>,
}

impl Delta {
    pub fn count(&self, kind: ChangeKind) -> usize {
        self.changes.iter().filter(|c| c.kind == kind).count()
    }

    /// Only the items an install *created*: what an uninstall has to take away.
    pub fn added(&self) -> impl Iterator<Item = &Change> {
        self.changes.iter().filter(|c| c.kind == ChangeKind::Added)
    }

    /// Collapse added children under an added parent, so `C:\Foo` stands for `C:\Foo\a\b.txt`.
    pub fn roots(&self) -> Vec<&Change> {
        // Parents first: shorter paths, and keys before their own values.
        let mut added: Vec<&Change> = self.added().collect();
        added.sort_by_key(|c| (c.path.len(), c.domain == Domain::RegistryValue));
        let mut roots: Vec<&Change> = Vec::new();
        for c in added {
            let covered = roots.iter().any(|r| {
                let same_domain_family = matches!(
                    (r.domain, c.domain),
                    (Domain::Folder, Domain::File | Domain::Folder)
                        | (
                            Domain::RegistryKey,
                            Domain::RegistryKey | Domain::RegistryValue
                        )
                );
                same_domain_family
                    && (c.path.starts_with(&format!("{}\\", r.path))
                        || (c.domain == Domain::RegistryValue && c.path == r.path))
            });
            if !covered {
                roots.push(c);
            }
        }
        roots.sort();
        roots
    }
}

/// Ignore churn Windows produces on its own while any installer runs.
pub fn is_noise(path: &str) -> bool {
    const NOISE: &[&str] = &[
        r"\windows\prefetch\",
        r"\windows\temp\",
        r"\windows\logs\",
        r"\windows\softwaredistribution\",
        r"\windows\system32\config\",
        r"\windows\system32\winevt\",
        r"\windows\servicing\",
        r"\appdata\local\temp\",
        r"\appdata\local\microsoft\windows\inetcache\",
        r"\appdata\local\microsoft\windows\explorer\",
        r"\appdata\local\packages\microsoft.windows",
        r"\$recycle.bin\",
        r"\system volume information\",
        r"\programdata\microsoft\windows defender\",
        r"\software\microsoft\windows\currentversion\explorer\",
        r"\software\classes\local settings\",
        r"\software\microsoft\windows\shell\bags",
        r"\system\currentcontrolset\services\bam\",
    ];
    let p = path.to_lowercase();
    NOISE.iter().any(|n| p.contains(n))
}

/// Compare two snapshots. Output is sorted and free of noise.
pub fn diff(before: &Snapshot, after: &Snapshot) -> Delta {
    let mut changes = Vec::new();

    diff_map(&before.files, &after.files, |path, kind, meta| {
        let domain = if meta.is_dir {
            Domain::Folder
        } else {
            Domain::File
        };
        // A folder whose mtime moved because a child changed is not itself a change.
        if kind == ChangeKind::Modified && meta.is_dir {
            return;
        }
        changes.push(Change {
            domain,
            kind,
            path: path.to_string(),
            value: None,
        });
    });

    for (key, after_vals) in &after.registry {
        match before.registry.get(key) {
            None => {
                changes.push(Change {
                    domain: Domain::RegistryKey,
                    kind: ChangeKind::Added,
                    path: key.clone(),
                    value: None,
                });
                for name in after_vals.keys() {
                    changes.push(Change {
                        domain: Domain::RegistryValue,
                        kind: ChangeKind::Added,
                        path: key.clone(),
                        value: Some(name.clone()),
                    });
                }
            }
            Some(before_vals) => {
                diff_map(before_vals, after_vals, |name, kind, _| {
                    changes.push(Change {
                        domain: Domain::RegistryValue,
                        kind,
                        path: key.clone(),
                        value: Some(name.to_string()),
                    })
                });
            }
        }
    }
    for key in before.registry.keys() {
        if !after.registry.contains_key(key) {
            changes.push(Change {
                domain: Domain::RegistryKey,
                kind: ChangeKind::Removed,
                path: key.clone(),
                value: None,
            });
        }
    }

    diff_map(&before.services, &after.services, |name, kind, _| {
        changes.push(Change {
            domain: Domain::Service,
            kind,
            path: name.to_string(),
            value: None,
        })
    });
    diff_map(&before.tasks, &after.tasks, |name, kind, _| {
        changes.push(Change {
            domain: Domain::Task,
            kind,
            path: name.to_string(),
            value: None,
        })
    });

    changes.retain(|c| !is_noise(&c.path));
    changes.sort();
    Delta { changes }
}

fn diff_map<V: PartialEq>(
    before: &BTreeMap<String, V>,
    after: &BTreeMap<String, V>,
    mut emit: impl FnMut(&str, ChangeKind, &V),
) {
    for (k, v) in after {
        match before.get(k) {
            None => emit(k, ChangeKind::Added, v),
            Some(old) if old != v => emit(k, ChangeKind::Modified, v),
            _ => {}
        }
    }
    for (k, v) in before {
        if !after.contains_key(k) {
            emit(k, ChangeKind::Removed, v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(size: u64) -> FileMeta {
        FileMeta {
            size,
            modified: 1,
            is_dir: false,
        }
    }
    fn dir() -> FileMeta {
        FileMeta {
            size: 0,
            modified: 1,
            is_dir: true,
        }
    }

    #[test]
    fn detects_install_delta() {
        let mut before = Snapshot::default();
        before.files.insert(r"c:\program files".into(), dir());
        before.files.insert(r"c:\keep.txt".into(), file(1));
        before.files.insert(r"c:\gone.txt".into(), file(1));
        before.registry.insert(
            r"hklm\software\old".into(),
            BTreeMap::from([("a".into(), "1".into())]),
        );

        let mut after = before.clone();
        after.files.remove(r"c:\gone.txt");
        after.files.insert(r"c:\keep.txt".into(), file(2));
        after.files.insert(r"c:\program files\foo".into(), dir());
        after
            .files
            .insert(r"c:\program files\foo\foo.exe".into(), file(10));
        after
            .files
            .insert(r"c:\users\u\appdata\local\temp\x.tmp".into(), file(1));
        after.registry.insert(
            r"hklm\software\foo".into(),
            BTreeMap::from([("path".into(), "c:\\foo".into())]),
        );
        after
            .registry
            .get_mut(r"hklm\software\old")
            .unwrap()
            .insert("b".into(), "2".into());
        after
            .services
            .insert("foosvc".into(), r"c:\program files\foo\svc.exe".into());

        let d = diff(&before, &after);
        assert_eq!(d.count(ChangeKind::Removed), 1);
        assert_eq!(d.count(ChangeKind::Modified), 1);
        // folder, exe, key, key value, new value on old key, service. Temp file is noise.
        assert_eq!(d.count(ChangeKind::Added), 6);

        let roots: Vec<String> = d.roots().iter().map(|c| c.path.clone()).collect();
        assert!(roots.contains(&r"c:\program files\foo".to_string()));
        assert!(!roots.contains(&r"c:\program files\foo\foo.exe".to_string()));
        assert!(roots.contains(&r"hklm\software\foo".to_string()));
        assert!(roots.contains(&"foosvc".to_string()));
    }

    #[test]
    fn identical_snapshots_produce_empty_delta() {
        let mut s = Snapshot::default();
        s.files.insert(r"c:\a".into(), file(1));
        assert!(diff(&s, &s.clone()).changes.is_empty());
    }
}
