# State

**Milestone:** M1, core engine and Windows integration.

**Next 3 tasks**
1. `raze-win`: app enumeration (registry views, per-user hives, MSIX, winget, choco, scoop).
2. `raze-win`: uninstall runner, leftover scanner, quarantine-backed removal.
3. `raze-cli`: `list`, `scan`, `remove`, `clean`, `report`.

**Risks**
- Real uninstalls cannot run in CI; scanner logic is tested against `raze-testkit` fake machines.
- Tauri build time on CI.
