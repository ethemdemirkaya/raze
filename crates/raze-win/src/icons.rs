//! App icons for the UI, as `data:` URLs, cached on disk.
//!
//! Win32 apps: the `DisplayIcon` file (or the app's main executable); `.ico`/`.png` are read
//! directly, executables go through one batched PowerShell call to `ExtractAssociatedIcon`.
//! MSIX apps: the `<Logo>` image from the package manifest, picking the best scale variant.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use raze_core::model::{InstalledApp, Source};
use raze_core::text::{base_name, squash};
use sha2::{Digest, Sha256};

use crate::sys;

fn cache_dir() -> PathBuf {
    sys::data_dir().join("icons")
}

fn cache_key(path: &Path) -> String {
    let meta = std::fs::metadata(path).ok();
    let stamp = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(path.to_string_lossy().to_lowercase().as_bytes());
    h.update(stamp.to_le_bytes());
    h.finalize()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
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

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", b64(bytes))
}

/// The file that best represents an app's icon.
pub fn icon_source(app: &InstalledApp) -> Option<PathBuf> {
    if let Source::Msix { .. } = app.source {
        return msix_logo(app.install_location.as_deref()?);
    }
    if let Some(p) = app.icon_path.as_deref() {
        let p = PathBuf::from(sys::expand_env(p.trim().trim_matches('"')));
        if p.is_file() {
            return Some(p);
        }
    }
    // Fall back to an executable in the install folder named like the app.
    let loc = PathBuf::from(app.install_location.as_deref()?.trim_matches('"'));
    let want = squash(&base_name(&app.name));
    let mut exes: Vec<PathBuf> = std::fs::read_dir(&loc)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
        .filter(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            !stem.contains("unins") && !stem.contains("update") && !stem.contains("crash")
        })
        .collect();
    exes.sort_by_key(|p| {
        let s = squash(&p.file_stem().unwrap_or_default().to_string_lossy());
        (!(want.contains(&s) || s.contains(&want)), s.len())
    });
    exes.into_iter().next()
}

fn msix_logo(install_location: &str) -> Option<PathBuf> {
    let rel = crate::adapters::manifest_value(install_location, "Logo")?;
    let full = Path::new(install_location).join(rel.replace('/', "\\"));
    if full.is_file() {
        return Some(full);
    }
    // Packages ship scale/targetsize variants: Logo.scale-200.png, Logo.targetsize-48.png ...
    let dir = full.parent()?;
    let stem = full.file_stem()?.to_string_lossy().to_lowercase();
    let mut variants: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with(&format!("{stem}.")) || !name.ends_with(".png") {
                return None;
            }
            // Prefer ~64 px: targetsize-48/64 or scale-200.
            let score = if name.contains("targetsize-64") || name.contains("scale-200") {
                0
            } else if name.contains("targetsize-48") || name.contains("scale-150") {
                1
            } else if name.contains("contrast") {
                9
            } else {
                5
            };
            Some((score, e.path()))
        })
        .collect();
    variants.sort();
    variants.into_iter().next().map(|(_, p)| p)
}

/// Icons for many apps at once: `app id -> data URL`. Apps without a usable icon are omitted.
pub fn icons(apps: &[InstalledApp]) -> HashMap<String, String> {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut out = HashMap::new();
    let mut to_extract: Vec<(String, PathBuf, PathBuf)> = Vec::new(); // (app id, source, cache file)

    for app in apps {
        let Some(src) = icon_source(app) else {
            continue;
        };
        let ext = src
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "png" | "ico" => {
                if let Ok(bytes) = std::fs::read(&src) {
                    if bytes.len() < 512 * 1024 {
                        let mime = if ext == "png" {
                            "image/png"
                        } else {
                            "image/x-icon"
                        };
                        out.insert(app.id.clone(), data_url(mime, &bytes));
                    }
                }
            }
            "exe" | "dll" => {
                let cached = dir.join(format!("{}.png", cache_key(&src)));
                if let Ok(bytes) = std::fs::read(&cached) {
                    out.insert(app.id.clone(), data_url("image/png", &bytes));
                } else {
                    to_extract.push((app.id.clone(), src, cached));
                }
            }
            _ => {}
        }
    }

    if !to_extract.is_empty() {
        extract_batch(&to_extract);
        for (id, _, cached) in &to_extract {
            if let Ok(bytes) = std::fs::read(cached) {
                out.insert(id.clone(), data_url("image/png", &bytes));
            }
        }
    }
    out
}

/// One PowerShell process extracts every pending executable icon into the cache folder.
fn extract_batch(items: &[(String, PathBuf, PathBuf)]) {
    let list = std::env::temp_dir().join(format!("raze-icons-{}.txt", std::process::id()));
    let body: String = items
        .iter()
        .map(|(_, src, dst)| format!("{}\t{}\n", src.display(), dst.display()))
        .collect();
    if std::fs::write(&list, body).is_err() {
        return;
    }
    let script = format!(
        "Add-Type -AssemblyName System.Drawing; \
         Get-Content -LiteralPath '{}' -Encoding UTF8 | ForEach-Object {{ \
           $p = $_ -split \"`t\"; \
           try {{ $i = [System.Drawing.Icon]::ExtractAssociatedIcon($p[0]); \
                 if ($i) {{ $b = $i.ToBitmap(); $b.Save($p[1], [System.Drawing.Imaging.ImageFormat]::Png); $b.Dispose(); $i.Dispose() }} }} catch {{}} }}",
        list.display().to_string().replace('\'', "''")
    );
    let _ = sys::powershell(&script);
    let _ = std::fs::remove_file(list);
}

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
        let t = std::time::Instant::now();
        let again = super::icons(&apps);
        println!("cached: {} in {:?}", again.len(), t.elapsed());
    }
}
