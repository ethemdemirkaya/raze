//! `raze`: the command-line front end.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use raze_core::leftover::Leftover;
use raze_core::model::{Depth, InstalledApp};
use raze_core::report::{human_bytes, Report};
use raze_core::shred::Method;
use raze_win::apps::{self, ListOptions};
use raze_win::quarantine::Disposal;
use raze_win::{cleaners, leftovers, ops, quarantine, startup, sys, trace, uninstall};

mod tui;

#[derive(Parser)]
#[command(name = "raze", version, about = "Remove apps and every trace they leave behind.", long_about = None)]
struct Cli {
    /// Print machine-readable JSON instead of tables.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Clone, Copy, ValueEnum)]
enum SortBy {
    Name,
    Size,
    Date,
    Publisher,
}

#[derive(Subcommand)]
enum Cmd {
    /// List installed apps.
    List {
        /// Filter by name or publisher.
        #[arg(short, long)]
        search: Option<String>,
        #[arg(long, value_enum, default_value_t = SortBy::Name)]
        sort: SortBy,
        /// Include system components and updates.
        #[arg(long)]
        all: bool,
        /// Skip WinGet, Chocolatey, Scoop and MSIX (faster).
        #[arg(long)]
        no_packages: bool,
        /// Print CSV (Excel-friendly) instead of a table.
        #[arg(long)]
        csv: bool,
    },
    /// Find leftovers of an app without removing anything.
    Scan {
        app: String,
        #[arg(short, long, default_value = "moderate")]
        depth: Depth,
        /// Write the report here (.json or .html).
        #[arg(long)]
        report: Option<PathBuf>,
        /// Scan every user profile (needs elevation).
        #[arg(long)]
        all_users: bool,
    },
    /// Uninstall one or more apps, then remove their leftovers. Several apps = batch mode.
    Remove {
        #[arg(required = true)]
        apps: Vec<String>,
        #[arg(short, long, default_value = "moderate")]
        depth: Depth,
        /// Use the silent uninstall where possible (default for batch).
        #[arg(short, long)]
        quiet: bool,
        /// Do not ask before removing preselected leftovers.
        #[arg(short, long)]
        yes: bool,
        /// Show exactly what would happen; change nothing.
        #[arg(long)]
        dry_run: bool,
        /// Skip the vendor uninstaller and go straight to leftovers.
        #[arg(long)]
        skip_uninstaller: bool,
        #[arg(long)]
        no_backup: bool,
        /// Overwrite files before deleting them (implies --no-backup).
        #[arg(long)]
        shred: Option<Method>,
        #[arg(long)]
        report: Option<PathBuf>,
        #[arg(long)]
        all_users: bool,
    },
    /// Forced removal of something with no working uninstaller: by name and optional folder.
    Force {
        #[arg(long)]
        name: String,
        #[arg(long)]
        folder: Option<String>,
        #[arg(long)]
        publisher: Option<String>,
        #[arg(short, long, default_value = "advanced")]
        depth: Depth,
        #[arg(short, long)]
        yes: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Hunter mode: which app owns this file, shortcut or running program?
    Hunt { path: PathBuf },
    /// Junk, browser and privacy cleaning.
    Clean {
        /// Targets to clean (see --list). Default: every non-opt-in junk and browser target.
        #[arg(short, long, value_delimiter = ',')]
        targets: Vec<String>,
        /// Run the privacy sweep (non-opt-in privacy targets).
        #[arg(long)]
        privacy: bool,
        #[arg(long)]
        list: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Startup entries ranked by estimated boot impact.
    Startup {
        #[command(subcommand)]
        action: Option<StartupCmd>,
    },
    /// Trace an installer: snapshot, run it, snapshot again, journal the exact difference.
    Trace {
        /// Label for the journal (defaults to the installer file name).
        #[arg(long)]
        label: Option<String>,
        /// Installer and its arguments.
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Install journal: traces and operations.
    Journal {
        /// Show the changes of one trace.
        #[arg(long)]
        trace: Option<i64>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Roll an install trace back, optionally to a journal point.
    Rollback {
        trace: i64,
        /// Keep changes up to and including this sequence number.
        #[arg(long)]
        to: Option<i64>,
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
    },
    /// Undo a removal from its backup.
    Undo { operation: i64 },
    /// List or purge backups.
    Backups {
        #[arg(long)]
        purge: Option<i64>,
    },
    /// Overwrite and delete files or folders so they cannot be recovered.
    Shred {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        #[arg(short, long, default_value = "dod3")]
        method: Method,
        #[arg(short, long)]
        yes: bool,
    },
    /// Find duplicate files (e.g. leftovers copied into several folders).
    Dupes {
        #[arg(required = true)]
        dirs: Vec<PathBuf>,
        #[arg(long, default_value_t = 4096)]
        min_size: u64,
    },
    /// Overwrite free space on a volume (evidence remover). Slow.
    WipeFree {
        volume: String,
        #[arg(short, long)]
        yes: bool,
    },
    /// Space Raze has reclaimed so far.
    Stats,
    /// Browser extensions in Chrome, Edge, Brave, Vivaldi and Firefox.
    Extensions {
        /// Remove the extension with this id (browser must be closed; backed up, undoable).
        #[arg(long)]
        remove: Option<String>,
    },
    /// Install log library: share traces between machines.
    Log {
        #[command(subcommand)]
        action: LogCmd,
    },
    /// App icons as data URLs (JSON), for tooling.
    #[command(hide = true)]
    Icons,
    /// Fixed drives with capacity (JSON), for tooling.
    #[command(hide = true)]
    Drives,
    /// Interactive terminal UI.
    Tui,
    /// Show the saved report of an operation.
    Report {
        operation: i64,
        /// Write as .json or .html.
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum LogCmd {
    /// Logs in the library.
    List,
    /// Export a trace as a portable log.
    Export {
        trace: i64,
        #[arg(long)]
        name: String,
        out: PathBuf,
    },
    /// Add a log file to the library; uninstalling that app then uses it.
    Import { file: PathBuf },
}

#[derive(Subcommand)]
enum StartupCmd {
    List,
    Disable { name: String },
    Enable { name: String },
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_env("RAZE_LOG"))
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("raze: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let json = cli.json;
    match cli.cmd.unwrap_or(Cmd::Tui) {
        Cmd::List {
            search,
            sort,
            all,
            no_packages,
            csv,
        } => cmd_list(json, csv, search, sort, all, no_packages),
        Cmd::Icons => print_json(&raze_win::icons::icons(&inventory())),
        Cmd::Drives => print_json(&sys::drives()),
        Cmd::Extensions { remove } => {
            let list = raze_win::extensions::list();
            if let Some(id) = remove {
                let ext = list
                    .iter()
                    .find(|e| e.id == id)
                    .with_context(|| format!("no extension with id {id}"))?;
                let j = ops::open_journal()?;
                let op = j.begin_operation(
                    "extension",
                    Some(&ext.id),
                    Some(&format!("{}: {}", ext.browser, ext.name)),
                    false,
                    None,
                )?;
                let m = raze_win::extensions::remove(ext, op).map_err(anyhow::Error::msg)?;
                j.finish_operation(
                    op,
                    "ok",
                    m.entries.iter().map(|e| e.size_bytes).sum(),
                    1,
                    None,
                )?;
                println!(
                    "Removed {} from {}. Undo with `raze undo {op}`.",
                    ext.name, ext.browser
                );
                return Ok(());
            }
            if json {
                return print_json(&list);
            }
            for e in &list {
                println!(
                    "{:<8} {:<16} {:<44} {:<12} {:>3} perms  {}{}",
                    e.browser,
                    truncate(&e.profile, 16),
                    truncate(&e.name, 44),
                    e.version,
                    e.permissions,
                    e.id,
                    if e.enabled { "" } else { "  (off)" }
                );
            }
            Ok(())
        }
        Cmd::Log { action } => match action {
            LogCmd::List => {
                let logs = raze_win::library::list();
                if json {
                    return print_json(&logs);
                }
                for l in logs {
                    println!(
                        "{:<40} {:>6} items  {}",
                        truncate(&l.app_name, 40),
                        l.items.len(),
                        l.created
                    );
                }
                Ok(())
            }
            LogCmd::Export { trace, name, out } => {
                ops::export_trace_log(&ops::open_journal()?, trace, &name, &out)?;
                println!("Wrote {}", out.display());
                Ok(())
            }
            LogCmd::Import { file } => {
                let l = raze_win::library::import(&file)?;
                println!(
                    "Added the install log for {} ({} items).",
                    l.app_name,
                    l.items.len()
                );
                Ok(())
            }
        },
        Cmd::Scan {
            app,
            depth,
            report,
            all_users,
        } => {
            let apps = inventory();
            let target = ops::find_app(&apps, &app).map_err(anyhow::Error::msg)?;
            let items = ops::scan(target, &apps, depth, all_users);
            let r = ops::leftover_report("scan", target, &items, depth, true, None);
            output_report(&r, json, report.as_deref())
        }
        Cmd::Remove {
            apps: queries,
            depth,
            quiet,
            yes,
            dry_run,
            skip_uninstaller,
            no_backup,
            shred,
            report,
            all_users,
        } => {
            let apps = inventory();
            let batch = queries.len() > 1;
            let disposal = match (shred, no_backup) {
                (Some(m), _) => Disposal::Shred(m),
                (None, true) => Disposal::Delete,
                _ => Disposal::Backup,
            };
            let targets: Vec<&InstalledApp> = queries
                .iter()
                .map(|q| ops::find_app(&apps, q).map_err(anyhow::Error::msg))
                .collect::<Result<_>>()?;
            for target in targets {
                let mode = if quiet || batch {
                    uninstall::Mode::Quiet
                } else {
                    uninstall::Mode::Interactive
                };
                remove_flow(
                    target,
                    &apps,
                    depth,
                    mode,
                    yes || batch,
                    dry_run,
                    skip_uninstaller,
                    disposal,
                    report.as_deref(),
                    all_users,
                    json,
                )?;
            }
            Ok(())
        }
        Cmd::Force {
            name,
            folder,
            publisher,
            depth,
            yes,
            dry_run,
            report,
        } => {
            let apps = inventory();
            let target = leftovers::synthetic_app(&name, folder.as_deref(), publisher.as_deref());
            remove_flow(
                &target,
                &apps,
                depth,
                uninstall::Mode::Quiet,
                yes,
                dry_run,
                true,
                Disposal::Backup,
                report.as_deref(),
                false,
                json,
            )
        }
        Cmd::Hunt { path } => {
            let apps = inventory();
            let resolved = resolve_shortcut(&path).unwrap_or(path.clone());
            match apps::owner_of(&apps, &resolved) {
                Some(a) if json => print_json(a),
                Some(a) => {
                    println!("{} {}", a.name, a.version.as_deref().unwrap_or(""));
                    println!("  id         {}", a.id);
                    println!("  publisher  {}", a.publisher.as_deref().unwrap_or("-"));
                    println!(
                        "  folder     {}",
                        a.install_location.as_deref().unwrap_or("-")
                    );
                    println!("\nRemove it with: raze remove \"{}\"", a.id);
                    Ok(())
                }
                None => bail!(
                    "no installed app owns {}. Try `raze force --name <name> --folder <folder>`.",
                    resolved.display()
                ),
            }
        }
        Cmd::Clean {
            targets,
            privacy,
            list,
            dry_run,
            yes,
            report,
        } => cmd_clean(json, targets, privacy, list, dry_run, yes, report),
        Cmd::Startup { action } => cmd_startup(json, action.unwrap_or(StartupCmd::List)),
        Cmd::Trace { label, command } => cmd_trace(json, label, command),
        Cmd::Journal { trace, limit } => cmd_journal(json, trace, limit),
        Cmd::Rollback {
            trace,
            to,
            dry_run,
            yes,
        } => {
            let journal = ops::open_journal()?;
            let items = ops::rollback_items(&journal, trace, to)?;
            if items.is_empty() {
                println!("Nothing to roll back.");
                return Ok(());
            }
            let fake = leftovers::synthetic_app(&format!("trace #{trace}"), None, None);
            print_leftovers(&items);
            if dry_run || !(yes || confirm(&format!("Remove {} item(s)?", items.len()))?) {
                return Ok(());
            }
            let r = ops::remove_leftovers(
                &journal,
                "rollback",
                &fake,
                &items,
                Depth::Advanced,
                &ops::RemoveOptions {
                    disposal: Disposal::Backup,
                    dry_run: false,
                    restore_point: sys::is_elevated(),
                },
            )?;
            summarise_removal(&r.report, r.operation_id);
            Ok(())
        }
        Cmd::Undo { operation } => {
            let journal = ops::open_journal()?;
            let (ok, errors) = ops::undo(&journal, operation).map_err(anyhow::Error::msg)?;
            println!("Restored {ok} item(s).");
            for e in &errors {
                eprintln!("  could not restore {e}");
            }
            Ok(())
        }
        Cmd::Backups { purge } => {
            if let Some(id) = purge {
                quarantine::purge(id).with_context(|| format!("purging backup {id}"))?;
                println!("Backup {id} deleted.");
                return Ok(());
            }
            let b = quarantine::list_backups();
            if json {
                return print_json(&b);
            }
            if b.is_empty() {
                println!("No backups.");
            }
            for (id, label, n, size, undone) in b {
                println!(
                    "{id:>6}  {:<40} {n:>5} items  {:>10}{}",
                    truncate(&label, 40),
                    human_bytes(size),
                    if undone { "  (undone)" } else { "" }
                );
            }
            Ok(())
        }
        Cmd::Shred { paths, method, yes } => {
            let total: u64 = paths.iter().map(|p| raze_core::scan::size_of(p)).sum();
            println!("{} path(s), {} will be overwritten ({:?}, {} passes) and deleted. This cannot be undone.", paths.len(), human_bytes(total), method, method.passes().len());
            if !yes && !confirm("Shred?")? {
                return Ok(());
            }
            for p in &paths {
                for kind in [
                    raze_core::leftover::TraceKind::Folder,
                    raze_core::leftover::TraceKind::File,
                ] {
                    if raze_core::leftover::is_protected(kind, &p.to_string_lossy()) {
                        bail!("refusing to shred protected location {}", p.display());
                    }
                }
                if p.is_dir() {
                    raze_core::shred::shred_tree(p, method)?;
                } else {
                    raze_core::shred::shred_file(p, method)?;
                }
                println!("shredded {}", p.display());
            }
            Ok(())
        }
        Cmd::Dupes { dirs, min_size } => {
            let groups = raze_core::dedupe::find_duplicates(&dirs, min_size)?;
            if json {
                return print_json(&groups);
            }
            let total: u64 = groups.iter().map(|g| g.reclaimable()).sum();
            for g in &groups {
                println!(
                    "{}  x{}  {}",
                    human_bytes(g.size),
                    g.duplicates.len() + 1,
                    g.keep.display()
                );
                for d in &g.duplicates {
                    println!("    dup  {}", d.display());
                }
            }
            println!(
                "\n{} group(s), {} reclaimable by keeping one copy each.",
                groups.len(),
                human_bytes(total)
            );
            Ok(())
        }
        Cmd::WipeFree { volume, yes } => {
            println!("Overwrites all free space on {volume}. Takes a long time and fills the disk temporarily.");
            if !yes && !confirm("Continue?")? {
                return Ok(());
            }
            let out = cleaners::wipe_free_space(&volume)?;
            println!("{out}");
            Ok(())
        }
        Cmd::Stats => {
            let s = ops::open_journal()?.space_stats()?;
            if json {
                return print_json(&s);
            }
            println!(
                "Reclaimed {} over {} operation(s), {} item(s) removed.",
                human_bytes(s.lifetime_bytes),
                s.operations,
                s.items_removed
            );
            let max = s.by_month.iter().map(|m| m.1).max().unwrap_or(1).max(1);
            for (month, b) in &s.by_month {
                let bar = "#".repeat(((b * 40) / max) as usize);
                println!("  {month}  {bar:<40} {}", human_bytes(*b));
            }
            if !s.by_app.is_empty() {
                println!("\nTop apps:");
                for (name, b) in s.by_app.iter().take(10) {
                    println!("  {:<40} {:>10}", truncate(name, 40), human_bytes(*b));
                }
            }
            Ok(())
        }
        Cmd::Tui => tui::run(),
        Cmd::Report { operation, out } => {
            let j = ops::open_journal()?;
            let raw = j
                .operation_report(operation)?
                .with_context(|| format!("operation {operation} has no report"))?;
            let r: Report = serde_json::from_str(&raw)?;
            output_report(&r, json, out.as_deref())
        }
    }
}

fn inventory() -> Vec<InstalledApp> {
    apps::list(ListOptions::default())
}

fn print_json<T: serde::Serialize + ?Sized>(v: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

pub(crate) fn confirm(q: &str) -> Result<bool> {
    print!("{q} [y/N] ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(matches!(
        line.trim().to_lowercase().as_str(),
        "y" | "yes" | "e" | "evet"
    ))
}

fn cmd_list(
    json: bool,
    csv: bool,
    search: Option<String>,
    sort: SortBy,
    all: bool,
    no_packages: bool,
) -> Result<()> {
    let mut apps = apps::list(ListOptions {
        include_system: all,
        include_packages: !no_packages,
    });
    if let Some(q) = search.map(|s| s.to_lowercase()) {
        apps.retain(|a| {
            a.name.to_lowercase().contains(&q)
                || a.publisher
                    .as_deref()
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(&q)
        });
    }
    match sort {
        SortBy::Name => {}
        SortBy::Size => apps.sort_by_key(|b| std::cmp::Reverse(b.size_bytes)),
        SortBy::Date => apps.sort_by(|a, b| b.install_date.cmp(&a.install_date)),
        SortBy::Publisher => {
            apps.sort_by(|a, b| a.publisher.cmp(&b.publisher).then(a.name.cmp(&b.name)))
        }
    }
    if json {
        return print_json(&apps);
    }
    if csv {
        print!("{}", apps::to_csv(&apps));
        return Ok(());
    }
    println!(
        "{:<44} {:<16} {:<24} {:>10} {:<10} {:<5} SOURCE",
        "NAME", "VERSION", "PUBLISHER", "SIZE", "INSTALLED", "ARCH"
    );
    for a in &apps {
        let src = match &a.managed_by {
            Some(m) => format!("{}+{}", a.source.label(), m.label()),
            None => a.source.label().to_string(),
        };
        println!(
            "{:<44} {:<16} {:<24} {:>10} {:<10} {:<5} {}",
            truncate(&a.name, 44),
            truncate(a.version.as_deref().unwrap_or(""), 16),
            truncate(a.publisher.as_deref().unwrap_or(""), 24),
            a.size_bytes.map(human_bytes).unwrap_or_default(),
            a.install_date.as_deref().unwrap_or(""),
            a.arch.to_string(),
            src
        );
    }
    eprintln!("{} apps", apps.len());
    Ok(())
}

pub(crate) fn print_leftovers(items: &[Leftover]) {
    for l in items {
        let mark = if l.selected { "[x]" } else { "[ ]" };
        let path = match &l.value {
            Some(v) => format!("{} -> {v}", l.path),
            None => l.path.clone(),
        };
        println!(
            "{mark} {:>3}%  {:<14} {:>9}  {}",
            l.confidence,
            format!("{:?}", l.kind),
            if l.size_bytes > 0 {
                human_bytes(l.size_bytes)
            } else {
                String::new()
            },
            path
        );
        if let Some(r) = l.reasons.first() {
            println!("              {r}");
        }
    }
}

fn output_report(r: &Report, json: bool, out: Option<&Path>) -> Result<()> {
    if let Some(p) = out {
        let is_html = p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
        std::fs::write(p, if is_html { r.to_html() } else { r.to_json() })
            .with_context(|| format!("writing {}", p.display()))?;
        eprintln!("report written to {}", p.display());
    }
    if json {
        print!("{}", r.to_json());
    } else if out.is_none() {
        let items: Vec<Leftover> = r
            .items
            .iter()
            .map(|i| Leftover {
                kind: i.kind,
                path: i.path.clone(),
                value: i.value.clone(),
                size_bytes: i.size_bytes,
                confidence: i.confidence,
                reasons: i.reasons.clone(),
                selected: i.action == raze_core::report::Action::Remove,
            })
            .collect();
        print_leftovers(&items);
        println!(
            "\n{} found, {} preselected, {} reclaimable.",
            r.totals.items,
            r.totals.to_remove,
            human_bytes(r.totals.bytes_to_remove)
        );
    }
    Ok(())
}

fn summarise_removal(r: &Report, op: i64) {
    println!(
        "\nRemoved {} item(s), {} reclaimed{}. Operation #{op}{}.",
        r.totals.removed,
        human_bytes(
            r.items
                .iter()
                .filter(|i| i.outcome.as_deref() == Some("removed"))
                .map(|i| i.size_bytes)
                .sum()
        ),
        if r.totals.failed > 0 {
            format!(", {} failed", r.totals.failed)
        } else {
            String::new()
        },
        if r.dry_run {
            " (dry run)"
        } else {
            "; undo with `raze undo` + this number"
        }
    );
    for i in r.items.iter().filter(|i| {
        i.outcome
            .as_deref()
            .is_some_and(|o| o.starts_with("failed"))
    }) {
        println!("  {}: {}", i.path, i.outcome.as_deref().unwrap_or(""));
    }
}

#[allow(clippy::too_many_arguments)]
fn remove_flow(
    target: &InstalledApp,
    apps: &[InstalledApp],
    depth: Depth,
    mode: uninstall::Mode,
    yes: bool,
    dry_run: bool,
    skip_uninstaller: bool,
    disposal: Disposal,
    report: Option<&Path>,
    all_users: bool,
    json: bool,
) -> Result<()> {
    eprintln!(
        "== {} {}",
        target.name,
        target.version.as_deref().unwrap_or("")
    );
    let journal = ops::open_journal()?;
    if !skip_uninstaller {
        match uninstall::plan(target, mode) {
            Some(cmd) if dry_run => eprintln!("would run: {cmd}"),
            Some(cmd) => {
                eprintln!("running: {cmd}");
                let o = uninstall::run(target, mode, Duration::from_secs(15))?;
                eprintln!(
                    "uninstaller finished (exit {}), entry {}",
                    o.exit_code.map(|c| c.to_string()).unwrap_or("?".into()),
                    if o.entry_removed {
                        "removed"
                    } else {
                        "still present"
                    }
                );
            }
            None => eprintln!("no uninstaller registered; continuing with a forced scan"),
        }
    }
    eprintln!("scanning for leftovers ({depth:?})...");
    let mut items = ops::scan(target, apps, depth, all_users);
    if items.is_empty() {
        eprintln!("No leftovers found.");
        let r = ops::remove_leftovers(
            &journal,
            "uninstall",
            target,
            &items,
            depth,
            &ops::RemoveOptions {
                disposal,
                dry_run,
                restore_point: false,
            },
        )?;
        return output_report(&r.report, json, report);
    }
    if !json {
        print_leftovers(&items);
    }
    if !dry_run && !yes {
        println!("\nRemove the {} preselected item(s)? Type numbers to toggle (1-based), `a` for all, Enter to accept, `n` to cancel.", items.iter().filter(|l| l.selected).count());
        loop {
            print!("> ");
            std::io::stdout().flush()?;
            let mut line = String::new();
            std::io::stdin().lock().read_line(&mut line)?;
            let t = line.trim();
            match t {
                "" => break,
                "n" | "q" => {
                    println!("Cancelled. Nothing was removed.");
                    return Ok(());
                }
                "a" => items.iter_mut().for_each(|l| l.selected = true),
                _ => {
                    for n in t.split([' ', ',']).filter_map(|x| x.parse::<usize>().ok()) {
                        if let Some(l) = items.get_mut(n.wrapping_sub(1)) {
                            l.selected = !l.selected;
                        }
                    }
                }
            }
            print_leftovers(&items);
        }
    }
    let r = ops::remove_leftovers(
        &journal,
        "uninstall",
        target,
        &items,
        depth,
        &ops::RemoveOptions {
            disposal,
            dry_run,
            restore_point: sys::is_elevated(),
        },
    )?;
    if let Some(Err(e)) = &r.restore_point {
        eprintln!("note: no restore point ({e}); Raze's own backup still covers this removal");
    }
    if json || report.is_some() {
        output_report(&r.report, json, report)?;
    }
    if !json {
        summarise_removal(&r.report, r.operation_id);
    }
    Ok(())
}

fn resolve_shortcut(p: &Path) -> Option<PathBuf> {
    if !startup::is_shortcut(p) {
        return None;
    }
    let script = format!(
        "(New-Object -ComObject WScript.Shell).CreateShortcut('{}').TargetPath",
        p.to_string_lossy().replace('\'', "''")
    );
    let (ok, out) = sys::powershell(&script).ok()?;
    let t = out.trim();
    (ok && !t.is_empty()).then(|| PathBuf::from(t))
}

fn cmd_clean(
    json: bool,
    targets: Vec<String>,
    privacy: bool,
    list: bool,
    dry_run: bool,
    yes: bool,
    report: Option<PathBuf>,
) -> Result<()> {
    if list {
        if json {
            return print_json(cleaners::TARGETS);
        }
        for t in cleaners::TARGETS {
            println!(
                "{:<24} {:<8} {}{}{}",
                t.id,
                format!("{:?}", t.group).to_lowercase(),
                t.label,
                if t.opt_in { "  [opt-in]" } else { "" },
                if t.needs_admin { "  [admin]" } else { "" }
            );
        }
        return Ok(());
    }
    let ids: Vec<&str> = if !targets.is_empty() {
        for t in &targets {
            if cleaners::target(t).is_none() {
                bail!("unknown target `{t}` (see `raze clean --list`)");
            }
        }
        targets.iter().map(String::as_str).collect()
    } else {
        let want = if privacy {
            cleaners::Group::Privacy
        } else {
            cleaners::Group::Junk
        };
        cleaners::TARGETS
            .iter()
            .filter(|t| {
                !t.opt_in && (t.group == want || (!privacy && t.group == cleaners::Group::Browser))
            })
            .filter(|t| !t.needs_admin || sys::is_elevated())
            .map(|t| t.id)
            .collect()
    };
    let journal = ops::open_journal()?;
    let plan = cleaners::plan(&ids);
    let total: u64 = plan.iter().map(|p| p.size_bytes).sum();
    if !json {
        for id in &ids {
            let n: Vec<_> = plan.iter().filter(|p| p.target == *id).collect();
            println!(
                "{:<24} {:>6} item(s) {:>10}",
                id,
                n.len(),
                human_bytes(n.iter().map(|p| p.size_bytes).sum())
            );
        }
        println!("Total: {} item(s), {}", plan.len(), human_bytes(total));
    }
    let go = !dry_run && (yes || confirm("Clean now?")?);
    let (op, _, res) = ops::clean(&journal, &ids, !go)?;
    if let Some(res) = &res {
        if !json {
            println!(
                "Removed {} item(s), {} reclaimed. {} skipped (in use).",
                res.removed,
                human_bytes(res.bytes),
                res.failed.len()
            );
        }
    }
    if json || report.is_some() {
        let raw = journal.operation_report(op)?.unwrap_or_default();
        let r: Report = serde_json::from_str(&raw)?;
        output_report(&r, json, report.as_deref())?;
    }
    Ok(())
}

fn cmd_startup(json: bool, action: StartupCmd) -> Result<()> {
    let entries = startup::list();
    match action {
        StartupCmd::List => {
            if json {
                return print_json(&entries);
            }
            println!(
                "{:<36} {:<8} {:>8}  {:<20} COMMAND",
                "NAME", "STATE", "IMPACT", "WHERE"
            );
            for a in &entries {
                println!(
                    "{:<36} {:<8} {:>6}ms  {:<20} {}",
                    truncate(&a.entry.name, 36),
                    if a.entry.enabled { "on" } else { "off" },
                    a.impact.est_ms,
                    format!("{:?}", a.entry.location),
                    truncate(&a.entry.command, 70)
                );
            }
            let saving: u32 = entries
                .iter()
                .filter(|a| a.entry.enabled)
                .map(|a| a.impact.est_ms)
                .sum();
            println!(
                "\nEnabled entries cost an estimated {:.1}s at logon.",
                saving as f64 / 1000.0
            );
            Ok(())
        }
        StartupCmd::Disable { name } => toggle(&entries, &name, false),
        StartupCmd::Enable { name } => toggle(&entries, &name, true),
    }
}

fn toggle(entries: &[startup::Autorun], name: &str, on: bool) -> Result<()> {
    let q = name.to_lowercase();
    let hits: Vec<_> = entries
        .iter()
        .filter(|a| a.entry.name.to_lowercase().contains(&q))
        .collect();
    let a = match hits.as_slice() {
        [one] => one,
        [] => bail!("no startup entry matches `{name}`"),
        many => bail!(
            "`{name}` matches {} entries: {}",
            many.len(),
            many.iter()
                .map(|a| a.entry.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    startup::set_enabled(&a.entry, on)?;
    println!(
        "{} {}{}",
        if on { "Enabled" } else { "Disabled" },
        a.entry.name,
        if on {
            String::new()
        } else {
            format!(" (saves about {} ms)", a.impact.est_ms)
        }
    );
    Ok(())
}

fn cmd_trace(json: bool, label: Option<String>, command: Vec<String>) -> Result<()> {
    let program = &command[0];
    let label = label.unwrap_or_else(|| {
        Path::new(program)
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or(program.clone())
    });
    let scope = trace::Scope::default();
    eprintln!("capturing the 'before' snapshot...");
    let before = trace::capture(&scope);
    eprintln!(
        "{} files, {} keys. Launching {}...",
        before.files.len(),
        before.registry.len(),
        program
    );
    let mut journal = ops::open_journal()?;
    let id = journal.begin_trace(&label, Some(&command.join(" ")), None)?;
    let snap_path = sys::data_dir()
        .join("snapshots")
        .join(format!("trace-{id}-before.json"));
    trace::save(&before, &snap_path)?;
    let status = std::process::Command::new(program)
        .args(&command[1..])
        .status()
        .with_context(|| format!("starting {program}"))?;
    eprintln!("installer exited ({status}). Installers often finish in a child process.");
    if !confirm("Has the installation fully finished?")? {
        eprintln!(
            "Run `raze trace` again when ready; the before-snapshot is kept at {}.",
            snap_path.display()
        );
        return Ok(());
    }
    eprintln!("capturing the 'after' snapshot...");
    let delta = trace::diff_against(&before, &scope);
    if let Some(name) = ops::record_trace(&mut journal, id, &delta)? {
        eprintln!("linked to {name}: uninstalling it later uses this recording");
    }
    if json {
        return print_json(&delta);
    }
    use raze_core::snapshot::ChangeKind::*;
    println!(
        "Trace #{id} \"{label}\": {} added, {} modified, {} removed.",
        delta.count(Added),
        delta.count(Modified),
        delta.count(Removed)
    );
    for c in delta.roots() {
        println!(
            "  + {:?}  {}{}",
            c.domain,
            c.path,
            c.value
                .as_deref()
                .map(|v| format!(" -> {v}"))
                .unwrap_or_default()
        );
    }
    println!("\nUndo this install later with `raze rollback {id}`.");
    Ok(())
}

fn cmd_journal(json: bool, trace: Option<i64>, limit: usize) -> Result<()> {
    let j = ops::open_journal()?;
    if let Some(t) = trace {
        let changes = j.trace_changes(t, None)?;
        if json {
            return print_json(&changes);
        }
        for (seq, c) in changes {
            println!(
                "{seq:>6}  {:?} {:?}  {}{}",
                c.kind,
                c.domain,
                c.path,
                c.value.map(|v| format!(" -> {v}")).unwrap_or_default()
            );
        }
        return Ok(());
    }
    let traces = j.traces()?;
    let ops_ = j.recent_operations(limit)?;
    if json {
        return print_json(&serde_json::json!({ "traces": traces, "operations": ops_ }));
    }
    println!("Traces");
    for t in &traces {
        println!(
            "  #{:<4} {:<32} {:>6} changes  {}",
            t.id,
            truncate(&t.label, 32),
            t.changes,
            t.started_at
        );
    }
    println!("\nOperations");
    for o in &ops_ {
        println!(
            "  #{:<4} {:<10} {:<32} {:<8} {:>10}  {}{}",
            o.id,
            o.kind,
            truncate(o.app_name.as_deref().unwrap_or(""), 32),
            o.status,
            human_bytes(o.bytes_reclaimed),
            o.started_at,
            if o.dry_run { "  dry run" } else { "" }
        );
    }
    Ok(())
}
