//! Tauri bridge: thin, typed commands over `raze-win`. All work runs off the UI thread.

use std::sync::Mutex;
use std::time::Duration;

use raze_core::journal::{Operation, SpaceStats, TraceSummary};
use raze_core::leftover::Leftover;
use raze_core::model::{Depth, InstalledApp};
use raze_core::report::Report;
use raze_core::shred::Method;
use raze_core::snapshot::{Change, Snapshot};
use raze_win::apps::{self, ListOptions};
use raze_win::quarantine::{self, Disposal};
use raze_win::{cleaners, leftovers, ops, startup, sys, trace, uninstall};
use serde::{Deserialize, Serialize};

#[derive(Default)]
struct State {
    apps: Mutex<Vec<InstalledApp>>,
    /// Pending install trace: (trace id, before-snapshot).
    trace: Mutex<Option<(i64, Snapshot)>>,
}

type Res<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

fn find(state: &State, id: &str) -> Res<(InstalledApp, Vec<InstalledApp>)> {
    let apps = state.apps.lock().map_err(err)?.clone();
    let app = apps
        .iter()
        .find(|a| a.id == id)
        .cloned()
        .ok_or_else(|| format!("unknown app {id}"))?;
    Ok((app, apps))
}

#[derive(Serialize)]
struct Env {
    elevated: bool,
    portable: bool,
    data_dir: String,
    version: &'static str,
}

#[tauri::command]
fn environment() -> Env {
    Env {
        elevated: sys::is_elevated(),
        portable: sys::is_portable(),
        data_dir: sys::data_dir().to_string_lossy().into(),
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[tauri::command]
fn relaunch_elevated(app: tauri::AppHandle) -> Res<()> {
    sys::relaunch_elevated("").map_err(err)?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn list_apps(
    state: tauri::State<'_, State>,
    include_packages: bool,
    include_system: bool,
) -> Res<Vec<InstalledApp>> {
    let apps = blocking(move || {
        Ok(apps::list(ListOptions {
            include_system,
            include_packages,
        }))
    })
    .await?;
    *state.apps.lock().map_err(err)? = apps.clone();
    Ok(apps)
}

/// Icons for every listed app, as data URLs keyed by app id.
#[tauri::command]
async fn app_icons(
    state: tauri::State<'_, State>,
) -> Res<std::collections::HashMap<String, String>> {
    let apps = state.apps.lock().map_err(err)?.clone();
    blocking(move || Ok(raze_win::icons::icons(&apps))).await
}

#[tauri::command]
async fn scan_leftovers(
    state: tauri::State<'_, State>,
    id: String,
    depth: Depth,
    all_users: bool,
) -> Res<Vec<Leftover>> {
    let (app, apps) = find(&state, &id)?;
    blocking(move || Ok(leftovers::scan(&app, &apps, depth, all_users))).await
}

#[tauri::command]
async fn scan_forced(
    state: tauri::State<'_, State>,
    name: String,
    folder: Option<String>,
    publisher: Option<String>,
    depth: Depth,
) -> Res<(InstalledApp, Vec<Leftover>)> {
    let apps = state.apps.lock().map_err(err)?.clone();
    blocking(move || {
        let app = leftovers::synthetic_app(
            &name,
            folder.as_deref().filter(|s| !s.is_empty()),
            publisher.as_deref().filter(|s| !s.is_empty()),
        );
        let items = leftovers::scan(&app, &apps, depth, false);
        Ok((app, items))
    })
    .await
}

#[derive(Serialize)]
struct Plan {
    command: Option<String>,
    quiet_supported: bool,
}

#[tauri::command]
fn uninstall_plan(state: tauri::State<'_, State>, id: String) -> Res<Plan> {
    let (app, _) = find(&state, &id)?;
    let interactive = uninstall::plan(&app, uninstall::Mode::Interactive);
    let quiet = uninstall::plan(&app, uninstall::Mode::Quiet);
    Ok(Plan {
        quiet_supported: quiet
            .as_ref()
            .map(|q| Some(q) != interactive.as_ref())
            .unwrap_or(false),
        command: interactive.map(|c| c.to_string()),
    })
}

#[tauri::command]
async fn run_uninstaller(
    state: tauri::State<'_, State>,
    id: String,
    quiet: bool,
) -> Res<uninstall::Outcome> {
    let (app, _) = find(&state, &id)?;
    let mode = if quiet {
        uninstall::Mode::Quiet
    } else {
        uninstall::Mode::Interactive
    };
    blocking(move || uninstall::run(&app, mode, Duration::from_secs(180)).map_err(err)).await
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case", tag = "kind")]
enum DisposalArg {
    Backup,
    Delete,
    Shred { method: Method },
}

#[derive(Serialize)]
struct RemovalResult {
    operation_id: i64,
    report: Report,
    restore_point: Option<String>,
}

#[tauri::command]
async fn remove_leftovers(
    state: tauri::State<'_, State>,
    app: InstalledApp,
    items: Vec<Leftover>,
    depth: Depth,
    dry_run: bool,
    disposal: DisposalArg,
    kind: Option<String>,
) -> Res<RemovalResult> {
    let _ = &state;
    blocking(move || {
        let j = ops::open_journal().map_err(err)?;
        let disposal = match disposal {
            DisposalArg::Backup => Disposal::Backup,
            DisposalArg::Delete => Disposal::Delete,
            DisposalArg::Shred { method } => Disposal::Shred(method),
        };
        let r = ops::remove_leftovers(
            &j,
            kind.as_deref().unwrap_or("uninstall"),
            &app,
            &items,
            depth,
            &ops::RemoveOptions {
                disposal,
                dry_run,
                restore_point: sys::is_elevated(),
            },
        )
        .map_err(err)?;
        Ok(RemovalResult {
            operation_id: r.operation_id,
            report: r.report,
            restore_point: r.restore_point.map(|x| match x {
                Ok(()) => "created".into(),
                Err(e) => e,
            }),
        })
    })
    .await
}

#[tauri::command]
async fn hunt(state: tauri::State<'_, State>, path: String) -> Res<Option<InstalledApp>> {
    let apps = state.apps.lock().map_err(err)?.clone();
    blocking(move || Ok(apps::owner_of(&apps, std::path::Path::new(&path)).cloned())).await
}

// ---- cleaner ---------------------------------------------------------------------------------

#[derive(Serialize)]
struct TargetSummary {
    target: cleaners::Target,
    items: usize,
    bytes: u64,
}

#[tauri::command]
async fn clean_scan() -> Res<Vec<TargetSummary>> {
    blocking(|| {
        let ids: Vec<&str> = cleaners::TARGETS.iter().map(|t| t.id).collect();
        let plan = cleaners::plan(&ids);
        Ok(cleaners::TARGETS
            .iter()
            .map(|t| {
                let mine: Vec<_> = plan.iter().filter(|p| p.target == t.id).collect();
                TargetSummary {
                    target: t.clone(),
                    items: mine.len(),
                    bytes: mine.iter().map(|p| p.size_bytes).sum(),
                }
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
struct CleanResult {
    operation_id: i64,
    removed: u64,
    bytes: u64,
    failed: usize,
}

#[tauri::command]
async fn clean_run(ids: Vec<String>) -> Res<CleanResult> {
    blocking(move || {
        let j = ops::open_journal().map_err(err)?;
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let (op, _, res) = ops::clean(&j, &refs, false).map_err(err)?;
        let res = res.ok_or("clean did not run")?;
        Ok(CleanResult {
            operation_id: op,
            removed: res.removed,
            bytes: res.bytes,
            failed: res.failed.len(),
        })
    })
    .await
}

#[tauri::command]
async fn wipe_free_space(volume: String) -> Res<String> {
    blocking(move || cleaners::wipe_free_space(&volume).map_err(err)).await
}

// ---- startup ---------------------------------------------------------------------------------

#[tauri::command]
async fn startup_list() -> Res<Vec<startup::Autorun>> {
    blocking(|| Ok(startup::list())).await
}

#[tauri::command]
async fn startup_set(entry: raze_core::startup::StartupEntry, enabled: bool) -> Res<()> {
    blocking(move || startup::set_enabled(&entry, enabled).map_err(err)).await
}

// ---- journal, backups, stats -----------------------------------------------------------------

#[tauri::command]
async fn operations(limit: usize) -> Res<Vec<Operation>> {
    blocking(move || {
        ops::open_journal()
            .and_then(|j| j.recent_operations(limit))
            .map_err(err)
    })
    .await
}

#[tauri::command]
async fn operation_report(id: i64) -> Res<Option<Report>> {
    blocking(move || {
        let raw = ops::open_journal()
            .and_then(|j| j.operation_report(id))
            .map_err(err)?;
        raw.map(|r| serde_json::from_str(&r).map_err(err))
            .transpose()
    })
    .await
}

#[tauri::command]
async fn export_report(id: i64, path: String) -> Res<()> {
    blocking(move || {
        let raw = ops::open_journal()
            .and_then(|j| j.operation_report(id))
            .map_err(err)?
            .ok_or("no report")?;
        let r: Report = serde_json::from_str(&raw).map_err(err)?;
        let html = path.to_lowercase().ends_with(".html") || path.to_lowercase().ends_with(".htm");
        std::fs::write(&path, if html { r.to_html() } else { r.to_json() }).map_err(err)
    })
    .await
}

#[tauri::command]
async fn space_stats() -> Res<SpaceStats> {
    blocking(|| {
        ops::open_journal()
            .and_then(|j| j.space_stats())
            .map_err(err)
    })
    .await
}

#[derive(Serialize)]
struct Backup {
    operation_id: i64,
    label: String,
    entries: usize,
    bytes: u64,
    undone: bool,
}

#[tauri::command]
async fn backups() -> Res<Vec<Backup>> {
    blocking(|| {
        Ok(quarantine::list_backups()
            .into_iter()
            .map(|(operation_id, label, entries, bytes, undone)| Backup {
                operation_id,
                label,
                entries,
                bytes,
                undone,
            })
            .collect())
    })
    .await
}

#[tauri::command]
async fn undo(id: i64) -> Res<(usize, Vec<String>)> {
    blocking(move || {
        let j = ops::open_journal().map_err(err)?;
        ops::undo(&j, id)
    })
    .await
}

#[tauri::command]
async fn purge_backup(id: i64) -> Res<()> {
    blocking(move || quarantine::purge(id).map_err(err)).await
}

// ---- install tracing ---------------------------------------------------------------------------

#[tauri::command]
async fn trace_begin(
    state: tauri::State<'_, State>,
    label: String,
    installer: Option<String>,
) -> Res<i64> {
    let (id, snap) = blocking(move || {
        let j = ops::open_journal().map_err(err)?;
        let snap = trace::capture(&trace::Scope::default());
        let id = j
            .begin_trace(&label, installer.as_deref(), None)
            .map_err(err)?;
        if let Some(path) = installer {
            std::process::Command::new(&path)
                .spawn()
                .map_err(|e| format!("could not start {path}: {e}"))?;
        }
        Ok((id, snap))
    })
    .await?;
    *state.trace.lock().map_err(err)? = Some((id, snap));
    Ok(id)
}

#[tauri::command]
async fn trace_finish(state: tauri::State<'_, State>) -> Res<(i64, Vec<Change>)> {
    let pending = state
        .trace
        .lock()
        .map_err(err)?
        .take()
        .ok_or("no trace in progress")?;
    blocking(move || {
        let (id, before) = pending;
        let delta = trace::diff_against(&before, &trace::Scope::default());
        let mut j = ops::open_journal().map_err(err)?;
        j.record_changes(id, &delta.changes).map_err(err)?;
        j.finish_trace(id).map_err(err)?;
        let roots = delta.roots().into_iter().cloned().collect();
        Ok((id, roots))
    })
    .await
}

#[tauri::command]
fn trace_pending(state: tauri::State<'_, State>) -> Res<Option<i64>> {
    Ok(state.trace.lock().map_err(err)?.as_ref().map(|(id, _)| *id))
}

#[tauri::command]
async fn traces() -> Res<Vec<TraceSummary>> {
    blocking(|| ops::open_journal().and_then(|j| j.traces()).map_err(err)).await
}

#[tauri::command]
async fn rollback_items(trace_id: i64, to_seq: Option<i64>) -> Res<Vec<Leftover>> {
    blocking(move || {
        ops::open_journal()
            .and_then(|j| ops::rollback_items(&j, trace_id, to_seq))
            .map_err(err)
    })
    .await
}

// ---- tools -------------------------------------------------------------------------------------

#[tauri::command]
async fn shred_paths(paths: Vec<String>, method: Method) -> Res<u64> {
    blocking(move || {
        let mut files = 0;
        for p in &paths {
            let path = std::path::Path::new(p);
            if raze_core::leftover::is_protected(raze_core::leftover::TraceKind::Folder, p) {
                return Err(format!("refusing to shred protected location {p}"));
            }
            if path.is_dir() {
                files += raze_core::shred::shred_tree(path, method).map_err(err)?.0;
            } else {
                raze_core::shred::shred_file(path, method).map_err(err)?;
                files += 1;
            }
        }
        Ok(files)
    })
    .await
}

#[tauri::command]
async fn find_duplicates(dirs: Vec<String>) -> Res<Vec<raze_core::dedupe::DuplicateGroup>> {
    blocking(move || {
        let dirs: Vec<std::path::PathBuf> = dirs.into_iter().map(Into::into).collect();
        raze_core::dedupe::find_duplicates(&dirs, 4096).map_err(err)
    })
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(State::default())
        .invoke_handler(tauri::generate_handler![
            environment,
            relaunch_elevated,
            list_apps,
            app_icons,
            scan_leftovers,
            scan_forced,
            uninstall_plan,
            run_uninstaller,
            remove_leftovers,
            hunt,
            clean_scan,
            clean_run,
            wipe_free_space,
            startup_list,
            startup_set,
            operations,
            operation_report,
            export_report,
            space_stats,
            backups,
            undo,
            purge_backup,
            trace_begin,
            trace_finish,
            trace_pending,
            traces,
            rollback_items,
            shred_paths,
            find_duplicates,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Raze");
}
