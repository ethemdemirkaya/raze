//! Universal adapters: WinGet, Chocolatey, Scoop and MSIX/Store, normalised to `InstalledApp`.
//!
//! Each adapter is optional: if the tool is not installed it returns nothing, quickly.

use std::path::PathBuf;

use raze_core::model::{Arch, InstalledApp, Source};

use crate::sys;

fn blank(id: String, name: String, source: Source) -> InstalledApp {
    InstalledApp {
        id,
        name,
        version: None,
        publisher: None,
        install_date: None,
        install_location: None,
        uninstall_command: None,
        quiet_uninstall_command: None,
        size_bytes: None,
        arch: Arch::Any,
        source,
        icon_path: None,
        system_component: false,
        user_scope: None,
        managed_by: None,
    }
}

fn on_path(exe: &str) -> bool {
    sys::run_capture("where.exe", &[exe])
        .map(|(ok, _)| ok)
        .unwrap_or(false)
}

// ---- cache --------------------------------------------------------------------------------

const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5 * 60);

fn cache_file() -> PathBuf {
    sys::data_dir().join("packages-cache.json")
}

/// Package-manager records and MSIX packages: all four sources queried in parallel, then
/// cached for five minutes (WinGet alone takes seconds). Uninstalls clear the cache.
pub fn packages() -> (Vec<InstalledApp>, Vec<InstalledApp>) {
    let path = cache_file();
    let fresh = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < CACHE_TTL);
    if fresh {
        if let Some(v) = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
        {
            return v;
        }
    }
    let (managed, msix) = std::thread::scope(|s| {
        let w = s.spawn(winget);
        let c = s.spawn(chocolatey);
        let sc = s.spawn(scoop);
        let m = s.spawn(msix);
        let mut managed = w.join().unwrap_or_default();
        managed.extend(c.join().unwrap_or_default());
        managed.extend(sc.join().unwrap_or_default());
        (managed, m.join().unwrap_or_default())
    });
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(
        &path,
        serde_json::to_vec(&(&managed, &msix)).unwrap_or_default(),
    );
    (managed, msix)
}

/// Drop the package cache, e.g. after something was uninstalled.
pub fn invalidate_cache() {
    let _ = std::fs::remove_file(cache_file());
}

// ---- WinGet ---------------------------------------------------------------------------------

/// Packages WinGet knows are installed and that come from the `winget` source.
pub fn winget() -> Vec<InstalledApp> {
    if !on_path("winget.exe") {
        return Vec::new();
    }
    let Ok((true, out)) = sys::run_capture(
        "winget.exe",
        &[
            "list",
            "--source",
            "winget",
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
    ) else {
        return Vec::new();
    };
    parse_winget_table(&out)
        .into_iter()
        .map(|row| {
            let mut a = blank(
                format!("winget:{}", row.id),
                row.name,
                Source::Winget { id: row.id },
            );
            a.version = Some(row.version).filter(|v| !v.is_empty());
            a
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub struct WingetRow {
    pub name: String,
    pub id: String,
    pub version: String,
}

/// Parse `winget list` output. Headers are localised, so columns are found from the header
/// line directly above the `-----` rule, by where each header word starts.
pub fn parse_winget_table(out: &str) -> Vec<WingetRow> {
    // Progress spinners use `\r`; only the text after the last one on a line is real.
    let lines: Vec<&str> = out
        .lines()
        .map(|l| l.rsplit('\r').next().unwrap_or(l))
        .collect();
    let Some(rule) = lines
        .iter()
        .position(|l| l.trim_start().starts_with("---") && l.trim().chars().all(|c| c == '-'))
    else {
        return Vec::new();
    };
    let Some(header) = rule.checked_sub(1).map(|i| lines[i]) else {
        return Vec::new();
    };
    let header: Vec<char> = header.chars().collect();
    let mut starts = vec![0usize];
    for i in 1..header.len() {
        if header[i - 1] == ' ' && header[i] != ' ' {
            starts.push(i);
        }
    }
    if starts.len() < 3 {
        return Vec::new();
    }
    let col = |chars: &[char], i: usize| -> String {
        let s = starts[i].min(chars.len());
        let e = starts
            .get(i + 1)
            .copied()
            .unwrap_or(chars.len())
            .min(chars.len());
        chars[s..e].iter().collect::<String>().trim().to_string()
    };
    lines[rule + 1..]
        .iter()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let chars: Vec<char> = l.chars().collect();
            let row = WingetRow {
                name: col(&chars, 0),
                id: col(&chars, 1),
                version: col(&chars, 2),
            };
            (!row.id.is_empty() && !row.id.contains(' ')).then_some(row)
        })
        .collect()
}

// ---- Chocolatey -----------------------------------------------------------------------------

pub fn chocolatey() -> Vec<InstalledApp> {
    if !on_path("choco.exe") {
        return Vec::new();
    }
    let Ok((true, out)) = sys::run_capture("choco.exe", &["list", "--limit-output"]) else {
        return Vec::new();
    };
    parse_choco(&out)
        .into_iter()
        .map(|(id, version)| {
            let mut a = blank(format!("choco:{id}"), id.clone(), Source::Chocolatey { id });
            a.version = Some(version);
            a
        })
        .collect()
}

pub fn parse_choco(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| {
            let (id, v) = l.trim().split_once('|')?;
            (!id.is_empty() && !id.ends_with(".install") && id != "chocolatey")
                .then(|| (id.to_string(), v.to_string()))
        })
        .collect()
}

// ---- Scoop ----------------------------------------------------------------------------------

/// Scoop apps, read straight from `%SCOOP%\apps` (no PowerShell round trip).
pub fn scoop() -> Vec<InstalledApp> {
    let root = sys::env_path("SCOOP")
        .or_else(|| sys::env_path("USERPROFILE").map(|p| p.join("scoop")))
        .map(|p| p.join("apps"));
    let Some(root) = root.filter(|p| p.is_dir()) else {
        return Vec::new();
    };
    scoop_from(&root)
}

pub fn scoop_from(apps_dir: &std::path::Path) -> Vec<InstalledApp> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(apps_dir) else {
        return out;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name == "scoop" {
            continue;
        }
        let current: PathBuf = e.path().join("current");
        let manifest = std::fs::read_to_string(current.join("manifest.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let install = std::fs::read_to_string(current.join("install.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        let bucket = install
            .as_ref()
            .and_then(|v| v.get("bucket")?.as_str().map(str::to_string))
            .unwrap_or_else(|| "main".into());
        let mut a = blank(
            format!("scoop:{name}"),
            name.clone(),
            Source::Scoop { bucket },
        );
        a.version = manifest
            .as_ref()
            .and_then(|m| m.get("version")?.as_str().map(str::to_string));
        a.install_location = Some(e.path().to_string_lossy().to_string());
        a.uninstall_command = Some(format!("scoop uninstall {name}"));
        a.size_bytes = Some(raze_core::scan::size_of(&e.path()));
        out.push(a);
    }
    out
}

// ---- MSIX / Store ---------------------------------------------------------------------------

/// Store and sideloaded MSIX packages for the current user, excluding frameworks and
/// Windows-signed system packages.
pub fn msix() -> Vec<InstalledApp> {
    let script = "Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.IsResourcePackage \
        -and $_.SignatureKind -ne 'System' -and -not $_.NonRemovable } | \
        Select-Object Name,PackageFullName,Version,Publisher,InstallLocation,Architecture,SignatureKind | \
        ConvertTo-Json -Compress";
    let Ok((true, out)) = sys::powershell(script) else {
        return Vec::new();
    };
    parse_msix_json(&out)
}

pub fn parse_msix_json(out: &str) -> Vec<InstalledApp> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(out.trim()) else {
        return Vec::new();
    };
    let items = match v {
        serde_json::Value::Array(a) => a,
        obj @ serde_json::Value::Object(_) => vec![obj],
        _ => return Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|p| {
            let s = |k: &str| p.get(k).and_then(|x| x.as_str()).map(str::to_string);
            let full = s("PackageFullName")?;
            let name = s("Name")?;
            let mut a = blank(
                format!("msix:{full}"),
                pretty_package_name(&name),
                Source::Msix {
                    package_full_name: full.clone(),
                },
            );
            a.version = s("Version");
            a.publisher = s("Publisher").map(|p| publisher_cn(&p));
            a.install_location = s("InstallLocation");
            if let Some(loc) = a.install_location.clone() {
                if let Some(n) = manifest_value(&loc, "DisplayName") {
                    a.name = n;
                }
                if let Some(p) = manifest_value(&loc, "PublisherDisplayName") {
                    a.publisher = Some(p);
                }
            }
            a.arch = match p.get("Architecture").and_then(|x| x.as_i64()) {
                Some(0) => Arch::X86,
                Some(9) => Arch::X64,
                Some(12) => Arch::Arm64,
                _ => Arch::Any,
            };
            a.uninstall_command = Some(format!("Remove-AppxPackage -Package {full}"));
            Some(a)
        })
        .collect()
}

/// `SpotifyAB.SpotifyMusic` -> `Spotify Music`; `Microsoft.NET.Native.Runtime.2.2` ->
/// `NET Native Runtime 2.2`. Used when the manifest has no literal display name.
pub fn pretty_package_name(name: &str) -> String {
    let segments: Vec<&str> = name.split('.').collect();
    let rest = if segments.len() > 1 {
        &segments[1..]
    } else {
        &segments[..]
    };
    let mut words: Vec<String> = Vec::new();
    for seg in rest {
        if seg.chars().all(|c| c.is_ascii_digit()) {
            match words.last_mut() {
                Some(last) if last.chars().next().is_some_and(|c| c.is_ascii_digit()) => {
                    last.push('.');
                    last.push_str(seg);
                }
                _ => words.push(seg.to_string()),
            }
            continue;
        }
        let chars: Vec<char> = seg.chars().collect();
        let mut w = String::new();
        for (i, &c) in chars.iter().enumerate() {
            let boundary = i > 0
                && c.is_uppercase()
                && (chars[i - 1].is_lowercase()
                    || chars.get(i + 1).is_some_and(|n| n.is_lowercase())
                        && chars[i - 1].is_uppercase());
            if boundary {
                words.push(std::mem::take(&mut w));
            }
            w.push(c);
        }
        words.push(w);
    }
    let out = words
        .into_iter()
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if out.is_empty() {
        name.to_string()
    } else {
        out
    }
}

/// A literal `<Properties>` value (`DisplayName`, `PublisherDisplayName`) from a package's
/// AppxManifest.xml, unless it is a resource reference.
pub fn manifest_value(install_location: &str, tag: &str) -> Option<String> {
    let xml =
        std::fs::read_to_string(std::path::Path::new(install_location).join("AppxManifest.xml"))
            .ok()?;
    let props = &xml[xml.find("<Properties")?..];
    let open = format!("<{tag}>");
    let start = props.find(&open)? + open.len();
    let end = props[start..].find(&format!("</{tag}>"))? + start;
    let name = props[start..end].trim();
    (!name.is_empty() && !name.starts_with("ms-resource:")).then(|| name.replace("&amp;", "&"))
}

/// `CN=Spotify AB, O=Spotify AB, C=SE` -> `Spotify AB`.
fn publisher_cn(dn: &str) -> String {
    dn.split(',')
        .find_map(|part| part.trim().strip_prefix("CN="))
        .unwrap_or(dn)
        .trim_matches('"')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_localised_winget_table() {
        let out = "\r   - \r   \\ \r\
Ad                              Kimlik                         Sürüm         Kullanılabilir Kaynak\n\
-----------------------------------------------------------------------------------------------\n\
7-Zip 24.08 (x64)               7zip.7zip                      24.08                        winget\n\
Visual Studio Code              Microsoft.VisualStudioCode     1.96.0        1.96.2         winget\n\
Nötr Uygulama Adı Çok Uzun Bir… Vendor.Long                    1.0                          winget\n";
        let rows = parse_winget_table(out);
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0],
            WingetRow {
                name: "7-Zip 24.08 (x64)".into(),
                id: "7zip.7zip".into(),
                version: "24.08".into()
            }
        );
        assert_eq!(rows[1].id, "Microsoft.VisualStudioCode");
        assert_eq!(rows[2].name, "Nötr Uygulama Adı Çok Uzun Bir…");
    }

    #[test]
    fn parses_choco() {
        let rows = parse_choco("chocolatey|2.3.0\ngit|2.47.0\ngit.install|2.47.0\n");
        assert_eq!(rows, vec![("git".to_string(), "2.47.0".to_string())]);
    }

    #[test]
    fn parses_msix_single_and_array() {
        let one = r#"{"Name":"SpotifyAB.SpotifyMusic","PackageFullName":"SpotifyAB.SpotifyMusic_1.2_x64__zpdnekdrzrea0","Version":"1.2","Publisher":"CN=Spotify AB, O=Spotify AB","InstallLocation":"C:\\Program Files\\WindowsApps\\x","Architecture":9,"SignatureKind":3}"#;
        let apps = parse_msix_json(one);
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].name, "Spotify Music");
        assert_eq!(apps[0].publisher.as_deref(), Some("Spotify AB"));
        assert_eq!(apps[0].arch, Arch::X64);
        assert_eq!(parse_msix_json(&format!("[{one},{one}]")).len(), 2);
    }

    #[test]
    fn package_names_read_well() {
        assert_eq!(
            pretty_package_name("SpotifyAB.SpotifyMusic"),
            "Spotify Music"
        );
        assert_eq!(
            pretty_package_name("Microsoft.WindowsCalculator"),
            "Windows Calculator"
        );
        assert_eq!(
            pretty_package_name("Microsoft.NET.Native.Runtime.2.2"),
            "NET Native Runtime 2.2"
        );
        assert_eq!(pretty_package_name("Clipchamp.Clipchamp"), "Clipchamp");
    }

    #[test]
    fn scoop_reads_manifest() {
        let m = raze_testkit::FakeMachine::new();
        m.file("apps/ripgrep/current/manifest.json", 0);
        std::fs::write(
            m.path("apps/ripgrep/current/manifest.json"),
            r#"{"version":"14.1.0"}"#,
        )
        .unwrap();
        std::fs::write(
            m.path("apps/ripgrep/current/install.json"),
            r#"{"bucket":"main"}"#,
        )
        .unwrap();
        let apps = scoop_from(&m.path("apps"));
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].version.as_deref(), Some("14.1.0"));
        assert_eq!(
            apps[0].source,
            Source::Scoop {
                bucket: "main".into()
            }
        );
    }
}
