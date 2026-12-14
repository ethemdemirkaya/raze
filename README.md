<p align="center"><img src="assets/brand/wordmark.svg" alt="Raze" width="360"></p>

<p align="center"><b>Leave nothing standing.</b><br>
A Windows uninstaller that removes the app and every trace it left behind, shows you why each trace is there, and lets you undo any of it.</p>

<p align="center"><img src="docs/screenshots/apps.png" alt="Raze: installed apps with details panel" width="900"></p>

## What it does

- **Uninstalls properly.** Runs the vendor's uninstaller (silently if you want), waits until it has
  really finished, then scans files, folders, registry, services, scheduled tasks and startup
  entries for what it left behind.
- **Tells you how sure it is.** Every leftover has a confidence percentage and the reasons behind it.
  Items shared with other installed apps are listed but never preselected.
- **Never deletes blind.** Everything is reviewed before removal and backed up; any operation can be
  undone from the Journal. Dry runs produce the same report without touching anything.
- **Records installs.** Trace an installer with before/after snapshots and roll it back later, all
  of it or only what came after a chosen point.
- **Covers every source.** Desktop (MSI/EXE), Microsoft Store (MSIX), WinGet, Chocolatey and Scoop in
  one list. Package-managed apps uninstall through their manager.
- **Cleans the rest.** Junk files, browser caches, a privacy sweep, free-space wiping, shredding,
  duplicate finding, and a startup manager with an impact estimate per entry.
- **Stays on your machine.** Offline-first, zero telemetry, and a portable mode.

<p align="center"><img src="docs/screenshots/wizard.png" alt="Raze removal wizard: choose how deep to look for leftovers" width="900"></p>

The interface speaks **Turkish and English** (it follows the Windows language and can be switched
in the sidebar).

## Features

| | Raze |
|---|---|
| Installed apps | Search, sort by name, size, date or publisher; version, architecture, source, per-user scope |
| Uninstall depths | Safe, Moderate, Advanced: each sets where to look and how confident an item must be |
| Leftovers | Files, folders, registry keys and values, services, scheduled tasks, Run entries, shortcuts |
| Confidence | Per-item percentage with reasons; sibling-aware so shared vendor folders stay safe |
| Forced removal | For broken, half-installed or unregistered apps |
| Batch and hunter mode | Uninstall many apps in one queue; identify the app that owns any file or shortcut |
| Install tracing | Snapshot diff of files, registry, services and tasks; rollback to any journal point |
| Undo | Per-operation backups: files quarantined, keys exported, values stored byte-exact |
| Restore points | Requested before removals when running as administrator |
| Cleaner | Junk, Chromium and Firefox caches, opt-in cookies and history, privacy sweep |
| Evidence remover | Free-space wipe; shred with zero, random, DoD 3/7-pass or Gutmann |
| Startup | Enable/disable like Task Manager, with an estimated cost in milliseconds |
| Reports | Deterministic JSON and HTML for every operation, dry or real |
| Interfaces | Desktop app (Turkish and English) with real app icons, `raze` CLI with `--json`, and a terminal UI |

The full comparison with Revo Uninstaller Pro is in [docs/REVO-TEARDOWN.md](docs/REVO-TEARDOWN.md);
what Raze adds on top is in [docs/BEYOND-REVO.md](docs/BEYOND-REVO.md).

## Command line

```text
raze list --sort size                       installed apps, largest first
raze scan "Some App" --depth advanced       leftovers only, nothing removed
raze remove "Some App" --dry-run            the full plan, journaled, nothing touched
raze remove "Some App"                      uninstall, review leftovers, remove with backup
raze remove app-a app-b app-c               batch: silent uninstalls, preselected leftovers
raze force --name "Broken App" --folder "C:\Broken App"
raze hunt "C:\path\to\tray.exe"             which app owns this?
raze clean --dry-run                        junk and browser caches
raze clean --privacy                        recent items, Run history
raze startup                                autoruns ranked by impact
raze trace -- setup.exe /S                  record an install
raze rollback 3 --to 120                    undo trace #3 after change 120
raze undo 17                                restore operation #17 from its backup
raze report 17 --out report.html            export a report
raze stats                                  space reclaimed so far
raze tui                                    terminal UI (also: bare `raze`)
```

Every command accepts `--json`.

## Keyboard

| Keys | Action |
|---|---|
| `Ctrl K` | Command palette: jump anywhere or type an app name to uninstall it |
| `Ctrl 1`…`Ctrl 5` | Switch section |
| `/` | Search apps |
| `↑` `↓` | Move through the list |
| `Space` | Add the selected app to a batch |
| `Del` / `Enter` | Uninstall the selected app |
| `F5` | Reload installed apps |

## Build

Requirements: Windows 10/11 x64, Rust (stable, MSVC), Node.js 20+.

```powershell
# engine, CLI and tests
cargo test
cargo build --release -p raze-cli          # target\release\raze.exe

# desktop app
cd apps\raze-ui
npm ci
npx tauri build --no-bundle                # target\release\raze-ui.exe
npx tauri build                            # MSI and NSIS installers
```

**Portable mode:** put an empty file named `raze.portable` next to the executable. Raze then keeps
its journal and backups in `raze-data\` beside it instead of `%LOCALAPPDATA%\Raze`.

**Administrator rights** are needed for machine-wide services, other users' profiles, the Windows
temp folder, prefetch, event logs and restore points. Raze works without them and says when a task
needs them; the desktop app can relaunch itself elevated.

## Project layout

```text
crates/raze-core      platform-independent engine: scoring, scan ranking, snapshot diff,
                      journal (SQLite), shred, dedupe, reports
crates/raze-win       Windows: registry, adapters, uninstall runner, scanner, quarantine,
                      cleaners, startup, tracing, restore points
crates/raze-cli       the raze command and terminal UI
crates/raze-testkit   fake machines for tests
apps/raze-ui          Tauri v2 + React desktop app
docs/                 teardown, beyond-Revo, roadmap, design, ADRs
```

## Safety notes

- System folders, profile roots and registry roots are on a hard veto list: no score can select them.
- Shredding is honest about SSDs: wear-levelling means an overwrite is not guaranteed to reach the
  old cells. Use full-disk encryption for that threat.
- Startup impact is an estimate from what each entry launches, not a boot trace.

## License

MIT. Raze is an independent project and is not affiliated with or endorsed by VS Revo Group.
