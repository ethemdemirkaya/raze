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

## Next

- **TrustedInstaller escalation service** for protected leftovers that refuse ownership transfer.
- **Signed release builds** in CI and a portable zip with `raze.portable`.
- **Tray icon hunting**: resolve notification-area icons to their process.
- **Live registry events** during tracing (registry change notifications), next to the file feed.

## Later

- A curated, versioned set of install logs for popular apps (needs real recordings and a review process).
- Startup impact from Windows' own boot diagnostics when available, falling back to the estimate.
- Content capture for small modified files, so rollback can restore what an install changed.
- Bulk report export from History for audits.
