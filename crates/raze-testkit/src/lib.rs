//! Test helpers: build a throwaway directory tree that looks like a Windows machine after an
//! uninstall left traces behind, so scanners can run against real files without touching the host.

use std::fs;
use std::path::{Path, PathBuf};

/// A fake machine rooted in a temp directory. Paths mirror Windows layout under `root`.
pub struct FakeMachine {
    dir: tempfile::TempDir,
}

impl Default for FakeMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeMachine {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("create temp dir");
        for p in [
            "Program Files",
            "Program Files (x86)",
            "ProgramData",
            "Users/tester/AppData/Roaming",
            "Users/tester/AppData/Local/Temp",
            "Users/tester/AppData/LocalLow",
            "Users/tester/AppData/Roaming/Microsoft/Windows/Start Menu/Programs",
        ] {
            fs::create_dir_all(dir.path().join(p)).expect("create layout");
        }
        FakeMachine { dir }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    /// Create a file with `size` bytes (parents included) and return its absolute path.
    pub fn file(&self, rel: &str, size: usize) -> PathBuf {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().expect("file has a parent")).expect("mkdir");
        fs::write(&p, vec![b'r'; size]).expect("write");
        p
    }

    pub fn dir(&self, rel: &str) -> PathBuf {
        let p = self.path(rel);
        fs::create_dir_all(&p).expect("mkdir");
        p
    }

    pub fn appdata_roaming(&self) -> PathBuf {
        self.path("Users/tester/AppData/Roaming")
    }

    pub fn appdata_local(&self) -> PathBuf {
        self.path("Users/tester/AppData/Local")
    }
}
