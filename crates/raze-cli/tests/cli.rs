//! End-to-end checks of the `raze` binary. Read-only commands only: these run on real machines.

use std::process::Command;

fn raze(args: &[&str]) -> (bool, String) {
    let tmp = std::env::temp_dir().join("raze-cli-test-data");
    let out = Command::new(env!("CARGO_BIN_EXE_raze"))
        .args(args)
        // Keep the journal of these tests away from the user's real one.
        .env("LOCALAPPDATA", &tmp)
        .output()
        .expect("run raze");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn version_and_help() {
    let (ok, out) = raze(&["--version"]);
    assert!(ok && out.starts_with("raze "));
    let (ok, out) = raze(&["--help"]);
    assert!(ok && out.contains("remove") && out.contains("trace"));
}

#[test]
fn clean_catalogue_is_json() {
    let (ok, out) = raze(&["clean", "--list", "--json"]);
    assert!(ok);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(v.as_array().unwrap().iter().any(|t| t["id"] == "user-temp"));
}

#[test]
fn list_is_json_array_of_apps() {
    let (ok, out) = raze(&["list", "--no-packages", "--json"]);
    assert!(ok);
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let apps = v.as_array().unwrap();
    assert!(!apps.is_empty());
    assert!(apps
        .iter()
        .all(|a| a["name"].is_string() && a["id"].is_string()));
}

#[test]
fn forced_dry_run_writes_a_report_and_removes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let report = dir.path().join("r.json");
    let (ok, _) = raze(&[
        "force",
        "--name",
        "Raze Nonexistent Test App",
        "--dry-run",
        "--report",
        report.to_str().unwrap(),
    ]);
    assert!(ok);
    let r: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    assert_eq!(r["schema"], "raze.report/1");
    assert_eq!(r["dry_run"], true);
}
