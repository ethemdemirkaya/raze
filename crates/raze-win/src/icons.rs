//! App icons for the UI, as `data:` URLs, cached on disk.
//!
//! Every app gets an ordered list of candidate icon sources; the first one that yields an image
//! wins. Desktop apps: `DisplayIcon` (with its index), the MSI product icon, a matching Start menu
//! shortcut, executables in the install folder, the uninstaller itself. Store apps: the manifest's
//! `Square44x44Logo` / `Logo`, choosing the best scale variant. Extraction of `.exe`/`.dll`/`.ico`/
//! `.lnk` sources happens in one batched PowerShell call (`SHDefExtractIcon` at 48 px).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use raze_core::model::{InstalledApp, Source};
use raze_core::text::{base_name, squash, token_overlap, tokens};
use sha2::{Digest, Sha256};

use crate::{reg, sys};

fn cache_dir() -> PathBuf {
    sys::data_dir().join("icons")
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn png_url(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", b64(bytes))
}

/// One place an icon might come from: a file and, for `.exe`/`.dll`, a resource index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub path: PathBuf,
    pub index: i32,
}

/// `"C:\x\app.exe,-101"` -> (`C:\x\app.exe`, -101). `None` if the file does not exist.
fn parse_icon_location(raw: &str) -> Option<Candidate> {
    let raw = sys::expand_env(raw.trim());
    let raw = raw.trim_matches('"');
    let (path, index) = match raw.rsplit_once(',') {
        Some((p, i)) if i.trim().parse::<i32>().is_ok() => {
            (p.trim().trim_matches('"'), i.trim().parse().unwrap_or(0))
        }
        _ => (raw, 0),
    };
    let p = PathBuf::from(path);
    p.is_file().then_some(Candidate { path: p, index })
}

fn usable_exe(p: &Path) -> bool {
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    ![
        "crash",
        "helper",
        "update",
        "unins",
        "setup",
        "installer",
        "elevate",
        "notif",
        "report",
    ]
    .iter()
    .any(|w| stem.contains(w))
}

/// `{12345678-ABCD-...}` -> the "packed" form MSI uses in the registry.
pub fn pack_guid(guid: &str) -> Option<String> {
    let g: String = guid
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>()
        .to_uppercase();
    if g.len() != 32 {
        return None;
    }
    let rev = |s: &str| s.chars().rev().collect::<String>();
    let swap_pairs = |s: &str| {
        s.as_bytes()
            .chunks(2)
            .map(|c| format!("{}{}", c[1] as char, c[0] as char))
            .collect::<String>()
    };
    Some(format!(
        "{}{}{}{}{}",
        rev(&g[0..8]),
        rev(&g[8..12]),
        rev(&g[12..16]),
        swap_pairs(&g[16..20]),
        swap_pairs(&g[20..32])
    ))
}

/// MSI products keep their icon under `Installer\Products\<packed GUID>\ProductIcon`.
fn msi_product_icon(app: &InstalledApp) -> Option<Candidate> {
    let cmd = app.uninstall_command.as_deref()?;
    let code = crate::uninstall::msi_product_code(cmd)?;
    let packed = pack_guid(&code)?;
    for base in [
        r"HKLM\SOFTWARE\Classes\Installer\Products",
        r"HKCU\Software\Microsoft\Installer\Products",
    ] {
        if let Ok(k) = reg::open(&format!(r"{base}\{packed}")) {
            if let Some(c) = reg::string(&k, "ProductIcon").and_then(|s| parse_icon_location(&s)) {
                return Some(c);
            }
        }
    }
    // Some MSIs cache their icon only as a file in a folder named after the product code.
    let dir = PathBuf::from(sys::env("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("Installer")
        .join(&code);
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ico") || e.eq_ignore_ascii_case("exe"))
        })
        .map(|path| Candidate { path, index: 0 })
}

type Link = (Vec<String>, String, PathBuf);

/// Start menu shortcuts (`.lnk`) of the current user and all users.
fn shortcuts() -> Vec<Link> {
    let mut roots = Vec::new();
    if let Some(a) = sys::env_path("APPDATA") {
        roots.push(a.join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(p) = sys::env_path("ProgramData") {
        roots.push(p.join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let mut out = Vec::new();
    for r in roots {
        for e in walkdir::WalkDir::new(r).max_depth(3).into_iter().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                let stem = p
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let low = stem.to_lowercase();
                if [
                    "uninstall",
                    "kaldır",
                    "readme",
                    "help",
                    "documentation",
                    "license",
                ]
                .iter()
                .any(|w| low.contains(w))
                {
                    continue;
                }
                out.push((tokens(&stem), squash(&stem), p.to_path_buf()));
            }
        }
    }
    out
}

fn best_shortcut(app: &InstalledApp, links: &[Link]) -> Option<Candidate> {
    let base = base_name(&app.name);
    let want_sq = squash(&base);
    let want_tok = tokens(&base);
    if want_sq.len() < 2 {
        return None;
    }
    links
        .iter()
        .filter_map(|(tok, sq, p)| {
            let score: f32 = if *sq == want_sq {
                3.0
            } else if want_sq.len() >= 4
                && sq.len() >= 4
                && (sq.starts_with(&want_sq) || want_sq.starts_with(sq.as_str()))
            {
                2.0
            } else if !want_tok.is_empty() && token_overlap(&want_tok, tok) >= 0.999 {
                1.5
            } else {
                0.0
            };
            (score > 0.0).then_some((score, p))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| Candidate {
            path: p.clone(),
            index: 0,
        })
}

fn folder_exes(loc: &Path, app: &InstalledApp) -> Vec<Candidate> {
    let want = squash(&base_name(&app.name));
    let mut exes: Vec<PathBuf> = walkdir::WalkDir::new(loc)
        .max_depth(3)
        .into_iter()
        .flatten()
        .map(|e| e.into_path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) && usable_exe(p))
        .take(300)
        .collect();
    exes.sort_by_key(|p| {
        let s = squash(&p.file_stem().unwrap_or_default().to_string_lossy());
        let named = s.len() >= 3 && (want.contains(&s) || s.contains(&want));
        (!named, p.components().count(), s.len())
    });
    exes.into_iter()
        .take(3)
        .map(|path| Candidate { path, index: 0 })
        .collect()
}

/// Ordered icon candidates for a desktop app.
pub fn candidates(app: &InstalledApp, links: &[Link]) -> Vec<Candidate> {
    let mut v = Vec::new();
    if let Some(c) = app.icon_path.as_deref().and_then(parse_icon_location) {
        v.push(c);
    }
    if let Some(c) = msi_product_icon(app) {
        v.push(c);
    }
    if let Some(c) = best_shortcut(app, links) {
        v.push(c);
    }
    let loc = app
        .install_location
        .as_deref()
        .map(|l| PathBuf::from(l.trim_matches('"')))
        .filter(|p| p.is_dir() && p.components().count() > 2);
    if let Some(loc) = loc {
        v.extend(folder_exes(&loc, app));
    }
    // Last resort: the vendor's own uninstaller usually carries the product icon.
    if let Some(cmd) = app
        .uninstall_command
        .as_deref()
        .and_then(crate::uninstall::split_command)
    {
        let p = PathBuf::from(&cmd.program);
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if p.is_file()
            && ![
                "msiexec.exe",
                "rundll32.exe",
                "cmd.exe",
                "powershell.exe",
                "winget.exe",
            ]
            .contains(&name.as_str())
        {
            v.push(Candidate { path: p, index: 0 });
        }
    }
    // Guaranteed fallback, the same one Windows' own "Programs and Features" uses: the Windows
    // Installer icon for MSI packages, the standard application icon for everything else.
    let sys32 = PathBuf::from(sys::env("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("System32");
    if app.is_msi() {
        v.push(Candidate {
            path: sys32.join("msiexec.exe"),
            index: 0,
        });
    }
    v.push(Candidate {
        path: sys32.join("imageres.dll"),
        index: -15,
    });
    let mut seen = std::collections::HashSet::new();
    v.retain(|c| seen.insert((c.path.to_string_lossy().to_lowercase(), c.index)));
    v
}

/// Store apps: the tile logo from the manifest, best variant first.
fn msix_logo(install_location: &str) -> Option<PathBuf> {
    let manifest =
        std::fs::read_to_string(Path::new(install_location).join("AppxManifest.xml")).ok()?;
    let mut rels = Vec::new();
    for attr in ["Square44x44Logo=\"", "Square150x150Logo=\""] {
        if let Some(i) = manifest.find(attr) {
            let rest = &manifest[i + attr.len()..];
            if let Some(end) = rest.find('"') {
                rels.push(rest[..end].to_string());
            }
        }
    }
    if let Some(l) = crate::adapters::manifest_value(install_location, "Logo") {
        rels.push(l);
    }
    rels.into_iter()
        .find_map(|rel| resolve_variant(&Path::new(install_location).join(rel.replace('/', "\\"))))
        .or_else(|| any_package_logo(Path::new(install_location)))
}

/// Packages whose manifest points at a resource: take the best logo-looking PNG in the package.
fn any_package_logo(root: &Path) -> Option<PathBuf> {
    walkdir::WalkDir::new(root)
        .max_depth(4)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if !name.ends_with(".png")
                || name.contains("contrast-")
                || name.contains("splash")
                || name.contains("wide")
            {
                return None;
            }
            let score = if name.contains("44x44") && name.contains("targetsize-48") {
                0
            } else if name.contains("44x44") || name.contains("applist") {
                1
            } else if name.contains("storelogo") || name.contains("square150") {
                2
            } else if name.contains("logo") || name.contains("icon") {
                3
            } else {
                return None;
            };
            Some((score, e.into_path()))
        })
        .min_by_key(|(s, p)| (*s, p.as_os_str().len()))
        .map(|(_, p)| p)
}

fn resolve_variant(full: &Path) -> Option<PathBuf> {
    if full.is_file() {
        return Some(full.to_path_buf());
    }
    // Packages ship variants: Logo.scale-200.png, Logo.targetsize-48_altform-unplated.png ...
    let dir = full.parent()?;
    let stem = full.file_stem()?.to_string_lossy().to_lowercase();
    let mut variants: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with(&format!("{stem}."))
                || !name.ends_with(".png")
                || name.contains("contrast-")
            {
                return None;
            }
            let score = if name.contains("targetsize-48_altform-unplated")
                || name.contains("targetsize-64_altform-unplated")
            {
                0
            } else if name.contains("targetsize-48") || name.contains("targetsize-64") {
                1
            } else if name.contains("scale-200") {
                2
            } else if name.contains("scale-150") || name.contains("scale-100") {
                3
            } else {
                5
            };
            Some((score, e.path()))
        })
        .collect();
    variants.sort();
    variants.into_iter().next().map(|(_, p)| p)
}

/// Cache key from what identifies an install: id, version, declared icon and folder. Computing
/// candidates walks folders, so the key must not depend on them.
fn cache_key(app: &InstalledApp) -> String {
    let mut h = Sha256::new();
    h.update(b"v4");
    for part in [
        Some(app.id.as_str()),
        app.version.as_deref(),
        app.icon_path.as_deref(),
        app.install_location.as_deref(),
        app.install_date.as_deref(),
    ] {
        h.update(part.unwrap_or("").as_bytes());
        h.update([0]);
    }
    h.finalize()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Icons for many apps at once: `app id -> data URL`.
pub fn icons(apps: &[InstalledApp]) -> HashMap<String, String> {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let links_cell = std::cell::OnceCell::new();
    let mut out = HashMap::new();
    let mut pending: Vec<(String, Vec<Candidate>, PathBuf)> = Vec::new();

    for app in apps {
        let cached = dir.join(format!("{}.png", cache_key(app)));
        if let Ok(bytes) = std::fs::read(&cached) {
            out.insert(app.id.clone(), png_url(&bytes));
            continue;
        }
        if let Source::Msix { .. } = app.source {
            let logo = app.install_location.as_deref().and_then(msix_logo);
            if let Some(bytes) = logo.and_then(|p| std::fs::read(p).ok()) {
                let _ = std::fs::write(&cached, &bytes);
                out.insert(app.id.clone(), png_url(&bytes));
                continue;
            }
        }
        let cands = candidates(app, links_cell.get_or_init(shortcuts));
        if !cands.is_empty() {
            pending.push((app.id.clone(), cands, cached));
        }
    }

    if !pending.is_empty() {
        extract_batch(&pending);
        for (id, _, cached) in &pending {
            if let Ok(bytes) = std::fs::read(cached) {
                out.insert(id.clone(), png_url(&bytes));
            }
        }
    }
    out
}

/// One PowerShell process tries each app's candidates in order and writes the first icon it can
/// render as a 48 px PNG. Input lines: `dst<TAB>path|index<TAB>path|index...`
fn extract_batch(items: &[(String, Vec<Candidate>, PathBuf)]) {
    let list = std::env::temp_dir().join(format!("raze-icons-{}.txt", std::process::id()));
    let body: String = items
        .iter()
        .map(|(_, cands, dst)| {
            let c: Vec<String> = cands
                .iter()
                .map(|c| format!("{}|{}", c.path.display(), c.index))
                .collect();
            format!("{}\t{}\n", dst.display(), c.join("\t"))
        })
        .collect();
    if std::fs::write(&list, body).is_err() {
        return;
    }
    let script = EXTRACT_PS.replace("{LIST}", &list.display().to_string().replace('\'', "''"));
    let _ = sys::powershell(&script);
    let _ = std::fs::remove_file(list);
}

const EXTRACT_PS: &str = r#"
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace Raze -Name Ico -MemberDefinition '
[DllImport("shell32.dll", CharSet=CharSet.Unicode)] public static extern int SHDefExtractIcon(string f, int i, uint fl, out IntPtr l, out IntPtr s, uint size);
[DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr h);'
$sh = New-Object -ComObject WScript.Shell
function Save-Bitmap($b, $dst) { $b.Save($dst, [System.Drawing.Imaging.ImageFormat]::Png); $b.Dispose(); return $true }
function Try-Icon($path, $idx, $dst, $depth) {
  if ($depth -gt 3 -or -not $path -or -not (Test-Path -LiteralPath $path)) { return $false }
  $ext = [IO.Path]::GetExtension($path).ToLower()
  if ($ext -eq '.lnk') {
    $s = $sh.CreateShortcut($path)
    if ($s.IconLocation -and $s.IconLocation -notmatch '^\s*,') {
      $parts = $s.IconLocation -split ',', 2
      $p = [Environment]::ExpandEnvironmentVariables($parts[0]); $i = 0
      if ($parts.Length -gt 1) { [int]::TryParse($parts[1], [ref]$i) | Out-Null }
      if (Try-Icon $p $i $dst ($depth + 1)) { return $true }
    }
    return (Try-Icon $s.TargetPath 0 $dst ($depth + 1))
  }
  if ($ext -eq '.ico') {
    try { $ic = New-Object System.Drawing.Icon($path, 48, 48); return (Save-Bitmap $ic.ToBitmap() $dst) } catch { return $false }
  }
  if ($ext -eq '.png') {
    try { $img = [System.Drawing.Image]::FromFile($path); $b = New-Object System.Drawing.Bitmap($img, 48, 48); $img.Dispose(); return (Save-Bitmap $b $dst) } catch { return $false }
  }
  $l = [IntPtr]::Zero; $s2 = [IntPtr]::Zero
  if ([Raze.Ico]::SHDefExtractIcon($path, $idx, 0, [ref]$l, [ref]$s2, 48) -eq 0 -and $l -ne [IntPtr]::Zero) {
    if ($s2 -ne [IntPtr]::Zero) { [Raze.Ico]::DestroyIcon($s2) | Out-Null }
    $ic = [System.Drawing.Icon]::FromHandle($l); $ok = Save-Bitmap $ic.ToBitmap() $dst; [Raze.Ico]::DestroyIcon($l) | Out-Null
    return $ok
  }
  try { $ic = [System.Drawing.Icon]::ExtractAssociatedIcon($path); if ($ic) { return (Save-Bitmap $ic.ToBitmap() $dst) } } catch {}
  return $false
}
Get-Content -LiteralPath '{LIST}' -Encoding UTF8 | ForEach-Object {
  $parts = $_ -split "`t"; $dst = $parts[0]
  for ($k = 1; $k -lt $parts.Length; $k++) {
    $pi = $parts[$k] -split '\|', 2; $i = 0; [int]::TryParse($pi[1], [ref]$i) | Out-Null
    try { if (Try-Icon $pi[0] $i $dst 0) { break } } catch {}
  }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_reference() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn packs_msi_guids_like_windows_installer() {
        assert_eq!(
            pack_guid("{12345678-90AB-CDEF-1234-567890ABCDEF}").as_deref(),
            Some("87654321BA09FEDC2143658709BADCFE")
        );
    }

    #[test]
    fn parses_icon_locations_with_index() {
        let exe = std::env::current_exe().unwrap();
        let c = parse_icon_location(&format!("\"{}\",-3", exe.display())).unwrap();
        assert_eq!(c.index, -3);
        assert_eq!(c.path, exe);
        assert!(parse_icon_location(r"C:\does\not\exist.exe,0").is_none());
    }
}

#[cfg(test)]
mod real_machine {
    /// `cargo test -p raze-win icons_for_installed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn icons_for_installed_apps() {
        let apps = crate::apps::list(crate::apps::ListOptions::default());
        let t = std::time::Instant::now();
        let icons = super::icons(&apps);
        println!(
            "{} of {} apps have icons, {:?}",
            icons.len(),
            apps.len(),
            t.elapsed()
        );
        for a in apps.iter().filter(|a| !icons.contains_key(&a.id)) {
            println!(
                "MISSING {} | icon={:?} | loc={:?} | un={:?}",
                a.name, a.icon_path, a.install_location, a.uninstall_command
            );
        }
        let t = std::time::Instant::now();
        let again = super::icons(&apps);
        println!("cached: {} in {:?}", again.len(), t.elapsed());
    }
}
