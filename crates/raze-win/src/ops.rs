//! Operations shared by every front end. Each step is separate so an interactive UI can show
//! results and let the user change the selection between scanning and removing.

use std::path::PathBuf;

use raze_core::journal::Journal;
use raze_core::leftover::{Leftover, TraceKind};
use raze_core::model::{Depth, InstalledApp};
use raze_core::report::{Action, Report, ReportItem};
use raze_core::snapshot::{ChangeKind, Domain};

use crate::quarantine::{self, Disposal, Manifest};
use crate::{cleaners, restore, sys};

pub fn journal_path() -> PathBuf {
    sys::data_dir().join("journal.db")
}

pub fn open_journal() -> raze_core::Result<Journal> {
    Journal::open(&journal_path())
}

pub fn reports_dir() -> PathBuf {
    sys::data_dir().join("reports")
}

/// Resolve a user query to exactly one app: exact id, exact name, then unique substring.
pub fn find_app<'a>(apps: &'a [InstalledApp], query: &str) -> Result<&'a InstalledApp, String> {
    if let Some(a) = apps.iter().find(|a| a.id == query) {
        return Ok(a);
    }
    let q = query.to_lowercase();
    if let Some(a) = apps.iter().find(|a| a.name.to_lowercase() == q) {
        return Ok(a);
    }
    let hits: Vec<&InstalledApp> = apps
        .iter()
        .filter(|a| a.name.to_lowercase().contains(&q))
        .collect();
    match hits.len() {
        0 => Err(format!("no installed app matches `{query}`")),
        1 => Ok(hits[0]),
        _ => Err(format!(
            "`{query}` matches {} apps; be more specific or pass an id:\n{}",
            hits.len(),
            hits.iter()
                .take(12)
                .map(|a| format!("  {}  ({})", a.name, a.id))
                .collect::<Vec<_>>()
                .join("\n")
        )),
    }
}

/// Build the report for a leftover list (before or after removal).
pub fn leftover_report(
    op: &str,
    app: &InstalledApp,
    items: &[Leftover],
    depth: Depth,
    dry_run: bool,
    manifest: Option<&Manifest>,
) -> Report {
    let mut r = Report::new(op, Some(&app.name), dry_run);
    r.depth = Some(format!("{depth:?}").to_lowercase());
    r.items = items.iter().map(ReportItem::from).collect();
    if let Some(m) = manifest {
        for item in &mut r.items {
            if let Some(e) = m
                .entries
                .iter()
                .find(|e| e.path == item.path && e.value == item.value && e.kind == item.kind)
            {
                item.outcome = Some(e.outcome.clone());
                if e.outcome.starts_with("skipped") {
                    item.action = Action::Skip;
                }
            }
        }
    }
    r.finalise();
    r
}

pub struct RemoveOptions {
    pub disposal: Disposal,
    pub dry_run: bool,
    pub restore_point: bool,
}

pub struct Removal {
    pub operation_id: i64,
    pub report: Report,
    pub restore_point: Option<Result<(), String>>,
}

/// Remove selected leftovers and journal the operation. With `dry_run` nothing is touched but
/// the operation and its report are still journaled, so dry runs are auditable too.
pub fn remove_leftovers(
    journal: &Journal,
    kind: &str,
    app: &InstalledApp,
    items: &[Leftover],
    depth: Depth,
    opts: &RemoveOptions,
) -> raze_core::Result<Removal> {
    let backup_dir =
        (opts.disposal == Disposal::Backup && !opts.dry_run).then(quarantine::backups_root);
    let op = journal.begin_operation(
        kind,
        Some(&app.id),
        Some(&app.name),
        opts.dry_run,
        backup_dir
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .as_deref(),
    )?;
    if opts.dry_run {
        let report = leftover_report(kind, app, items, depth, true, None);
        journal.finish_operation(op, "ok", 0, 0, Some(&report.to_json()))?;
        return Ok(Removal {
            operation_id: op,
            report,
            restore_point: None,
        });
    }
    let rp = opts
        .restore_point
        .then(|| restore::create(&format!("before removing {}", app.name)));
    let manifest = quarantine::remove(items, op, &app.name, opts.disposal);
    let report = leftover_report(kind, app, items, depth, false, Some(&manifest));
    let removed: Vec<_> = manifest
        .entries
        .iter()
        .filter(|e| {
            e.outcome == "removed" || e.outcome == "shredded" || e.outcome == "scheduled for reboot"
        })
        .collect();
    let bytes: u64 = removed.iter().map(|e| e.size_bytes).sum();
    let failed = manifest
        .entries
        .iter()
        .any(|e| e.outcome.starts_with("failed"));
    let status = match (removed.is_empty(), failed) {
        (_, false) => "ok",
        (false, true) => "partial",
        (true, true) => "failed",
    };
    journal.finish_operation(
        op,
        status,
        bytes,
        removed.len() as u64,
        Some(&report.to_json()),
    )?;
    Ok(Removal {
        operation_id: op,
        report,
        restore_point: rp,
    })
}

/// Undo an operation from its backup manifest and mark it undone in the journal.
pub fn undo(journal: &Journal, operation_id: i64) -> Result<(usize, Vec<String>), String> {
    let mut m = quarantine::load_manifest(operation_id)
        .map_err(|e| format!("no backup for operation {operation_id}: {e}"))?;
    if m.undone {
        return Err(format!("operation {operation_id} was already undone"));
    }
    let r = quarantine::undo(&mut m);
    let _ = journal.set_status(operation_id, "undone");
    Ok(r)
}

/// Turn a trace's recorded changes into removable items: everything the installer *added*
/// after journal point `to_seq`.
pub fn rollback_items(
    journal: &Journal,
    trace_id: i64,
    to_seq: Option<i64>,
) -> raze_core::Result<Vec<Leftover>> {
    let plan = journal.rollback_plan(trace_id, to_seq)?;
    let mut items: Vec<Leftover> = plan
        .into_iter()
        .filter(|c| c.kind == ChangeKind::Added)
        .map(|c| {
            let kind = match c.domain {
                Domain::File => TraceKind::File,
                Domain::Folder => TraceKind::Folder,
                Domain::RegistryKey => TraceKind::RegistryKey,
                Domain::RegistryValue => TraceKind::RegistryValue,
                Domain::Service => TraceKind::Service,
                Domain::Task => TraceKind::ScheduledTask,
            };
            Leftover {
                kind,
                path: c.path,
                value: c.value,
                size_bytes: 0,
                confidence: 100,
                reasons: vec![format!("recorded by install trace #{trace_id}")],
                selected: true,
            }
        })
        .collect();
    // Services are removed through the SCM; drop their raw registry keys.
    let has_services = items.iter().any(|l| l.kind == TraceKind::Service);
    if has_services {
        items.retain(|l| {
            !(l.kind.is_registry()
                && l.path
                    .to_lowercase()
                    .starts_with(r"hklm\system\currentcontrolset\services\"))
        });
    }
    // Remove only roots: a folder or key covers what is under it.
    let roots: Vec<(TraceKind, String)> = items
        .iter()
        .filter(|l| matches!(l.kind, TraceKind::Folder | TraceKind::RegistryKey))
        .map(|l| (l.kind, l.path.clone()))
        .collect();
    items.retain(|l| {
        !roots.iter().any(|(k, p)| {
            let family = if *k == TraceKind::Folder {
                matches!(l.kind, TraceKind::File | TraceKind::Folder)
            } else {
                l.kind.is_registry()
            };
            family
                && (l.path.starts_with(&format!("{p}\\"))
                    || (l.kind == TraceKind::RegistryValue && &l.path == p))
        })
    });
    for l in &mut items {
        if matches!(l.kind, TraceKind::File | TraceKind::Folder) {
            l.size_bytes = raze_core::scan::size_of(std::path::Path::new(&l.path));
        }
    }
    Ok(items)
}

/// Run a cleaner plan and journal it.
pub fn clean(
    journal: &Journal,
    ids: &[&str],
    dry_run: bool,
) -> raze_core::Result<(i64, Vec<cleaners::PlannedItem>, Option<cleaners::Result>)> {
    let plan = cleaners::plan(ids);
    let kind = if ids
        .iter()
        .all(|i| cleaners::target(i).is_some_and(|t| t.group == cleaners::Group::Privacy))
    {
        "privacy"
    } else {
        "clean"
    };
    let op = journal.begin_operation(
        kind,
        None,
        Some(&format!("{kind}: {}", ids.join(", "))),
        dry_run,
        None,
    )?;
    let mut report = Report::new(kind, None, dry_run);
    report.items = plan
        .iter()
        .map(|p| ReportItem {
            kind: if p.path.starts_with("HK") {
                if p.value.is_some() {
                    TraceKind::RegistryValue
                } else {
                    TraceKind::RegistryKey
                }
            } else {
                TraceKind::File
            },
            path: p.path.clone(),
            value: p.value.clone(),
            size_bytes: p.size_bytes,
            confidence: 100,
            action: Action::Remove,
            reasons: vec![p.target.to_string()],
            outcome: None,
        })
        .collect();
    report.finalise();
    if dry_run {
        journal.finish_operation(op, "ok", 0, 0, Some(&report.to_json()))?;
        return Ok((op, plan, None));
    }
    let res = cleaners::execute(&plan);
    let status = if res.failed.is_empty() {
        "ok"
    } else {
        "partial"
    };
    report.notes = res.failed.iter().take(50).cloned().collect();
    journal.finish_operation(op, status, res.bytes, res.removed, Some(&report.to_json()))?;
    Ok((op, plan, Some(res)))
}

/// The full leftover scan used by every front end: the heuristic scan, plus everything an install
/// trace of this app recorded, plus a matching library log. Recorded items are certain.
pub fn scan(
    app: &InstalledApp,
    apps: &[InstalledApp],
    depth: Depth,
    all_users: bool,
) -> Vec<Leftover> {
    let mut items = crate::leftovers::scan(app, apps, depth, all_users);
    let mut extra: Vec<Leftover> = Vec::new();
    if let Ok(journal) = open_journal() {
        for t in journal
            .traces()
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.app_id.as_deref() == Some(app.id.as_str()))
        {
            let changes = journal.trace_changes(t.id, None).unwrap_or_default();
            extra.extend(crate::library::leftovers_from(
                changes
                    .into_iter()
                    .filter(|(_, c)| c.kind == ChangeKind::Added)
                    .map(|(_, c)| (c.domain, c.path, c.value)),
                100,
                &format!("recorded by install trace #{}", t.id),
            ));
        }
    }
    if let Some(log) = crate::library::for_app(app) {
        extra.extend(crate::library::leftovers_from(
            log.items.into_iter().map(|i| (i.domain, i.path, i.value)),
            95,
            &format!("listed in the install log for {}", log.app_name),
        ));
    }
    merge(&mut items, extra);
    items
}

/// Merge recorded items into a scan: matches are upgraded, new ones added, then nesting folded.
pub fn merge(items: &mut Vec<Leftover>, extra: Vec<Leftover>) {
    for x in extra {
        if raze_core::leftover::is_protected(x.kind, &x.path) && x.value.is_none() {
            continue;
        }
        let key = (x.kind, x.path.to_lowercase(), x.value.clone());
        match items
            .iter_mut()
            .find(|l| (l.kind, l.path.to_lowercase(), l.value.clone()) == key)
        {
            Some(l) => {
                l.confidence = l.confidence.max(x.confidence);
                l.selected = true;
                for r in x.reasons {
                    if !l.reasons.contains(&r) {
                        l.reasons.insert(0, r);
                    }
                }
            }
            None => items.push(x),
        }
    }
    crate::leftovers::fold_into_selected_parents(items);
    items.sort_by_key(|l| l.sort_key());
}

/// Record a finished trace and, if the install registered an uninstall entry, link the trace to
/// that app so its uninstall later uses the recording. Returns the linked app's name.
pub fn record_trace(
    journal: &mut Journal,
    trace_id: i64,
    delta: &raze_core::snapshot::Delta,
) -> raze_core::Result<Option<String>> {
    journal.record_changes(trace_id, &delta.changes)?;
    journal.finish_trace(trace_id)?;
    for c in delta.added().filter(|c| c.domain == Domain::RegistryKey) {
        let p = c.path.to_lowercase();
        let Some((base, key)) = p.rsplit_once('\\') else {
            continue;
        };
        if !base.ends_with(r"\currentversion\uninstall") {
            continue;
        }
        let (hive, view) = if p.starts_with("hkcu") {
            (raze_core::model::Hive::Hkcu, raze_core::model::Arch::Any)
        } else if p.contains("wow6432node") {
            (raze_core::model::Hive::Hklm, raze_core::model::Arch::X86)
        } else {
            (raze_core::model::Hive::Hklm, raze_core::model::Arch::X64)
        };
        let real_key = crate::reg::subkeys(&c.path[..base.len()])
            .into_iter()
            .find(|k| k.to_lowercase() == key)
            .unwrap_or_else(|| key.to_string());
        let full = format!(r"{}\{real_key}", &c.path[..base.len()]);
        if let Some(app) = crate::apps::read_entry(&full, &real_key, hive, view, None) {
            journal.link_trace(trace_id, &app.id)?;
            return Ok(Some(app.name));
        }
    }
    Ok(None)
}

/// Export a trace as a portable library log.
pub fn export_trace_log(
    journal: &Journal,
    trace_id: i64,
    app_name: &str,
    path: &std::path::Path,
) -> std::io::Result<()> {
    let changes: Vec<_> = journal
        .trace_changes(trace_id, None)
        .map_err(|e| std::io::Error::other(e.to_string()))?
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    let log = crate::library::from_changes(app_name, None, None, &changes);
    crate::library::save_to(&log, path)
}
