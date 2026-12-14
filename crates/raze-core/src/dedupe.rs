//! Duplicate leftover finder: group files by size, then by SHA-256, keep one per group.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DuplicateGroup {
    pub sha256: String,
    pub size: u64,
    /// The copy to keep: the oldest path (shortest, then alphabetical) for determinism.
    pub keep: PathBuf,
    pub duplicates: Vec<PathBuf>,
}

impl DuplicateGroup {
    pub fn reclaimable(&self) -> u64 {
        self.size * self.duplicates.len() as u64
    }
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path).map_err(|e| Error::io(path, e))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::io(path, e))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Find duplicate files under the given roots. Files smaller than `min_size` are ignored
/// (empty files are all "duplicates" and deleting them reclaims nothing).
pub fn find_duplicates(roots: &[PathBuf], min_size: u64) -> Result<Vec<DuplicateGroup>> {
    let mut by_size: BTreeMap<u64, Vec<PathBuf>> = BTreeMap::new();
    for root in roots {
        for entry in walkdir::WalkDir::new(root)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.len() >= min_size.max(1) {
                by_size
                    .entry(meta.len())
                    .or_default()
                    .push(entry.into_path());
            }
        }
    }

    let mut groups = Vec::new();
    for (size, paths) in by_size {
        if paths.len() < 2 {
            continue;
        }
        let mut by_hash: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for p in paths {
            if let Ok(h) = sha256_file(&p) {
                by_hash.entry(h).or_default().push(p);
            }
        }
        for (sha256, mut paths) in by_hash {
            if paths.len() < 2 {
                continue;
            }
            paths.sort_by(|a, b| {
                a.as_os_str()
                    .len()
                    .cmp(&b.as_os_str().len())
                    .then_with(|| a.cmp(b))
            });
            let keep = paths.remove(0);
            groups.push(DuplicateGroup {
                sha256,
                size,
                keep,
                duplicates: paths,
            });
        }
    }
    groups.sort_by(|a, b| {
        b.reclaimable()
            .cmp(&a.reclaimable())
            .then_with(|| a.keep.cmp(&b.keep))
    });
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn groups_identical_files_only() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        fs::create_dir_all(r.join("deep/er")).unwrap();
        fs::write(r.join("a.bin"), vec![1u8; 100]).unwrap();
        fs::write(r.join("deep/a-copy.bin"), vec![1u8; 100]).unwrap();
        fs::write(r.join("deep/er/a-copy2.bin"), vec![1u8; 100]).unwrap();
        fs::write(r.join("same-size-different.bin"), vec![2u8; 100]).unwrap();
        fs::write(r.join("empty1"), b"").unwrap();
        fs::write(r.join("empty2"), b"").unwrap();

        let g = find_duplicates(&[r.to_path_buf()], 1).unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].keep, r.join("a.bin"));
        assert_eq!(g[0].duplicates.len(), 2);
        assert_eq!(g[0].reclaimable(), 200);
    }
}
