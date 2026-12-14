# Revo Uninstaller Pro: functional teardown

Revo Uninstaller Pro is the benchmark Raze is measured against. This document describes what it
*does*, as a user sees it, so Raze can match it and then improve on it.

**Method.** Built from Revo's public product pages, help documentation and widely published
behaviour. No binary was decompiled or disassembled, and no strings, icons or layouts were copied
(see `DECISIONS.md` #2). A hands-on pass against the current trial is still open; where this
document describes behaviour that should be confirmed hands-on, it says *(verify)*.

## 1. Screens and areas

| Area | What it does |
|---|---|
| **Uninstaller** (main list) | All installed desktop programs with icon, name, size, version, install date, company. Details and icon views, grouping, a search box, and a side panel with per-program info. |
| **Windows Apps** | Store / UWP packages in a separate list with the same uninstall-plus-scan flow. |
| **Traced Programs** | Programs whose installation was recorded by the real-time install monitor. Uninstalls replay the recorded log. |
| **Logs Database** | Vendor-provided install logs for popular programs, so leftover removal can be log-driven even when the user did not trace the install. |
| **Forced Uninstall** | Removes broken, half-installed or unlisted programs: the user gives a name and/or a file or folder; Revo scans for traces. |
| **Quick / Multiple Uninstall** | Uninstall several programs in a queue with less interaction. |
| **Hunter Mode** | A floating target the user drops on a window, desktop icon or tray icon to identify the owning program and act on it. |
| **Install Monitor** | Real-time tracing of an installer's file and registry changes. |
| **Autorun Manager** | Programs that start with Windows, with enable/disable. |
| **Junk Files Cleaner** | Temporary and junk file types across drives. |
| **Browsers Cleaner** | Cache, history, cookies for common browsers. |
| **MS Office Cleaner** | Most-recently-used lists of Office applications. |
| **Windows Cleaner** | Windows-level traces: recent documents, run history, temp, recycle bin. |
| **Evidence Remover** | Overwrites free space so deleted files cannot be recovered. |
| **Unrecoverable Delete** | Overwrites and deletes chosen files and folders. |
| **Backup Manager** | Lists backups of removed registry keys and files, with restore. |
| **History** | Log of operations performed. |
| **Options** | Language, views, scan defaults, backup location, restore point behaviour. |

## 2. The uninstall flow

1. **Restore point.** Before running anything, Revo creates a system restore point (configurable).
2. **Built-in uninstaller.** Revo runs the program's own uninstaller and waits for it.
3. **Scan.** The user picks a scanning mode, then Revo searches for leftovers.
4. **Registry leftovers.** Shown first, as a tree. Bold items are proposed for removal; the user ticks
   what to delete.
5. **File leftovers.** Folders and files shown next, same model.
6. **Finish.** Removed items are backed up (registry export and file copy) for later restore.

### The three scanning modes

| Mode | Behaviour (as documented) |
|---|---|
| **Safe** | Standard registry and disk scan for leftovers that are safe to delete. Fastest. |
| **Moderate** | Safe scan plus an extended search for common install locations and registry entries. The default. |
| **Advanced** | Moderate plus a deep search of the registry and disk. Slowest; finds the most but needs the most review. |

## 3. Leftover-trace algorithm (as observed)

Revo does not publish its algorithm. From its documented behaviour and results:

- **Inputs:** the program's uninstall entry: display name, publisher, install location, uninstall
  command, and the folder the uninstaller ran from.
- **Name-based search:** registry hives (`HKLM\SOFTWARE`, its WOW6432Node view, `HKCU\Software`,
  class registrations) and filesystem roots (Program Files, ProgramData, AppData) are searched for keys
  and folders whose names match the program name or publisher.
- **Path-based search:** registry values whose data references the install location.
- **Escalation by mode:** the deeper modes widen the set of locations and loosen name matching.
- **Presentation:** a binary proposal (bold = suggested) rather than a graded confidence. There is
  no per-item explanation of *why* an item was proposed. *(verify)*

## 4. Safety model

- System restore point before uninstalling.
- Backup of everything removed, restorable from the Backup Manager.
- A built-in list of system locations it will not propose. *(verify scope)*
- The user reviews and selects every leftover; nothing is removed silently in the normal flow.

## 5. Feature parity matrix

Status: **Shipped** = in Raze today. **MVP** = shipped with a documented limitation.
**Roadmap** = planned, see `docs/ROADMAP.md`. **Different** = solved another way, explained.

| Revo feature | Raze | Status | Notes |
|---|---|---|---|
| Installed programs list | Apps view, `raze list` | Shipped | Search, sort by name/size/date/publisher, version, arch, source, scope. |
| Windows/Store apps | MSIX adapter in the same list | Shipped | One pipeline instead of a separate screen. |
| Built-in uninstaller run | `uninstall::run` | Shipped | Waits for the uninstall entry to disappear, not just process exit. |
| Safe / Moderate / Advanced | Same three depths | Shipped | Depth sets both *where* we look and the confidence threshold. |
| Leftover registry scan | Registry candidates + scoring | Shipped | |
| Leftover file scan | Filesystem candidates + scoring | Shipped | |
| Services, scheduled tasks | Included at Moderate+ | Shipped | Removed via the SCM and Task Scheduler, not raw registry deletes. |
| Restore point | `restore::create` | Shipped | Requested when elevated; Raze's own backup is always taken regardless. |
| Backup Manager | Journal + backups | Shipped | Undo per operation, purge per operation. |
| History | Journal | Shipped | With a stored report for every operation. |
| Install Monitor (real-time) | Snapshot diff tracing + live file feed | Shipped | File changes stream live during the install; the exact result comes from before/after snapshots, which catch every change whichever process made it. |
| Traced Programs uninstall | Linked traces + rollback | Shipped | A trace is linked to the app it installed; uninstalling that app uses the recording. Roll back to any journal point. |
| Logs Database | Install log library | Shipped (format and engine) | Traces export as portable logs with folder tokens; imported logs drive leftover removal for matching apps. Raze ships no curated logs of its own. |
| Forced Uninstall | `raze force`, Tools → Forced removal | Shipped | |
| Quick / Multiple Uninstall | Batch (`raze remove a b c`, checkbox batch in UI) | Shipped | |
| Hunter Mode | Tools → Hunter, `raze hunt` | Shipped | Click any window to identify its program, or pick a file or shortcut. Tray icons belong to Explorer and cannot be resolved. |
| Autorun Manager | Startup view | Shipped | Plus an impact estimate per entry. |
| Junk Files Cleaner | Cleaner → Junk | Shipped | |
| Browsers Cleaner | Cleaner → Browsers | Shipped | Chromium family and Firefox. |
| MS Office Cleaner | Cleaner → Privacy → Office recent files | Shipped | |
| Windows Cleaner | Cleaner → Privacy sweep | Shipped | |
| Evidence Remover | Wipe free space | Shipped | Uses Windows' own `cipher /w`. |
| Unrecoverable Delete | Shred | Shipped | Zero, random, DoD 3/7, Gutmann. |
| Browser extension removal | Tools → Browser extensions, `raze extensions` | Shipped | Chrome, Edge, Brave, Vivaldi, Firefox; backed up and undoable. |
| Command line | `raze` CLI | Shipped | Plus JSON output on every command. |
| Portable edition | `raze.portable` marker | Shipped | |
| Multi-user | Other users' hives and profiles | Shipped | Profiles need elevation. |
| Dark UI | System light/dark | Shipped | |
| Windows Tools links | — | Not planned | Out of scope for a removal tool. |
