<p align="center">
  <img src="assets/brand/banner.png" alt="Raze: leave nothing standing" width="100%">
</p>

<p align="center">
  <a href="https://github.com/ethemdemirkaya/raze/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/ethemdemirkaya/raze/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0b0b0f?logo=windows&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-0b0b0f?logo=rust&logoColor=white">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-0b0b0f?logo=tauri&logoColor=white">
  <img alt="Zero telemetry" src="https://img.shields.io/badge/telemetry-none-e5484d">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-0b0b0f"></a>
</p>

<p align="center">
  <b>Raze</b> removes Windows apps <i>and every trace they leave behind</i>: files, folders, registry keys,<br>
  services, scheduled tasks and startup entries. It tells you why each trace is there, and every removal can be undone.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#why-raze">Why Raze</a> ·
  <a href="#features">Features</a> ·
  <a href="#how-raze-decides-what-a-leftover-is">How it decides</a> ·
  <a href="#command-line">CLI</a> ·
  <a href="#build-from-source">Build</a>
</p>

<br>

<p align="center"><img src="docs/screenshots/overview.png" alt="Raze overview: space to clean, drives, startup cost and the largest apps" width="92%"></p>

## Why Raze

Every uninstaller promises to "remove leftovers". Few tell you **what** they will delete, **why** they think it
belongs to the app, or how to **get it back** when they are wrong. Raze is built around those three questions.

- **It explains itself.** Every leftover carries a confidence score and the reasons behind it ("inside the app's
  install folder", "launches one of the app's executables", "also matches 2 other installed apps").
- **It is careful by default.** Items that another installed app also claims are shown but never preselected.
  Windows folders, profile roots, registry roots and Store packages are on a hard veto list no score can override.
- **It can undo anything it removed.** Files go to a quarantine, keys are exported, values are saved byte-for-byte,
  tasks are saved as XML. One click in History puts them back, with or without System Restore.
- **It waits for the real finish.** Uninstallers that relaunch themselves from `%TEMP%` (NSIS, Inno) are followed
  through their whole process tree, so the leftover scan never races the uninstaller.
- **It is yours.** No account, no network calls, no telemetry. A portable mode keeps everything next to the exe.

## Features

<table>
<tr>
<td width="50%"><img src="docs/screenshots/wizard.png" alt="Removal wizard"></td>
<td width="50%"><img src="docs/screenshots/apps.png" alt="Apps table with details"></td>
</tr>
<tr>
<td><b>Guided removal.</b> Four steps: prepare, run the vendor's uninstaller, review leftovers, done. Pick how deep to
look: Safe, Recommended or Deep. Silent mode for MSI, Inno and NSIS.</td>
<td><b>Every app, one list.</b> Desktop (MSI/EXE), Microsoft Store, WinGet, Chocolatey and Scoop, with real icons,
size, publisher and install date. Batch uninstall, CSV/JSON export.</td>
</tr>
<tr>
<td><img src="docs/screenshots/cleaner.png" alt="Cleaner"></td>
<td><img src="docs/screenshots/startup.png" alt="Startup manager"></td>
</tr>
<tr>
<td><b>Cleaner that shows its work.</b> Temp files, crash dumps, caches, browser data, a privacy sweep and your own
folders. Each target is measured on its own, in parallel, and only what you select is removed. Can run on a
schedule.</td>
<td><b>Startup with a price tag.</b> Run keys, startup folders, logon and boot tasks (read from their real triggers)
and auto-start services, each with an estimated cost in milliseconds. Toggles match Task Manager; entries can also
be delayed, deleted (with undo) or added.</td>
</tr>
<tr>
<td><img src="docs/screenshots/extensions.png" alt="Browser extensions"></td>
<td><img src="docs/screenshots/history.png" alt="History with undo"></td>
</tr>
<tr>
<td><b>Tools for the stubborn cases.</b> Click any window (or pick a tray or background program) to find the app
behind it, scan for orphaned leftovers, force-remove broken installs (even TrustedInstaller-owned files), browser
extensions (Chrome, Edge, Brave, Vivaldi, Firefox), shred, free-space wipe, duplicate finder.</td>
<td><b>History you can undo.</b> Every operation is journaled with a report and a backup, grouped by day and
searchable. Restore in one click; old backups are purged after the retention you choose.</td>
</tr>
</table>

**Also:** install tracing with a live file feed (record an installer, roll the whole install back later, or export the
recording so another PC can use it), a `Ctrl K` command palette, full keyboard control, Turkish and English,
System / Light / Dark themes with Windows contrast-theme support, a light memory footprint (about 100 MB open,
about 40 MB minimised), and a terminal UI.

<p align="center"><img src="docs/screenshots/confirm.png" alt="Raze's own confirmation dialog" width="70%"></p>

## How Raze decides what a leftover is

Raze collects candidates (folders and files named like the app, registry keys under `Software`, services and tasks
that point into the install folder, startup entries, MRU and firewall values in Deep mode) and scores each one
against the app being removed **and every other installed app**:

| Signal | Weight |
|---|---|
| The app's own uninstall entry | proof |
| Inside the app's install folder | 0.97 |
| Points into the install folder (service, task, Run value) | 0.93 |
| Name matches the app exactly | 0.82 |
| Launches one of the app's executables | 0.70 |
| Name contains every word of the app's name | 0.65 |
| Publisher folder with no other app from that publisher | 0.45 |
| Signed by the publisher / created on install day | 0.25 / 0.15 |

Signals combine as a noisy-OR, so two weak hints add up without beating a strong one. If another installed app
matches an item better, the item is dropped. If it matches equally, the item is shown but not selected. Anything
75% or above is preselected; anything uncertain sits in a closed "Not sure" section. If you traced the app's
installation, everything recorded is treated as certain.

## Install

Raze runs on **Windows 10 and 11** on **x64, ARM64 and x86 (32-bit)** processors, and asks for administrator rights
when it starts, like other uninstallers.

Download the latest build from **[Releases](https://github.com/ethemdemirkaya/raze/releases/latest)**:

| File | What it is |
|---|---|
| `Raze_<version>_<arch>-setup.exe` | Installer (per-machine, with Start menu entry and uninstaller) |
| `Raze_<version>_<arch>_en-US.msi` | The same as an MSI, for managed deployment |
| `raze-<version>-portable-<arch>.zip` | No install: the app, the `raze` CLI and the portable marker |

`<arch>` is `x64` for most PCs, `arm64` for Arm laptops (Snapdragon) and `x86` for 32-bit Windows. Not sure?
Settings → System → About → System type.

The builds are not code-signed yet, so Windows SmartScreen may say it "protected your PC". Choose **More info →
Run anyway**, or [build from source](#build-from-source) if you prefer.

**Portable mode:** put an empty file named `raze.portable` next to `raze-ui.exe`. Journal, backups and settings then
live in `raze-data\` beside it.

## Command line

Everything in the app is also scriptable. Every command accepts `--json`.

```text
raze list --sort size --csv             installed apps, largest first, as CSV
raze scan "Some App" --depth advanced   leftovers only, nothing removed
raze remove "Some App" --dry-run        the full plan, journaled, nothing touched
raze remove app-a app-b app-c           batch: silent uninstalls, preselected leftovers
raze force --name "Broken App" --folder "C:\Broken App"
raze hunt "C:\path\to\tray.exe"         which app owns this file?
raze clean --dry-run                    junk and browser caches
raze startup                            autoruns ranked by impact
raze extensions                         browser extensions in every profile
raze trace -- setup.exe /S              record an install
raze rollback 3 --to 120                undo trace #3 after change 120
raze log export 3 --name "App" out.json share a recording as a portable log
raze undo 17                            restore operation #17 from its backup
raze tui                                terminal UI (also: bare `raze`)
```

## Keyboard

| Keys | Action |
|---|---|
| `Ctrl K` | Command palette: jump anywhere or type an app name to uninstall it |
| `Ctrl 1` … `Ctrl 7` | Switch section |
| `/` | Search apps |
| `↑` `↓` · `Enter` / `Del` · `Space` · `Esc` | Move · uninstall · add to batch · close details |

## Build from source

Requirements: Windows 10/11 x64, [Rust](https://rustup.rs) (stable, MSVC), [Node.js](https://nodejs.org) 20+.

```powershell
git clone https://github.com/ethemdemirkaya/raze
cd raze

# engine, CLI and tests
cargo test
cargo build --release -p raze-cli          # target\release\raze.exe

# desktop app
cd apps\raze-ui
npm ci
npx tauri build --no-bundle                # target\release\raze-ui.exe
npx tauri build                            # MSI and NSIS installers
```

<details>
<summary><b>Project layout</b></summary>

```text
crates/raze-core      platform-independent engine: scoring, scan ranking, snapshot diff,
                      SQLite journal, shred, dedupe, deterministic reports
crates/raze-win       Windows: registry, package managers, uninstaller runner, scanner,
                      quarantine and undo, cleaners, startup, tracing, icons, extensions
crates/raze-cli       the raze command and terminal UI
crates/raze-testkit   fake machines for tests
apps/raze-ui          Tauri 2 + React desktop app
docs/                 design, roadmap, ADRs, comparison with Revo Uninstaller
```

Design notes live in [docs/DESIGN.md](docs/DESIGN.md), decisions in [DECISIONS.md](DECISIONS.md) and
[docs/adr](docs/adr), and the feature comparison in [docs/REVO-TEARDOWN.md](docs/REVO-TEARDOWN.md) and
[docs/BEYOND-REVO.md](docs/BEYOND-REVO.md).
</details>

## Safety notes

- Raze never removes anything you have not reviewed, except in batch mode, where only preselected (≥ 75%) items go.
- Shredding is honest about SSDs: wear-levelling means an overwrite cannot be guaranteed to reach the old cells.
  Use full-disk encryption for that threat.
- Startup impact is an estimate from what each entry launches, not a boot trace.
- Browser extensions are removed only while the browser is closed; synced extensions can return from your account.

## Roadmap

Signed releases and live registry events during tracing are next. See [docs/ROADMAP.md](docs/ROADMAP.md).

## Contributing

Issues and pull requests are welcome. Before a PR: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`,
`cargo test`, and `npm run build` in `apps/raze-ui`. Leftover-detection changes need a test in
`crates/raze-core/src/scan.rs` or `scoring.rs` that shows the case they fix.

## License

[MIT](LICENSE). Raze is an independent project and is not affiliated with or endorsed by VS Revo Group.
Illustrations in `assets/illustrations` were generated for this project.
