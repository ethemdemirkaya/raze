# Decisions

Running log of judgement calls. Significant architectural ones also get an ADR in `docs/adr/`.

| # | Date | Decision | Why |
|---|------|----------|-----|
| 1 | 2026-12-14 | Name is **Raze**; `ethemdemirkaya/raze` was free. | Spec default. |
| 2 | 2026-12-14 | Revo Uninstaller Pro is studied from its public documentation and observable behaviour only. No decompiling, no disassembly, no copying of strings or assets. | Respects its EULA and keeps Raze's code and copy fully original. |
| 3 | 2026-12-14 | The REA and rust-anything agent skills were cloned and read but are not used. | REA targets decompiling shipped binaries (excluded by #2). rust-anything ports existing source to Rust; Raze is greenfield Rust with nothing to port. |
| 4 | 2026-12-14 | The brand/visual spec in the original brief (palette, Codex imagegen prompts) is dropped at the owner's request. Visual identity is designed in-repo; see `docs/DESIGN.md`. | Owner instruction. |
| 5 | 2026-12-14 | Registry access via the `winreg` crate; services, restore points and shell via `windows-rs`. | `winreg` covers views (WOW64), hive loading and enumeration with far less unsafe code; `windows-rs` covers everything else. |
| 6 | 2026-12-14 | Leftover confidence uses a noisy-OR over independent signals plus multiplicative penalties, with a hard veto list for protected locations. | Explainable (every signal is a reason string), monotone, and easy to tune with tests. See ADR 0002. |
| 7 | 2026-12-14 | Nothing is deleted outright: files are moved to a per-operation quarantine and registry keys are exported to `.reg` before removal. Undo restores from there. | One-click undo without depending on VSS being enabled. A restore point is still requested when running elevated. |
