# State

**Milestone:** M2, polish and verification. M1 (engine, Windows layer, CLI/TUI, desktop app, docs, CI) is done.

**Next 3 tasks**
1. Live trace event view (ReadDirectoryChangesW) on top of the snapshot diff.
2. Hunter crosshair: drag onto a window/tray icon to resolve its process image.
3. Hands-on pass against the current Revo trial to confirm the *(verify)* items in `docs/REVO-TEARDOWN.md`.

**Risks**
- Real uninstalls are not exercised in CI; scanner logic is covered by fake-machine tests and was
  checked read-only against a real machine (175 registry apps, 242 with packages).
- Confidence weights are hand-tuned; more real-machine fixtures would harden them.
- Release builds are unsigned until signing is set up (ROADMAP).
