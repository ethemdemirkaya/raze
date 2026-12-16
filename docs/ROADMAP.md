# Roadmap

## Done since the first release

- Live file feed during install tracing; traces auto-link to the app they installed and drive its uninstall.
- Install log library: export traces as portable logs, import them, use them on uninstall.
- Hunter: click any window to identify its program.
- Browser extension manager (Chrome, Edge, Brave, Vivaldi, Firefox).
- Office recent-files cleaner.
- Startup: scheduled tasks are read from their real logon/boot triggers.
- Settings: default depth, silent uninstall, all-user scan, restore points, backup retention.
- Desktop app runs elevated (requireAdministrator), like other uninstallers.
- Export the app list as CSV or JSON; Turkish terminal UI.
- Parallel size measurement; the cleaner fills in per target.
- Forced removal takes ownership natively (owner and full control for Administrators, recursive) for files,
  folders and registry keys owned by TrustedInstaller; works on non-English Windows.
- Hunter lists running programs, so tray-only and background apps can be found and uninstalled.
- Orphaned leftover scan: folders and settings no installed app owns.
- Startup entries can be deleted (with undo), delayed, or added.
- Cleaner: your own folders (with an age filter) and scheduled cleaning.
- History search and filters; first-run onboarding; System / Light / Dark theme; Windows contrast themes.
- Install tracing shows snapshot progress; the pending snapshot waits on disk instead of in memory.
- Lighter on memory: about 100 MB while open and about 40 MB minimised (WebView2 tuned, memory released on minimise).

## Next

- **Signed release builds** in CI (code signing, so SmartScreen stops warning).
- **Live registry events** during tracing (registry change notifications), next to the file feed.

## Later

- A curated, versioned set of install logs for popular apps (needs real recordings and a review process).
- Startup impact from Windows' own boot diagnostics when available, falling back to the estimate.
- Content capture for small modified files, so rollback can restore what an install changed.
- Bulk report export from History for audits.
