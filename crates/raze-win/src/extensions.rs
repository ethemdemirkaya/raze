//! Browser extension manager: list and remove extensions in Chromium browsers and Firefox.
//!
//! Removal happens while the browser is closed: the extension's files are moved into a Raze
//! backup (so it can be undone) and its entry is removed from the profile's preferences.
//! Chromium may say "some settings were reset" once on next start; that is the browser noticing
//! the entry is gone, which is the point. Synced extensions can come back from the browser account.

use std::path::{Path, PathBuf};

use raze_core::leftover::{Leftover, TraceKind};
use serde::{Deserialize, Serialize};

use crate::sys;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extension {
    pub browser: String,
    /// Process name to check before removal, e.g. `chrome.exe`.
    pub process: String,
    pub profile: String,
    pub profile_dir: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub permissions: usize,
    /// Folder (Chromium) or `.xpi` file (Firefox) holding the extension.
    pub path: String,
    pub enabled: bool,
}

const CHROMIUM: &[(&str, &str, &str)] = &[
    ("Chrome", r"Google\Chrome\User Data", "chrome.exe"),
    ("Edge", r"Microsoft\Edge\User Data", "msedge.exe"),
    (
        "Brave",
        r"BraveSoftware\Brave-Browser\User Data",
        "brave.exe",
    ),
    ("Vivaldi", r"Vivaldi\User Data", "vivaldi.exe"),
    ("Chromium", r"Chromium\User Data", "chrome.exe"),
];

fn read_json(p: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Resolve `__MSG_appName__` through `_locales/<locale>/messages.json`.
fn resolve_msg(ext_dir: &Path, manifest: &serde_json::Value, raw: &str) -> String {
    let Some(key) = raw
        .strip_prefix("__MSG_")
        .and_then(|s| s.strip_suffix("__"))
    else {
        return raw.to_string();
    };
    let locale = manifest
        .get("default_locale")
        .and_then(|v| v.as_str())
        .unwrap_or("en");
    for loc in [locale, "en", "en_US"] {
        if let Some(msgs) = read_json(&ext_dir.join("_locales").join(loc).join("messages.json")) {
            if let Some(obj) = msgs.as_object() {
                if let Some((_, v)) = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
                    if let Some(m) = v.get("message").and_then(|m| m.as_str()) {
                        return m.to_string();
                    }
                }
            }
        }
    }
    raw.to_string()
}

fn chromium_profiles(user_data: &Path) -> Vec<(String, PathBuf)> {
    let local_state = read_json(&user_data.join("Local State"));
    std::fs::read_dir(user_data)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let dir = e.file_name().to_string_lossy().to_string();
            if !(dir == "Default" || dir.starts_with("Profile ")) {
                return None;
            }
            let display = local_state
                .as_ref()
                .and_then(|s| {
                    s.pointer(&format!("/profile/info_cache/{dir}/name"))?
                        .as_str()
                        .map(str::to_string)
                })
                .unwrap_or_else(|| dir.clone());
            Some((display, e.path()))
        })
        .collect()
}

/// Every user-installed extension in every Chromium profile and Firefox profile.
pub fn list() -> Vec<Extension> {
    let mut out = Vec::new();
    let Some(local) = sys::env_path("LOCALAPPDATA") else {
        return out;
    };
    for (browser, rel, process) in CHROMIUM {
        for (profile, pdir) in chromium_profiles(&local.join(rel)) {
            let prefs = read_json(&pdir.join("Secure Preferences"))
                .or_else(|| read_json(&pdir.join("Preferences")));
            for e in std::fs::read_dir(pdir.join("Extensions"))
                .into_iter()
                .flatten()
                .flatten()
            {
                let id = e.file_name().to_string_lossy().to_string();
                if id.len() != 32 || id == "Temp" {
                    continue;
                }
                // Newest version folder.
                let Some(ver_dir) = std::fs::read_dir(e.path())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|v| v.path())
                    .filter(|p| p.join("manifest.json").is_file())
                    .max()
                else {
                    continue;
                };
                let Some(m) = read_json(&ver_dir.join("manifest.json")) else {
                    continue;
                };
                let s = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let state = prefs
                    .as_ref()
                    .and_then(|p| p.pointer(&format!("/extensions/settings/{id}")));
                // Skip component/default apps that the browser itself installs.
                let location = state
                    .and_then(|s| s.get("location"))
                    .and_then(|l| l.as_i64())
                    .unwrap_or(1);
                if location == 5 || location == 10 {
                    continue;
                }
                let disabled = state
                    .and_then(|s| s.get("disable_reasons"))
                    .map(|d| {
                        d.as_i64()
                            .map(|n| n != 0)
                            .unwrap_or_else(|| d.as_array().is_some_and(|a| !a.is_empty()))
                    })
                    .unwrap_or(false);
                let permissions = ["permissions", "host_permissions", "optional_permissions"]
                    .iter()
                    .filter_map(|k| m.get(*k)?.as_array().map(|a| a.len()))
                    .sum();
                out.push(Extension {
                    browser: browser.to_string(),
                    process: process.to_string(),
                    profile: profile.clone(),
                    profile_dir: pdir.to_string_lossy().into(),
                    name: resolve_msg(&ver_dir, &m, &s("name")),
                    description: resolve_msg(&ver_dir, &m, &s("description")),
                    version: s("version"),
                    permissions,
                    path: e.path().to_string_lossy().into(),
                    id,
                    enabled: !disabled,
                });
            }
        }
    }
    out.extend(firefox());
    out.sort_by(|a, b| {
        (a.browser.as_str(), a.name.to_lowercase())
            .cmp(&(b.browser.as_str(), b.name.to_lowercase()))
    });
    out
}

fn firefox() -> Vec<Extension> {
    let mut out = Vec::new();
    let Some(roaming) = sys::env_path("APPDATA") else {
        return out;
    };
    for e in std::fs::read_dir(roaming.join(r"Mozilla\Firefox\Profiles"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let pdir = e.path();
        let Some(json) = read_json(&pdir.join("extensions.json")) else {
            continue;
        };
        for a in json
            .get("addons")
            .and_then(|a| a.as_array())
            .into_iter()
            .flatten()
        {
            let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            if s("type") != "extension" || s("location") != "app-profile" {
                continue;
            }
            let name = a
                .pointer("/defaultLocale/name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            out.push(Extension {
                browser: "Firefox".into(),
                process: "firefox.exe".into(),
                profile: e
                    .file_name()
                    .to_string_lossy()
                    .split('.')
                    .next_back()
                    .unwrap_or("")
                    .to_string(),
                profile_dir: pdir.to_string_lossy().into(),
                name: if name.is_empty() { s("id") } else { name },
                description: a
                    .pointer("/defaultLocale/description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                version: s("version"),
                permissions: a
                    .pointer("/userPermissions/permissions")
                    .and_then(|p| p.as_array())
                    .map(|p| p.len())
                    .unwrap_or(0),
                path: s("path"),
                id: s("id"),
                enabled: a.get("active").and_then(|v| v.as_bool()).unwrap_or(true),
            });
        }
    }
    out
}

pub fn browser_running(process: &str) -> bool {
    sys::run_capture(
        "tasklist.exe",
        &["/FI", &format!("IMAGENAME eq {process}"), "/NH"],
    )
    .map(|(_, out)| out.to_lowercase().contains(&process.to_lowercase()))
    .unwrap_or(false)
}

/// Remove the preference entry of a Chromium extension from both preference files.
fn drop_chromium_pref(profile_dir: &Path, id: &str) {
    for file in ["Preferences", "Secure Preferences"] {
        let p = profile_dir.join(file);
        let Some(mut v) = read_json(&p) else { continue };
        let removed = v
            .pointer_mut("/extensions/settings")
            .and_then(|s| s.as_object_mut())
            .and_then(|o| o.remove(id))
            .is_some();
        if removed {
            if let Ok(text) = serde_json::to_string(&v) {
                let _ = std::fs::write(&p, text);
            }
        }
    }
}

/// Remove an extension as a backed-up, undoable Raze operation. Fails while the browser runs.
pub fn remove(ext: &Extension, operation_id: i64) -> Result<crate::quarantine::Manifest, String> {
    if browser_running(&ext.process) {
        return Err(format!("close {} first", ext.browser));
    }
    let kind = if Path::new(&ext.path).is_dir() {
        TraceKind::Folder
    } else {
        TraceKind::File
    };
    let item = Leftover {
        kind,
        path: ext.path.clone(),
        value: None,
        size_bytes: raze_core::scan::size_of(Path::new(&ext.path)),
        confidence: 100,
        reasons: vec![format!("{} extension {}", ext.browser, ext.name)],
        selected: true,
    };
    let m = crate::quarantine::remove(
        &[item],
        operation_id,
        &format!("{}: {}", ext.browser, ext.name),
        crate::quarantine::Disposal::Backup,
    );
    if ext.browser != "Firefox" {
        drop_chromium_pref(Path::new(&ext.profile_dir), &ext.id);
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_localised_names() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("_locales/tr")).unwrap();
        std::fs::write(
            d.path().join("_locales/tr/messages.json"),
            r#"{"AppName":{"message":"Reklam Engelleyici"}}"#,
        )
        .unwrap();
        let m: serde_json::Value = serde_json::json!({"default_locale": "tr"});
        assert_eq!(
            resolve_msg(d.path(), &m, "__MSG_appName__"),
            "Reklam Engelleyici"
        );
        assert_eq!(resolve_msg(d.path(), &m, "Plain"), "Plain");
    }

    #[test]
    fn drops_only_the_target_pref_entry() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("Preferences"),
            r#"{"extensions":{"settings":{"a":{},"b":{}}},"x":1}"#,
        )
        .unwrap();
        drop_chromium_pref(d.path(), "a");
        let v = read_json(&d.path().join("Preferences")).unwrap();
        assert!(v.pointer("/extensions/settings/a").is_none());
        assert!(v.pointer("/extensions/settings/b").is_some());
        assert_eq!(v["x"], 1);
    }

    #[test]
    #[ignore]
    fn lists_real_extensions() {
        for e in list() {
            println!(
                "{} | {} | {} {} | perms {} | {}",
                e.browser, e.profile, e.name, e.version, e.permissions, e.enabled
            );
        }
    }
}
