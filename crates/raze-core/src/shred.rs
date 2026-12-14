//! Shred: overwrite a file's contents before deleting it.
//!
//! Honest caveat, also shown in the UI: on SSDs, wear levelling and over-provisioning mean an
//! in-place overwrite does not guarantee the old cells are gone. Shredding is still useful on HDDs
//! and against casual undelete tools; for SSDs, full-disk encryption is the real answer.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// One pass of zeros.
    Zero,
    /// One pass of random data.
    Random,
    /// DoD 5220.22-M (3 passes): zeros, ones, random, verify last pass.
    Dod3,
    /// DoD 5220.22-M ECE (7 passes).
    Dod7,
    /// Peter Gutmann's 35-pass sequence.
    Gutmann,
}

impl std::str::FromStr for Method {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "zero" => Method::Zero,
            "random" => Method::Random,
            "dod" | "dod3" => Method::Dod3,
            "dod7" => Method::Dod7,
            "gutmann" => Method::Gutmann,
            other => return Err(format!("unknown shred method `{other}`")),
        })
    }
}

/// What a single pass writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Random,
    /// Repeating byte pattern (1–3 bytes).
    Pattern([u8; 3], usize),
}

const fn b1(x: u8) -> Pass {
    Pass::Pattern([x, 0, 0], 1)
}
const fn b3(a: u8, b: u8, c: u8) -> Pass {
    Pass::Pattern([a, b, c], 3)
}

/// Gutmann's table: 4 random, 27 fixed patterns, 4 random.
const GUTMANN: [Pass; 35] = [
    Pass::Random,
    Pass::Random,
    Pass::Random,
    Pass::Random,
    b1(0x55),
    b1(0xAA),
    b3(0x92, 0x49, 0x24),
    b3(0x49, 0x24, 0x92),
    b3(0x24, 0x92, 0x49),
    b1(0x00),
    b1(0x11),
    b1(0x22),
    b1(0x33),
    b1(0x44),
    b1(0x55),
    b1(0x66),
    b1(0x77),
    b1(0x88),
    b1(0x99),
    b1(0xAA),
    b1(0xBB),
    b1(0xCC),
    b1(0xDD),
    b1(0xEE),
    b1(0xFF),
    b3(0x92, 0x49, 0x24),
    b3(0x49, 0x24, 0x92),
    b3(0x24, 0x92, 0x49),
    b3(0x6D, 0xB6, 0xDB),
    b3(0xB6, 0xDB, 0x6D),
    b3(0xDB, 0x6D, 0xB6),
    Pass::Random,
    Pass::Random,
    Pass::Random,
    Pass::Random,
];

impl Method {
    pub fn passes(self) -> Vec<Pass> {
        match self {
            Method::Zero => vec![b1(0x00)],
            Method::Random => vec![Pass::Random],
            Method::Dod3 => vec![b1(0x00), b1(0xFF), Pass::Random],
            Method::Dod7 => vec![
                b1(0x00),
                b1(0xFF),
                Pass::Random,
                b1(0x96),
                b1(0x00),
                b1(0xFF),
                Pass::Random,
            ],
            Method::Gutmann => GUTMANN.to_vec(),
        }
    }
}

const BUF: usize = 1 << 20;

fn fill(buf: &mut [u8], pass: Pass, offset: u64) {
    match pass {
        Pass::Random => rand::thread_rng().fill_bytes(buf),
        Pass::Pattern(p, len) => {
            for (i, b) in buf.iter_mut().enumerate() {
                *b = p[((offset as usize) + i) % len];
            }
        }
    }
}

fn overwrite(f: &mut File, len: u64, pass: Pass, path: &Path) -> Result<()> {
    let mut buf = vec![0u8; BUF];
    f.seek(SeekFrom::Start(0)).map_err(|e| Error::io(path, e))?;
    let mut written = 0u64;
    while written < len {
        let n = ((len - written) as usize).min(BUF);
        fill(&mut buf[..n], pass, written);
        f.write_all(&buf[..n]).map_err(|e| Error::io(path, e))?;
        written += n as u64;
    }
    f.sync_all().map_err(|e| Error::io(path, e))
}

fn verify_pattern(f: &mut File, len: u64, pass: Pass, path: &Path) -> Result<()> {
    let Pass::Pattern(..) = pass else {
        return Ok(());
    };
    let mut buf = vec![0u8; BUF];
    let mut expect = vec![0u8; BUF];
    f.seek(SeekFrom::Start(0)).map_err(|e| Error::io(path, e))?;
    let mut read = 0u64;
    while read < len {
        let n = ((len - read) as usize).min(BUF);
        f.read_exact(&mut buf[..n])
            .map_err(|e| Error::io(path, e))?;
        fill(&mut expect[..n], pass, read);
        if buf[..n] != expect[..n] {
            return Err(Error::Verify {
                path: path.into(),
                reason: format!("pattern mismatch near byte {read}"),
            });
        }
        read += n as u64;
    }
    Ok(())
}

/// Overwrite every pass, verify the final fixed-pattern pass, rename to a random name, truncate,
/// then delete. Returns the number of bytes that were overwritten (file length × passes).
pub fn shred_file(path: &Path, method: Method) -> Result<u64> {
    let meta = fs::symlink_metadata(path).map_err(|e| Error::io(path, e))?;
    if !meta.is_file() {
        return Err(Error::Other(format!(
            "not a regular file: {}",
            path.display()
        )));
    }
    let len = meta.len();
    // Clear read-only so we can write.
    let mut perms = meta.permissions();
    if perms.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(path, perms).map_err(|e| Error::io(path, e))?;
    }
    let passes = method.passes();
    {
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| Error::io(path, e))?;
        for pass in &passes {
            overwrite(&mut f, len, *pass, path)?;
        }
        // Verify the last pattern pass we wrote, if the final pass is a fixed pattern;
        // otherwise rewrite a zero pass and verify that, so every shred ends with a check.
        let last = *passes.last().expect("every method has passes");
        if matches!(last, Pass::Pattern(..)) {
            verify_pattern(&mut f, len, last, path)?;
        } else {
            overwrite(&mut f, len, b1(0x00), path)?;
            verify_pattern(&mut f, len, b1(0x00), path)?;
        }
        f.set_len(0).map_err(|e| Error::io(path, e))?;
        f.sync_all().map_err(|e| Error::io(path, e))?;
    }
    // Scrub the name from the directory entry before unlinking.
    let scrubbed = random_sibling(path);
    let final_path = match fs::rename(path, &scrubbed) {
        Ok(()) => scrubbed,
        Err(_) => path.to_path_buf(),
    };
    fs::remove_file(&final_path).map_err(|e| Error::io(&final_path, e))?;
    Ok(len * passes.len() as u64)
}

fn random_sibling(path: &Path) -> PathBuf {
    let mut bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut bytes);
    let name: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    path.with_file_name(name)
}

/// Shred every file in a directory tree, then remove the (now empty) directories.
pub fn shred_tree(root: &Path, method: Method) -> Result<(u64, u64)> {
    let mut files = 0u64;
    let mut bytes = 0u64;
    for entry in walkdir::WalkDir::new(root).contents_first(true) {
        let entry = entry.map_err(|e| Error::Other(e.to_string()))?;
        let p = entry.path();
        if entry.file_type().is_file() {
            bytes += fs::metadata(p).map(|m| m.len()).unwrap_or(0);
            shred_file(p, method)?;
            files += 1;
        } else if entry.file_type().is_dir() {
            fs::remove_dir(p).map_err(|e| Error::io(p, e))?;
        } else {
            fs::remove_file(p).map_err(|e| Error::io(p, e))?;
        }
    }
    Ok((files, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pass_counts() {
        assert_eq!(Method::Zero.passes().len(), 1);
        assert_eq!(Method::Dod3.passes().len(), 3);
        assert_eq!(Method::Dod7.passes().len(), 7);
        assert_eq!(Method::Gutmann.passes().len(), 35);
    }

    #[test]
    fn three_byte_patterns_continue_across_buffers() {
        let mut a = vec![0u8; 5];
        fill(&mut a, b3(1, 2, 3), 0);
        assert_eq!(a, [1, 2, 3, 1, 2]);
        let mut b = vec![0u8; 2];
        fill(&mut b, b3(1, 2, 3), 5);
        assert_eq!(b, [3, 1]);
    }

    #[test]
    fn shreds_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("secret.txt");
        fs::write(&p, b"top secret contents").unwrap();
        let written = shred_file(&p, Method::Dod3).unwrap();
        assert_eq!(written, 19 * 3);
        assert!(!p.exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn shreds_read_only_files_and_trees() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("a/b");
        fs::create_dir_all(&sub).unwrap();
        let ro = sub.join("ro.bin");
        fs::write(&ro, vec![7u8; 3000]).unwrap();
        let mut perms = fs::metadata(&ro).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&ro, perms).unwrap();
        fs::write(dir.path().join("a/x.txt"), b"x").unwrap();

        let (files, bytes) = shred_tree(&dir.path().join("a"), Method::Zero).unwrap();
        assert_eq!((files, bytes), (2, 3001));
        assert!(!dir.path().join("a").exists());
    }
}
