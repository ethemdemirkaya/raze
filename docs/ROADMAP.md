# Roadmap

Ordered by user value. Items marked MVP in `BEYOND-REVO.md` have their full version here.

## Next

- **Live trace view.** Stream file events (`ReadDirectoryChangesW`) and registry change
  notifications during a trace, so users see what the installer is doing; keep the snapshot diff as
  the source of truth.
- **Hunter crosshair.** Drag a target onto any window or tray icon; resolve the window's process
  image and feed it to `apps::owner_of`.
- **TrustedInstaller escalation service.** A short-lived service that runs removal of protected
  leftovers under the TrustedInstaller token, for the cases where ownership transfer is refused.
- **Signed release builds.** Authenticode signing in CI and a portable zip with `raze.portable`.

## Later

- **Install log library.** Curated, versioned traces of popular installers so leftover removal can
  be trace-driven for apps the user did not trace.
- **Browser extension manager.** List and remove extensions across Chromium profiles and Firefox.
- **Office MRU cleaner.**
- **Startup impact from real data.** Read Windows' own boot performance diagnostics
  (`Microsoft-Windows-Diagnostics-Performance`) when available, and fall back to the heuristic.
- **Snapshot content capture for rollback of modified files.** Today rollback removes what an
  install added; restoring files it *modified* needs their previous content.
- **Localisation.** Strings are already centralised in views; Turkish first.
- **Bulk report export** from the journal for audits.

## Ideas parked

- Leftover heuristics learned from users' accept/reject decisions, kept local.
- Scheduled junk cleaning.
