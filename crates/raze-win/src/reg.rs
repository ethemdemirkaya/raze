//! Registry helpers over `winreg`, using full textual paths like `HKLM\SOFTWARE\Foo`.
//!
//! Every key is opened in the 64-bit view; 32-bit data is addressed through its literal
//! `WOW6432Node` path, so a path string always means exactly one key.

use std::io;

use winreg::enums::*;
use winreg::{RegKey, RegValue, HKEY};

pub const UNINSTALL_64: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
pub const UNINSTALL_32: &str =
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
pub const UNINSTALL_USER: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall";

pub fn split(path: &str) -> io::Result<(HKEY, &str)> {
    let (root, rest) = path.split_once('\\').unwrap_or((path, ""));
    let hkey = match root.to_ascii_uppercase().as_str() {
        "HKLM" | "HKEY_LOCAL_MACHINE" => HKEY_LOCAL_MACHINE,
        "HKCU" | "HKEY_CURRENT_USER" => HKEY_CURRENT_USER,
        "HKU" | "HKEY_USERS" => HKEY_USERS,
        "HKCR" | "HKEY_CLASSES_ROOT" => HKEY_CLASSES_ROOT,
        other => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("unknown registry root `{other}`"),
            ))
        }
    };
    Ok((hkey, rest))
}

pub fn open(path: &str) -> io::Result<RegKey> {
    let (hkey, sub) = split(path)?;
    RegKey::predef(hkey).open_subkey_with_flags(sub, KEY_READ | KEY_WOW64_64KEY)
}

pub fn open_rw(path: &str) -> io::Result<RegKey> {
    let (hkey, sub) = split(path)?;
    RegKey::predef(hkey).open_subkey_with_flags(sub, KEY_ALL_ACCESS | KEY_WOW64_64KEY)
}

pub fn exists(path: &str) -> bool {
    open(path).is_ok()
}

pub fn subkeys(path: &str) -> Vec<String> {
    open(path)
        .map(|k| k.enum_keys().filter_map(Result::ok).collect())
        .unwrap_or_default()
}

pub fn string(key: &RegKey, name: &str) -> Option<String> {
    key.get_value::<String, _>(name)
        .ok()
        .map(|s| s.trim_matches(char::from(0)).trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn dword(key: &RegKey, name: &str) -> Option<u32> {
    key.get_value::<u32, _>(name).ok()
}

/// Values of a key rendered as text, for snapshots and reasons.
pub fn values(key: &RegKey) -> Vec<(String, RegValue)> {
    key.enum_values().filter_map(Result::ok).collect()
}

pub fn render(v: &RegValue) -> String {
    match v.vtype {
        REG_SZ | REG_EXPAND_SZ | REG_MULTI_SZ => {
            let wide: Vec<u16> = v
                .bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&wide)
                .trim_end_matches('\0')
                .replace('\0', "\n")
        }
        REG_DWORD if v.bytes.len() >= 4 => {
            u32::from_le_bytes([v.bytes[0], v.bytes[1], v.bytes[2], v.bytes[3]]).to_string()
        }
        REG_QWORD if v.bytes.len() >= 8 => {
            let mut b = [0u8; 8];
            b.copy_from_slice(&v.bytes[..8]);
            u64::from_le_bytes(b).to_string()
        }
        _ => v.bytes.iter().map(|b| format!("{b:02x}")).collect(),
    }
}

/// Number of the registry type, for manifests.
pub fn vtype_code(v: &RegValue) -> u32 {
    v.vtype.clone() as u32
}

pub fn vtype_from_code(code: u32) -> RegType {
    match code {
        0 => REG_NONE,
        1 => REG_SZ,
        2 => REG_EXPAND_SZ,
        3 => REG_BINARY,
        4 => REG_DWORD,
        5 => REG_DWORD_BIG_ENDIAN,
        6 => REG_LINK,
        7 => REG_MULTI_SZ,
        8 => REG_RESOURCE_LIST,
        9 => REG_FULL_RESOURCE_DESCRIPTOR,
        10 => REG_RESOURCE_REQUIREMENTS_LIST,
        11 => REG_QWORD,
        _ => REG_BINARY,
    }
}

/// Delete a key and everything below it.
pub fn delete_tree(path: &str) -> io::Result<()> {
    let (parent, leaf) = path
        .rsplit_once('\\')
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "cannot delete a root key"))?;
    let parent = open_rw(parent)?;
    parent.delete_subkey_all(leaf)
}

pub fn delete_value(path: &str, name: &str) -> io::Result<()> {
    open_rw(path)?.delete_value(name)
}

/// SIDs of user hives currently loaded under `HKEY_USERS` (real users only).
pub fn loaded_user_sids() -> Vec<String> {
    RegKey::predef(HKEY_USERS)
        .enum_keys()
        .filter_map(Result::ok)
        .filter(|s| s.starts_with("S-1-5-21-") && !s.ends_with("_Classes"))
        .collect()
}

/// SID of the user running Raze (cached).
pub fn current_user_sid() -> Option<String> {
    static SID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    SID.get_or_init(|| {
        let (ok, out) =
            crate::sys::run_capture("whoami.exe", &["/user", "/fo", "csv", "/nh"]).ok()?;
        if !ok {
            return None;
        }
        out.trim()
            .rsplit(',')
            .next()
            .map(|s| s.trim_matches('"').to_string())
    })
    .clone()
}

/// Loaded hives of users *other* than the current one (the current one is HKCU).
pub fn other_user_sids() -> Vec<String> {
    let me = current_user_sid();
    loaded_user_sids()
        .into_iter()
        .filter(|s| Some(s) != me.as_ref())
        .collect()
}

/// Profile folders from `ProfileList`, for multi-user scans: (sid, path).
pub fn user_profiles() -> Vec<(String, String)> {
    let base = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";
    subkeys(base)
        .into_iter()
        .filter(|sid| sid.starts_with("S-1-5-21-"))
        .filter_map(|sid| {
            let k = open(&format!("{base}\\{sid}")).ok()?;
            let p = string(&k, "ProfileImagePath")?;
            Some((sid, crate::sys::expand_env(&p)))
        })
        .collect()
}
