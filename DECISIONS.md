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
| 8 | 2026-12-14 | Restore points via PowerShell `Checkpoint-Computer`, not `SRSetRestorePointW`. | Same result, no unsafe FFI, and its errors (rate limit, protection off) come back as readable text. Raze's own backup makes the restore point a second layer, not the only one. |
| 9 | 2026-12-14 | Locked/TrustedInstaller-owned leftovers: take ownership + grant Administrators, retry, then delete-at-reboot. A TrustedInstaller-token service is deferred to the roadmap. | Covers the common cases with documented Windows tools (`takeown`, `icacls`, `MoveFileEx`) and no token manipulation. |
| 10 | 2026-12-14 | The Tauri crate is a workspace member but not a default member. | It needs `npm run build` first; plain `cargo test` stays self-contained. CI builds it in its own job. |
| 11 | 2026-12-14 | Services and tasks are driven through `sc.exe` and `schtasks.exe`; task CSV is parsed by column position. | Headers are localised (this machine is Turkish); positions are not. The SCM/Task Scheduler also enforce their own safety checks. |
| 12 | 2026-12-14 | Install tracing captures metadata only, so rollback removes what an install *added*; restoring *modified* files is on the roadmap. | Full content capture of Program Files and System32 is too slow and too large for a default. See ADR 0003. |
| 13 | 2026-12-14 | Sibling claims count only when at least as strong in kind (location vs name). | Found on a real machine with two 7-Zip versions: the old version's own folder dropped to 45%. Regression test added. |
| 14 | 2026-12-14 | UI type is Segoe UI Variable / Cascadia Mono, no web fonts. | Offline-first; native on Windows 11; zero network requests from the UI. |
| 15 | 2026-12-14 | UI simplified after owner feedback: five sections (Apps, Cleaner, Startup, Tools, History); install tracing moved into Tools; Journal and Space Reclaimed merged into History; technical app details folded away. | The first UI exposed every capability at top level and felt complicated. |
| 16 | 2026-12-14 | Real app icons: `DisplayIcon`/main exe via one batched `ExtractAssociatedIcon` call, MSIX `<Logo>` from the manifest; cached by path + mtime. | 194 of 242 apps on the dev machine get an icon; first load ~1 s, cached ~0.1 s. Apps without one get a lettered tile. |
| 17 | 2026-12-14 | Turkish and English UI, defaulting to the Windows language; engine reasons are translated in the UI by pattern. | Owner request. The engine and reports stay English so reports are stable artifacts. |
| 18 | 2026-12-14 | The removal wizard got a stepper and an illustration per step, plus visual depth cards. | Owner asked for visuals that explain each step ("ileri" flow). |
