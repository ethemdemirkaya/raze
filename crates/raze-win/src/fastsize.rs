//! Folder size via `FindFirstFileExW` with large fetches and basic info: sizes come straight
//! from the directory listing, with no per-file call. Subfolders are summed in parallel.

use std::path::Path;

use rayon::prelude::*;
use windows::core::HSTRING;
use windows::Win32::Foundation::{FILETIME, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH,
    WIN32_FIND_DATAW,
};

/// Total bytes of a file or folder tree. Symlinks and junctions are not followed.
pub fn size_of(path: &Path) -> u64 {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => dir_size(path),
        _ => 0,
    }
}

fn dir_size(dir: &Path) -> u64 {
    let pattern = HSTRING::from(dir.join("*").as_os_str());
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: valid pattern string and out struct; the handle is closed below.
    let handle = unsafe {
        FindFirstFileExW(
            &pattern,
            FindExInfoBasic,
            &mut data as *mut _ as *mut core::ffi::c_void,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    let Ok(handle) = handle else { return 0 };
    if handle == INVALID_HANDLE_VALUE {
        return 0;
    }
    let mut files = 0u64;
    let mut subdirs = Vec::new();
    loop {
        let attrs = data.dwFileAttributes;
        let len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name = &data.cFileName[..len];
        let dot = name == [b'.' as u16] || name == [b'.' as u16, b'.' as u16];
        if !dot {
            if attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
                if attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                    subdirs.push(dir.join(String::from_utf16_lossy(name)));
                }
            } else {
                files += (u64::from(data.nFileSizeHigh) << 32) | u64::from(data.nFileSizeLow);
            }
        }
        // SAFETY: same handle and struct.
        if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
            break;
        }
    }
    // SAFETY: handle came from FindFirstFileExW.
    let _ = unsafe { FindClose(handle) };
    let _ = FILETIME::default();
    files + subdirs.par_iter().map(|d| dir_size(d)).sum::<u64>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_portable_implementation() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("a/b")).unwrap();
        std::fs::write(d.path().join("x"), vec![0u8; 10]).unwrap();
        std::fs::write(d.path().join("a/y"), vec![0u8; 2000]).unwrap();
        std::fs::write(d.path().join("a/b/z"), vec![0u8; 30]).unwrap();
        assert_eq!(size_of(d.path()), 2040);
        assert_eq!(size_of(d.path()), raze_core::scan::size_of(d.path()));
    }
}

#[cfg(test)]
mod timing {
    /// `cargo test --release -p raze-win time_temp -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn time_temp() {
        let tmp = std::env::temp_dir();
        for _ in 0..2 {
            let t = std::time::Instant::now();
            let a = super::size_of(&tmp);
            let fast = t.elapsed();
            let t = std::time::Instant::now();
            let b = raze_core::scan::size_of(&tmp);
            println!("fast {fast:?} ({a}) portable {:?} ({b})", t.elapsed());
        }
        let t = std::time::Instant::now();
        let p = crate::cleaners::plan_target(crate::cleaners::target("user-temp").unwrap());
        println!("plan_target {:?} items {}", t.elapsed(), p.len());
    }
}
