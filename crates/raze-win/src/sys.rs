//! Process, environment and privilege helpers.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Do not flash a console window when a GUI front end shells out.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

pub fn env_path(name: &str) -> Option<PathBuf> {
    env(name).map(PathBuf::from)
}

/// Expand `%VAR%` references. Unknown variables are left as-is.
pub fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match env(name) {
                    Some(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Run a tool hidden and capture its output. Output is decoded as UTF-8, falling back to lossy.
pub fn run_capture(program: &str, args: &[&str]) -> std::io::Result<(bool, String)> {
    let out: Output = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        text.push_str(&String::from_utf8_lossy(&out.stderr));
    }
    Ok((out.status.success(), text))
}

pub fn powershell(script: &str) -> std::io::Result<(bool, String)> {
    run_capture(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"),
        ],
    )
}

/// True when the Windows display language is Turkish.
pub fn is_turkish() -> bool {
    // SAFETY: no arguments; returns a LANGID.
    let lang = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    lang & 0x3ff == 0x1f
}

/// Whether this process runs with an elevated (administrator) token.
/// Hand this process's idle pages back to Windows. Pages come back on demand,
/// so this only lowers the figure Task Manager shows while the app sits idle.
pub fn trim_memory() {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // SAFETY: the pseudo-handle of the current process is always valid; usize::MAX for
    // both bounds is the documented request to trim the working set.
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

pub fn is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: queries our own token into a correctly sized struct; the handle is closed.
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

/// Relaunch the current executable elevated through UAC with the given arguments.
pub fn relaunch_elevated(args: &str) -> std::io::Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let exe = std::env::current_exe()?;
    let exe = HSTRING::from(exe.as_os_str());
    let params = HSTRING::from(args);
    let verb = HSTRING::from("runas");
    // SAFETY: all strings are valid, NUL-terminated HSTRINGs that outlive the call.
    let r = unsafe { ShellExecuteW(None, &verb, &exe, &params, PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as isize <= 32 {
        return Err(std::io::Error::other("elevation was cancelled or failed"));
    }
    Ok(())
}

/// Ask Windows to delete a file at the next reboot (needs administrator rights).
pub fn delete_on_reboot(path: &std::path::Path) -> std::io::Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
    let p = HSTRING::from(path.as_os_str());
    // SAFETY: valid string; NULL destination means delete.
    unsafe { MoveFileExW(&p, PCWSTR::null(), MOVEFILE_DELAY_UNTIL_REBOOT) }
        .map_err(|e| std::io::Error::other(e.to_string()))
}

/// Take ownership of a locked or TrustedInstaller-owned path and grant Administrators full
/// control, so it can be removed. Needs elevation.
pub fn take_ownership(path: &std::path::Path, recursive: bool) -> std::io::Result<()> {
    let p = path.to_string_lossy().to_string();
    let mut args = vec!["/F", p.as_str(), "/A"];
    if recursive {
        args.extend(["/R", "/D", "Y"]);
    }
    let (ok, out) = run_capture("takeown.exe", &args)?;
    if !ok {
        return Err(std::io::Error::other(out));
    }
    // S-1-5-32-544 is BUILTIN\Administrators, which avoids localised group names.
    let mut args = vec![p.as_str(), "/grant", "*S-1-5-32-544:F"];
    if recursive {
        args.extend(["/T", "/C"]);
    }
    let (ok, out) = run_capture("icacls.exe", &args)?;
    if !ok {
        return Err(std::io::Error::other(out));
    }
    Ok(())
}

/// Where Raze keeps its own data. Portable mode (a `raze.portable` file next to the executable)
/// keeps everything next to the executable instead of in `%LOCALAPPDATA%`.
pub fn data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("raze.portable").exists() {
                return dir.join("raze-data");
            }
        }
    }
    env_path("LOCALAPPDATA")
        .unwrap_or_else(std::env::temp_dir)
        .join("Raze")
}

pub fn is_portable() -> bool {
    data_dir().ends_with("raze-data")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_known_and_keeps_unknown() {
        std::env::set_var("RAZE_TEST_VAR", r"C:\x");
        assert_eq!(expand_env(r"%RAZE_TEST_VAR%\y"), r"C:\x\y");
        assert_eq!(expand_env(r"%NOPE_NOT_SET%\y"), r"%NOPE_NOT_SET%\y");
        assert_eq!(expand_env("100%"), "100%");
    }
}

/// A fixed local drive with its capacity, for the overview screen.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Drive {
    pub root: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
}

/// Fixed (non-removable, non-network) drives with their total and free bytes.
pub fn drives() -> Vec<Drive> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW,
    };
    const DRIVE_FIXED: u32 = 3;
    let mut buf = [0u16; 512];
    // SAFETY: buffer is valid for its length; the call writes NUL-separated root strings.
    let n = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    let roots: Vec<String> = String::from_utf16_lossy(&buf[..n.min(buf.len())])
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let mut out = Vec::new();
    for root in roots {
        let h = HSTRING::from(root.as_str());
        // SAFETY: valid NUL-terminated string.
        if unsafe { GetDriveTypeW(&h) } != DRIVE_FIXED {
            continue;
        }
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        // SAFETY: out-pointers are valid for the duration of the call.
        let ok =
            unsafe { GetDiskFreeSpaceExW(&h, Some(&mut avail), Some(&mut total), Some(&mut free)) }
                .is_ok();
        if !ok || total == 0 {
            continue;
        }
        let mut name = [0u16; 261];
        // SAFETY: name buffer is valid; other outputs are not requested.
        let _ = unsafe {
            GetVolumeInformationW(PCWSTR(h.as_ptr()), Some(&mut name), None, None, None, None)
        };
        let label = String::from_utf16_lossy(&name)
            .trim_end_matches('\0')
            .to_string();
        out.push(Drive {
            root: root.trim_end_matches('\\').to_string(),
            label,
            total,
            free: avail,
        });
    }
    out
}

/// Show an item where it lives so the user can check it before deleting:
/// files and folders selected in Explorer, registry keys opened in Registry Editor at that key,
/// services and tasks in their consoles.
pub fn reveal(kind: &str, path: &str) -> std::io::Result<()> {
    use std::process::Command;
    match kind {
        "file" | "folder" | "shortcut" => {
            let p = std::path::Path::new(path);
            if p.exists() {
                Command::new("explorer.exe")
                    .raw_arg(format!("/select,\"{path}\""))
                    .spawn()?;
            } else if let Some(parent) = p.parent().filter(|d| d.exists()) {
                Command::new("explorer.exe").arg(parent).spawn()?;
            } else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "not found",
                ));
            }
        }
        "registry_key" | "registry_value" | "startup" | "firewall" => {
            // Registry Editor opens at its LastKey; set it, then start a new instance (/m).
            let full = path
                .replacen("HKLM\\", "HKEY_LOCAL_MACHINE\\", 1)
                .replacen("HKCU\\", "HKEY_CURRENT_USER\\", 1)
                .replacen("HKU\\", "HKEY_USERS\\", 1)
                .replacen("HKCR\\", "HKEY_CLASSES_ROOT\\", 1);
            let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
                .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Applets\Regedit")?;
            k.set_value("LastKey", &format!("Computer\\{full}"))?;
            Command::new("regedit.exe").arg("/m").spawn()?;
        }
        "service" => {
            Command::new("mmc.exe").arg("services.msc").spawn()?;
        }
        "scheduled_task" => {
            Command::new("mmc.exe").arg("taskschd.msc").spawn()?;
        }
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "nothing to show",
            ))
        }
    }
    Ok(())
}
