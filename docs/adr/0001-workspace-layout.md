# ADR 0001: Workspace layout

**Status:** accepted · 2026-12-14

## Context
Raze needs a desktop UI, a CLI and a TUI over the same engine, and most of the engine's
decisions (what is a leftover, how confident are we, what changed) must be testable without
touching a real Windows machine.

## Decision
- `raze-core`: platform-independent logic (models, scoring, scan ranking, snapshot diff, journal,
  shred, dedupe, reports). Pure Rust plus SQLite. Tested against fake machines.
- `raze-win`: everything that touches Windows (registry, services, tasks, package managers,
  quarantine, cleaners). Compiled only on Windows.
- `raze-cli`: the `raze` binary, including the TUI.
- `apps/raze-ui/src-tauri`: Tauri v2 bridge, thin commands over `raze-win`.
- `raze-testkit`: fake-machine fixtures.
- An `ops` module in `raze-win` holds flows shared by CLI and UI, so both behave identically.

The UI crate is a workspace member but not a default member: it needs the web frontend built first,
so plain `cargo test` stays fast and self-contained.

## Consequences
New front ends call `ops` and get journaling, backups and reports for free. Logic that needs a
decision lives in `raze-core` and gets a unit test.
