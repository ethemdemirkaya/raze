//! Tauri bridge: thin, typed commands over `raze-win`. All work runs off the UI thread.

use std::sync::Mutex;
use std::time::Duration;

use raze_core::journal::{Operation, SpaceStats, TraceSummary};
use raze_core::leftover::Leftover;
use raze_core::model::{Depth, InstalledApp};
use raze_core::report::Report;
use raze_core::shred::Method;
use raze_core::snapshot::Change;
use raze_win::apps::{self, ListOptions};
use raze_win::quarantine::{self, Disposal};
use raze_win::{cleaners, leftovers, ops, startup, sys, trace, uninstall};
use serde::{Deserialize, Serialize};

#[derive(Default)]
struct State {
    apps: Mutex<Vec<InstalledApp>>,
    /// Pending install trace id. Its before-snapshot (millions of entries) waits on disk, not in
    /// memory, until the trace finishes.
    trace: Mutex<Option<i64>>,
    /// Live file watcher while a trace runs; dropping it stops the event stream.
    watcher: Mutex<Option<notify::RecommendedWatcher>>,
}

#[derive(Clone, Serialize)]
struct LiveBatch {
    /// Total events seen so far in this trace.
    total: u64,
    /// The newest events of this batch: (kind, path), newest last.
    events: Vec<(String, String)>,
}

/// `.msi`/`.msix` installers are not executables; hand them to their shell handler.
struct ShellOpen;
impl ShellOpen {
    fn open(path: &str) -> std::io::Result<()> {
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
}

/// Watch the trace scope and emit batched events to the UI every 400 ms.
fn start_watcher(app: tauri::AppHandle) -> Res<notify::RecommendedWatcher> {
    use notify::{EventKind, RecursiveMode, Watcher};
    use tauri::Emitter;
    let (tx, rx) = std::sync::mpsc::channel::<(String, String)>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        let kind = match ev.kind {
            EventKind::Create(_) => "added",
            EventKind::Modify(_) => "modified",
            EventKind::Remove(_) => "removed",
            _ => return,
        };
        for p in ev.paths {
            let s = p.to_string_lossy().to_string();
            if !raze_core::snapshot::is_noise(&format!("{}\\", s.to_lowercase())) {
                let _ = tx.send((kind.to_string(), s));
            }
        }
    })
    .map_err(err)?;
    for folder in trace::Scope::default().folders {
        let _ = watcher.watch(&folder, RecursiveMode::Recursive);
    }
    std::thread::spawn(move || {
        let mut total = 0u64;
        loop {
            let mut batch = Vec::new();
            match rx.recv_timeout(Duration::from_millis(400)) {
                Ok(first) => batch.push(first),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => break, // watcher dropped: trace finished
            }
            while let Ok(ev) = rx.try_recv() {
                batch.push(ev);
            }
            total += batch.len() as u64;
            let keep = batch.len().saturating_sub(40);
            let _ = app.emit(
                "trace-live",
                LiveBatch {
                    total,
                    events: batch.split_off(keep),
                },
            );
            std::thread::sleep(Duration::from_millis(400));
        }
    });
    Ok(watcher)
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
    let all_users = all_users || raze_win::settings::load().scan_all_users;
    blocking(move || Ok(ops::scan(&app, &apps, depth, all_users))).await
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
        let items = ops::scan(&app, &apps, depth, false);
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
    blocking(move || uninstall::run(&app, mode, Duration::from_secs(15)).map_err(err)).await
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
                restore_point: false,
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

/// Folders and settings no installed app owns any more, wrapped for the review screen.
#[tauri::command]
async fn orphans_scan(
    state: tauri::State<'_, State>,
    title: String,
) -> Res<(InstalledApp, Vec<Leftover>)> {
    let mut apps = state.apps.lock().map_err(err)?.clone();
    blocking(move || {
        if apps.is_empty() {
            apps = raze_win::apps::list(Default::default());
        }
        let items = raze_win::orphans::scan(&apps);
        let mut app = leftovers::synthetic_app(&title, None, None);
        app.id = "orphans".into();
        Ok((app, items))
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

/// The cleaner catalogue, instantly, so the screen can draw before anything is measured.
#[tauri::command]
fn clean_targets() -> Vec<cleaners::Target> {
    cleaners::TARGETS.to_vec()
}

/// Measure one target. The UI calls this for every target at once and fills rows as they land.
#[tauri::command]
async fn clean_measure(id: String) -> Res<TargetSummary> {
    blocking(move || {
        let t = cleaners::target(&id).ok_or_else(|| format!("unknown target {id}"))?;
        let plan = cleaners::plan_target(t);
        Ok(TargetSummary {
            target: t.clone(),
            items: plan.len(),
            bytes: plan.iter().map(|p| p.size_bytes).sum(),
        })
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

/// Save the "Your folders" list after checking every folder is safe to empty.
#[tauri::command]
async fn clean_folders_set(folders: Vec<String>, age_days: u32) -> Res<()> {
    blocking(move || {
        for f in &folders {
            cleaners::check_custom_folder(std::path::Path::new(f))?;
        }
        let mut s = raze_win::settings::load();
        s.custom_clean_folders = folders;
        s.custom_clean_age_days = age_days;
        raze_win::settings::save(&s).map_err(err)
    })
    .await
}

/// Turn the scheduled clean on ("daily" / "weekly") or "off", for these targets.
#[tauri::command]
async fn clean_schedule_set(every: String, targets: Vec<String>) -> Res<()> {
    blocking(move || {
        let exe = std::env::current_exe().map_err(err)?;
        cleaners::set_schedule(&every, &exe).map_err(err)?;
        let mut s = raze_win::settings::load();
        s.clean_schedule = every;
        s.clean_schedule_targets = targets;
        raze_win::settings::save(&s).map_err(err)
    })
    .await
}

/// `raze-ui.exe --scheduled-clean`: clean the saved targets with no window, record it in History.
fn scheduled_clean() {
    let s = raze_win::settings::load();
    let ids: Vec<&str> = s
        .clean_schedule_targets
        .iter()
        .map(String::as_str)
        .filter(|id| cleaners::target(id).is_some())
        .collect();
    if ids.is_empty() || s.clean_schedule == "off" {
        return;
    }
    if let Ok(j) = ops::open_journal() {
        let _ = ops::clean(&j, &ids, false);
    }
}

/// Delete an autorun entry with a backup; returns the operation id for undo.
#[tauri::command]
async fn startup_delete(entry: raze_core::startup::StartupEntry) -> Res<i64> {
    blocking(move || {
        let j = ops::open_journal().map_err(err)?;
        let op = j
            .begin_operation("startup", None, Some(&entry.name), false, None)
            .map_err(err)?;
        let item = startup::as_leftover(&entry);
        let m = raze_win::quarantine::remove(
            &[item],
            op,
            &entry.name,
            raze_win::quarantine::Disposal::Backup,
        );
        let ok = m.entries.iter().all(|e| e.outcome == "removed");
        j.finish_operation(
            op,
            if ok { "ok" } else { "failed" },
            0,
            m.entries.len() as u64,
            None,
        )
        .map_err(err)?;
        if ok {
            Ok(op)
        } else {
            Err(m
                .entries
                .first()
                .map(|e| e.outcome.clone())
                .unwrap_or_default())
        }
    })
    .await
}

#[tauri::command]
async fn startup_delay(entry: raze_core::startup::StartupEntry, seconds: u32) -> Res<String> {
    blocking(move || startup::delay(&entry, seconds).map_err(err)).await
}

#[tauri::command]
async fn startup_add(name: String, program: String, args: String) -> Res<()> {
    blocking(move || startup::add(&name, &program, &args).map_err(err)).await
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

/// Where a pending trace's before-snapshot waits.
fn pending_snapshot(id: i64) -> std::path::PathBuf {
    sys::data_dir()
        .join("traces")
        .join(format!("pending-{id}.json"))
}

/// Sends snapshot progress to the UI as "trace-progress", at most every 150 ms.
fn progress_emitter(app: tauri::AppHandle) -> impl Fn(trace::CaptureProgress) + Sync {
    use tauri::Emitter;
    let last = Mutex::new(std::time::Instant::now() - std::time::Duration::from_secs(1));
    move |p: trace::CaptureProgress| {
        let Ok(mut l) = last.lock() else { return };
        if p.done == p.total || l.elapsed() >= std::time::Duration::from_millis(150) {
            *l = std::time::Instant::now();
            let _ = app.emit("trace-progress", p);
        }
    }
}

#[tauri::command]
async fn trace_begin(
    app: tauri::AppHandle,
    state: tauri::State<'_, State>,
    label: String,
    installer: Option<String>,
) -> Res<i64> {
    let installer_path = installer.clone();
    let emitter = app.clone();
    let id = blocking(move || {
        let j = ops::open_journal().map_err(err)?;
        let snap = trace::capture_with(&trace::Scope::default(), &progress_emitter(emitter));
        let id = j
            .begin_trace(&label, installer.as_deref(), None)
            .map_err(err)?;
        trace::save(&snap, &pending_snapshot(id)).map_err(err)?;
        Ok(id)
    })
    .await?;
    // Watch first, then launch, so the stream shows the installer from its first write.
    let watcher = start_watcher(app).ok();
    *state.watcher.lock().map_err(err)? = watcher;
    *state.trace.lock().map_err(err)? = Some(id);
    if let Some(path) = installer_path {
        let started = std::process::Command::new(&path).spawn();
        if let Err(e) = started {
            let _ = ShellOpen::open(&path);
            if !std::path::Path::new(&path).exists() {
                return Err(format!("could not start {path}: {e}"));
            }
        }
    }
    Ok(id)
}

#[tauri::command]
async fn trace_finish(
    app: tauri::AppHandle,
    state: tauri::State<'_, State>,
) -> Res<(i64, Vec<Change>, Option<String>)> {
    *state.watcher.lock().map_err(err)? = None;
    let pending = state
        .trace
        .lock()
        .map_err(err)?
        .take()
        .ok_or("no trace in progress")?;
    blocking(move || {
        let id = pending;
        let file = pending_snapshot(id);
        let before = trace::load(&file).map_err(err)?;
        let delta =
            trace::diff_against_with(&before, &trace::Scope::default(), &progress_emitter(app));
        let mut j = ops::open_journal().map_err(err)?;
        let linked = ops::record_trace(&mut j, id, &delta).map_err(err)?;
        let _ = std::fs::remove_file(&file);
        let roots = delta.roots().into_iter().cloned().collect();
        Ok((id, roots, linked))
    })
    .await
}

#[tauri::command]
fn trace_pending(state: tauri::State<'_, State>) -> Res<Option<i64>> {
    Ok(*state.trace.lock().map_err(err)?)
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

/// Ask Windows for a restore point in the background. The wizard calls this when the user
/// starts an uninstall, so the (often 10-60 s) restore point is made while the vendor
/// uninstaller and the scan run, and never delays the removal itself. Raze's own per-operation
/// backup is what Undo relies on either way.
#[tauri::command]
fn restore_point_start(description: String) {
    if !sys::is_elevated() || !raze_win::settings::load().restore_points {
        return;
    }
    std::thread::spawn(move || {
        let _ = raze_win::restore::create(&description);
    });
}

/// Show a file, folder, registry key, service or task where it lives.
#[tauri::command]
fn reveal(kind: String, path: String) -> Res<()> {
    sys::reveal(&kind, &path).map_err(err)
}

#[tauri::command]
async fn drives() -> Res<Vec<sys::Drive>> {
    blocking(|| Ok(sys::drives())).await
}

// ---- settings ---------------------------------------------------------------------------------

#[tauri::command]
fn settings_get() -> raze_win::settings::Settings {
    raze_win::settings::load()
}

#[tauri::command]
fn settings_set(settings: raze_win::settings::Settings) -> Res<()> {
    raze_win::settings::save(&settings).map_err(err)
}

#[tauri::command]
async fn purge_all_backups() -> Res<u64> {
    blocking(|| Ok(raze_win::settings::purge_all_backups())).await
}

#[tauri::command]
fn open_folder(path: String) -> Res<()> {
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(err)
}

// ---- browser extensions --------------------------------------------------------------------------

#[tauri::command]
async fn extensions_list() -> Res<Vec<raze_win::extensions::Extension>> {
    blocking(|| Ok(raze_win::extensions::list())).await
}

#[tauri::command]
async fn extension_remove(ext: raze_win::extensions::Extension) -> Res<i64> {
    blocking(move || {
        let j = ops::open_journal().map_err(err)?;
        let label = format!("{}: {}", ext.browser, ext.name);
        let op = j
            .begin_operation("extension", Some(&ext.id), Some(&label), false, None)
            .map_err(err)?;
        match raze_win::extensions::remove(&ext, op) {
            Ok(m) => {
                let ok = m.entries.iter().all(|e| e.outcome == "removed");
                let bytes = m.entries.iter().map(|e| e.size_bytes).sum();
                j.finish_operation(
                    op,
                    if ok { "ok" } else { "failed" },
                    bytes,
                    m.entries.len() as u64,
                    None,
                )
                .map_err(err)?;
                if ok {
                    Ok(op)
                } else {
                    Err(m
                        .entries
                        .first()
                        .map(|e| e.outcome.clone())
                        .unwrap_or_default())
                }
            }
            Err(e) => {
                let _ = j.finish_operation(op, "failed", 0, 0, None);
                Err(e)
            }
        }
    })
    .await
}

// ---- hunter, library, export ---------------------------------------------------------------------

/// Wait (up to 15 s) for the user to click any window; return the app that owns it.
#[derive(Serialize)]
struct RunningApp {
    #[serde(flatten)]
    process: raze_win::hunter::Running,
    owner: Option<InstalledApp>,
}

/// Running third-party programs with the installed app each belongs to, if any.
#[tauri::command]
async fn running_apps(state: tauri::State<'_, State>) -> Res<Vec<RunningApp>> {
    let apps = state.apps.lock().map_err(err)?.clone();
    blocking(move || {
        Ok(raze_win::hunter::running()
            .into_iter()
            .map(|p| {
                let owner = apps::owner_of(&apps, std::path::Path::new(&p.exe)).cloned();
                RunningApp { process: p, owner }
            })
            .collect())
    })
    .await
}

#[tauri::command]
async fn hunt_window(
    state: tauri::State<'_, State>,
) -> Res<(Option<String>, Option<InstalledApp>)> {
    let apps = state.apps.lock().map_err(err)?.clone();
    blocking(move || {
        let Some(exe) = raze_win::hunter::pick_window(Duration::from_secs(15)) else {
            return Ok((None, None));
        };
        let owner = apps::owner_of(&apps, &exe).cloned();
        Ok((Some(exe.to_string_lossy().into()), owner))
    })
    .await
}

#[tauri::command]
fn library_list() -> Vec<raze_win::library::InstallLog> {
    raze_win::library::list()
}

#[tauri::command]
fn library_import(path: String) -> Res<String> {
    raze_win::library::import(std::path::Path::new(&path))
        .map(|l| l.app_name)
        .map_err(err)
}

#[tauri::command]
fn library_remove(app_name: String) -> Res<()> {
    raze_win::library::remove(&app_name).map_err(err)
}

#[tauri::command]
async fn trace_export(trace_id: i64, app_name: String, path: String) -> Res<()> {
    blocking(move || {
        let j = ops::open_journal().map_err(err)?;
        ops::export_trace_log(&j, trace_id, &app_name, std::path::Path::new(&path)).map_err(err)
    })
    .await
}

/// Write the installed-app list as CSV (Excel opens it) or JSON, by extension.
#[tauri::command]
fn export_apps(state: tauri::State<'_, State>, path: String) -> Res<()> {
    let apps = state.apps.lock().map_err(err)?.clone();
    let body = if path.to_lowercase().ends_with(".json") {
        serde_json::to_string_pretty(&apps).map_err(err)?
    } else {
        raze_win::apps::to_csv(&apps)
    };
    std::fs::write(&path, body).map_err(err)
}

/// Minimised: ask WebView2 to drop caches and trim, then trim our own process.
/// Restored: back to normal. Only acts when the state actually changes.
#[cfg(windows)]
fn memory_target(app: &tauri::AppHandle, low: bool) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use tauri::Manager;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    static LOW: AtomicBool = AtomicBool::new(false);
    if LOW.swap(low, Ordering::Relaxed) == low {
        return;
    }
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let _ = w.with_webview(move |pw| {
        // SAFETY: COM calls on the live controller, made on the UI thread by with_webview.
        unsafe {
            if let Ok(core) = pw.controller().CoreWebView2() {
                if let Ok(v19) = core.cast::<ICoreWebView2_19>() {
                    let _ = v19.SetMemoryUsageTargetLevel(level);
                }
            }
        }
    });
    if low {
        sys::trim_memory();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if std::env::args().any(|a| a == "--scheduled-clean") {
        scheduled_clean();
        return;
    }
    tauri::Builder::default()
        // Must be first: a second launch focuses the running window instead of opening another.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        // Remembers size, position and maximised state between launches.
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .manage(State::default())
        .on_window_event(|window, event| {
            #[cfg(windows)]
            if let tauri::WindowEvent::Resized(_) = event {
                use tauri::Manager;
                let min = window.is_minimized().unwrap_or(false);
                memory_target(window.app_handle(), min);
            }
        })
        .setup(|_| {
            // Keep the backup folder from growing forever.
            std::thread::spawn(|| raze_win::settings::apply_retention(&raze_win::settings::load()));
            Ok(())
        })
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
            clean_targets,
            settings_get,
            drives,
            reveal,
            restore_point_start,
            settings_set,
            purge_all_backups,
            open_folder,
            extensions_list,
            extension_remove,
            hunt_window,
            library_list,
            library_import,
            library_remove,
            trace_export,
            export_apps,
            clean_measure,
            clean_run,
            wipe_free_space,
            startup_list,
            startup_set,
            startup_delete,
            orphans_scan,
            running_apps,
            clean_folders_set,
            clean_schedule_set,
            startup_delay,
            startup_add,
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
