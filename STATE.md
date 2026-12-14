# State

**Milestone:** M3, every item from the gap list shipped (see ROADMAP "Done since the first release").

**Next 3 tasks**
1. TrustedInstaller escalation service for protected leftovers.
2. Signed release builds and a portable zip in CI.
3. Tray-icon hunting.

**Risks**
- Chromium extension removal depends on the browser accepting a removed preference entry; verify after browser updates.
- Real uninstalls are still not exercised in CI.
- Release builds are unsigned.
