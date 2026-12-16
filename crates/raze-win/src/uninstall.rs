//! Running the vendor's own uninstaller (or the package manager's) and waiting for it properly.

use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

use raze_core::model::{InstalledApp, Source};

use crate::reg;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Show the vendor's uninstall UI.
    Interactive,
    /// Ask for a silent uninstall where the installer technology supports it.
    Quiet,
}

/// A command line split into the program and its raw, unparsed argument string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLine {
    pub program: String,
    pub args: String,
}

impl std::fmt::Display for CommandLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.args.is_empty() {
            write!(f, "\"{}\"", self.program)
        } else {
            write!(f, "\"{}\" {}", self.program, self.args)
        }
    }
}

/// Split an `UninstallString` the way `CreateProcess` would: a quoted program, or everything up
/// to the first `.exe`, then the rest verbatim.
pub fn split_command(cmd: &str) -> Option<CommandLine> {
    let cmd = crate::sys::expand_env(cmd.trim());
    if cmd.is_empty() {
        return None;
    }
    if let Some(rest) = cmd.strip_prefix('"') {
        let (prog, args) = rest.split_once('"')?;
        return Some(CommandLine {
            program: prog.to_string(),
            args: args.trim().to_string(),
        });
    }
    let lower = cmd.to_ascii_lowercase();
    let end = lower
        .find(".exe")
        .map(|i| i + 4)
        .unwrap_or_else(|| lower.find(' ').unwrap_or(cmd.len()));
    Some(CommandLine {
        program: cmd[..end].trim().to_string(),
        args: cmd[end..].trim().to_string(),
    })
}

/// The `{GUID}` product code of an MSI uninstall string.
pub fn msi_product_code(cmd: &str) -> Option<String> {
    let start = cmd.find('{')?;
    let end = cmd[start..].find('}')? + start;
    let code = &cmd[start..=end];
    (code.len() == 38).then(|| code.to_uppercase())
}

/// Silent switches for the common EXE installer technologies, keyed by a fingerprint of the
/// uninstaller's file name or arguments.
fn quiet_switch(program: &str, args: &str) -> Option<&'static str> {
    let p = program.to_ascii_lowercase();
    let file = p.rsplit('\\').next().unwrap_or(&p);
    if file.starts_with("unins")
        && file.ends_with(".exe")
        && file.chars().any(|c| c.is_ascii_digit())
    {
        return Some("/VERYSILENT /SUPPRESSMSGBOXES /NORESTART"); // Inno Setup
    }
    if args.to_ascii_lowercase().contains("--uninstall") {
        return None; // Chromium-style; already has its own flags
    }
    if file == "uninstall.exe" || file == "uninst.exe" || file.ends_with("-uninstall.exe") {
        return Some("/S"); // NSIS
    }
    None
}

/// The command Raze will run for this app. `None` means there is no uninstaller: use forced
/// removal instead.
pub fn plan(app: &InstalledApp, mode: Mode) -> Option<CommandLine> {
    let quiet = mode == Mode::Quiet;
    // Prefer the package manager that owns the app, so its own database stays correct.
    if let Some(m) = &app.managed_by {
        if let Some(c) = manager_command(m, app, quiet) {
            return Some(c);
        }
    }
    if let Some(c) = manager_command(&app.source, app, quiet) {
        return Some(c);
    }
    if quiet {
        if let Some(q) = app
            .quiet_uninstall_command
            .as_deref()
            .and_then(split_command)
        {
            return Some(q);
        }
    }
    let raw = app.uninstall_command.as_deref()?;
    if app.is_msi() {
        if let Some(code) = msi_product_code(raw) {
            return Some(CommandLine {
                program: "msiexec.exe".into(),
                args: if quiet {
                    format!("/x {code} /qn /norestart")
                } else {
                    format!("/x {code}")
                },
            });
        }
    }
    let mut c = split_command(raw)?;
    if quiet {
        if let Some(sw) = quiet_switch(&c.program, &c.args) {
            if !c
                .args
                .to_ascii_lowercase()
                .contains(&sw[..2].to_ascii_lowercase())
            {
                c.args = format!("{} {sw}", c.args).trim().to_string();
            }
        }
    }
    Some(c)
}

fn manager_command(src: &Source, app: &InstalledApp, quiet: bool) -> Option<CommandLine> {
    match src {
        Source::Winget { id } => Some(CommandLine {
            program: "winget.exe".into(),
            args: format!(
                "uninstall --id {id} --exact {}--accept-source-agreements --disable-interactivity",
                if quiet { "--silent " } else { "" }
            ),
        }),
        Source::Chocolatey { id } => Some(CommandLine {
            program: "choco.exe".into(),
            args: format!("uninstall {id} -y"),
        }),
        Source::Scoop { .. } => {
            let name = app.id.strip_prefix("scoop:").unwrap_or(&app.name);
            Some(CommandLine {
                program: "powershell.exe".into(),
                args: format!("-NoProfile -Command scoop uninstall {name}"),
            })
        }
        Source::Msix { package_full_name } => Some(CommandLine {
            program: "powershell.exe".into(),
            args: format!("-NoProfile -Command Remove-AppxPackage -Package '{package_full_name}'"),
        }),
        Source::Registry { .. } => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Outcome {
    pub command: String,
    pub exit_code: Option<i32>,
    /// The app's uninstall entry is gone after the run.
    pub entry_removed: bool,
    pub elapsed_ms: u128,
}

/// Snapshot of running processes: (pid, parent pid).
pub fn process_table() -> Vec<(u32, u32)> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: plain Toolhelp enumeration; the entry struct is sized before use and the
    // snapshot handle is closed on every path.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                out.push((e.th32ProcessID, e.th32ParentProcessID));
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// Follows an uninstaller and everything it starts. NSIS and Inno uninstallers copy themselves
/// to `%TEMP%` and relaunch (often elevated through UAC, which still records the requester as
/// parent), then the original exits. Waiting only for the first process is why a finished or
/// cancelled uninstall used to look "still running".
pub struct ProcessTree {
    known: std::collections::HashSet<u32>,
}

impl ProcessTree {
    pub fn new(root: u32) -> Self {
        ProcessTree {
            known: [root].into_iter().collect(),
        }
    }

    /// Adopt new descendants and report whether any member is still running.
    pub fn alive(&mut self) -> bool {
        let table = process_table();
        loop {
            let before = self.known.len();
            for (pid, ppid) in &table {
                if *pid != 0 && self.known.contains(ppid) {
                    self.known.insert(*pid);
                }
            }
            if self.known.len() == before {
                break;
            }
        }
        table.iter().any(|(pid, _)| self.known.contains(pid))
    }
}

/// Start a program, elevating through UAC if Windows says it needs it (error 740).
/// Returns the root process id.
fn launch(cmd: &CommandLine) -> std::io::Result<u32> {
    match Command::new(&cmd.program).raw_arg(&cmd.args).spawn() {
        Ok(child) => Ok(child.id()),
        Err(e) if e.raw_os_error() == Some(740) => launch_elevated(cmd),
        Err(e) => Err(e),
    }
}

fn launch_elevated(cmd: &CommandLine) -> std::io::Result<u32> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::GetProcessId;
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb = HSTRING::from("runas");
    let file = HSTRING::from(cmd.program.as_str());
    let params = HSTRING::from(cmd.args.as_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: all strings outlive the call; the returned process handle is closed below.
    unsafe {
        ShellExecuteExW(&mut info)
            .map_err(|e| std::io::Error::other(format!("elevation cancelled or failed: {e}")))?;
        // SHELLEXECUTEINFOW is packed on 32-bit Windows: copy the handle out instead of
        // borrowing the field, which would be a misaligned reference.
        let process = info.hProcess;
        if process.is_invalid() {
            return Err(std::io::Error::other("the uninstaller did not start"));
        }
        let pid = GetProcessId(process);
        let _ = CloseHandle(process);
        Ok(pid)
    }
}

/// Run the uninstaller and wait until it, and every process it started, has exited; then give
/// the uninstall entry up to `grace` to disappear (some uninstallers remove it last).
pub fn run(app: &InstalledApp, mode: Mode, grace: Duration) -> std::io::Result<Outcome> {
    let cmd = plan(app, mode).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "this app has no uninstaller; use forced removal",
        )
    })?;
    let started = Instant::now();
    let root = launch(&cmd)?;
    crate::adapters::invalidate_cache();
    let mut tree = ProcessTree::new(root);
    // Safety net only; a real uninstaller that runs an hour is waiting for the user.
    let limit = Duration::from_secs(60 * 60);
    while tree.alive() && started.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(250));
    }
    let key = match &app.source {
        Source::Registry { key, .. } if !key.is_empty() => Some(key.clone()),
        _ => None,
    };
    let gone = || key.as_deref().map(|k| !reg::exists(k)).unwrap_or(true);
    let deadline = Instant::now() + grace;
    let mut entry_removed = gone();
    while !entry_removed && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(500));
        entry_removed = gone();
    }
    Ok(Outcome {
        command: cmd.to_string(),
        exit_code: None,
        entry_removed,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use raze_core::model::{Arch, Hive};

    fn app(cmd: &str) -> InstalledApp {
        InstalledApp {
            id: "x".into(),
            name: "X".into(),
            version: None,
            publisher: None,
            install_date: None,
            install_location: None,
            uninstall_command: Some(cmd.into()),
            quiet_uninstall_command: None,
            size_bytes: None,
            arch: Arch::X64,
            source: Source::Registry {
                hive: Hive::Hklm,
                view: Arch::X64,
                key: "k".into(),
            },
            icon_path: None,
            system_component: false,
            user_scope: None,
            managed_by: None,
        }
    }

    #[test]
    fn splits_quoted_and_bare_commands() {
        assert_eq!(
            split_command(r#""C:\Program Files\Foo\uninst.exe" /x --y"#).unwrap(),
            CommandLine {
                program: r"C:\Program Files\Foo\uninst.exe".into(),
                args: "/x --y".into()
            }
        );
        assert_eq!(
            split_command(r"C:\Program Files\Foo\uninst.exe /x").unwrap(),
            CommandLine {
                program: r"C:\Program Files\Foo\uninst.exe".into(),
                args: "/x".into()
            }
        );
    }

    #[test]
    fn msi_is_rewritten_to_remove() {
        let a = app("MsiExec.exe /I{12345678-1234-1234-1234-123456789ABC}");
        let c = plan(&a, Mode::Quiet).unwrap();
        assert_eq!(c.program, "msiexec.exe");
        assert_eq!(
            c.args,
            "/x {12345678-1234-1234-1234-123456789ABC} /qn /norestart"
        );
        assert_eq!(
            plan(&a, Mode::Interactive).unwrap().args,
            "/x {12345678-1234-1234-1234-123456789ABC}"
        );
    }

    #[test]
    fn quiet_switches_by_technology() {
        assert!(plan(&app(r#""C:\P\unins000.exe""#), Mode::Quiet)
            .unwrap()
            .args
            .contains("/VERYSILENT"));
        assert_eq!(
            plan(&app(r#""C:\P\uninstall.exe""#), Mode::Quiet)
                .unwrap()
                .args,
            "/S"
        );
        assert_eq!(
            plan(&app(r#""C:\P\uninstall.exe" /S"#), Mode::Quiet)
                .unwrap()
                .args,
            "/S"
        );
        assert_eq!(
            plan(&app(r#""C:\P\weird.exe""#), Mode::Quiet).unwrap().args,
            ""
        );
    }

    #[test]
    fn process_tree_follows_children_after_the_parent_exits() {
        // cmd starts a detached child (ping ~2 s) and exits at once, like NSIS/Inno do.
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/c", "start", "/b", "ping", "-n", "3", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        let mut tree = ProcessTree::new(child.id());
        while tree.alive() {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            started.elapsed() >= Duration::from_millis(1500),
            "returned when the parent exited"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        let _ = child.wait();
    }

    #[test]
    fn managed_apps_go_through_their_manager() {
        let mut a = app("x.exe");
        a.managed_by = Some(Source::Winget {
            id: "Foo.Bar".into(),
        });
        let c = plan(&a, Mode::Quiet).unwrap();
        assert_eq!(c.program, "winget.exe");
        assert!(c
            .args
            .starts_with("uninstall --id Foo.Bar --exact --silent"));
    }
}
