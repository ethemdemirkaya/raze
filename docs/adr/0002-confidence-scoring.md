# ADR 0002: Leftover confidence scoring

**Status:** accepted · 2026-12-14

## Context
Leftover detection is a judgement call. A binary "suggested / not suggested" gives users nothing
to judge risk with, and name matching alone misattributes shared vendor folders.

## Decision
Each signal is an independent probability that a candidate belongs to the app:
inside the install folder (0.97), points into it (0.93), exact name (0.82), all name tokens (0.65),
partial tokens (0.30 × overlap), display name (0.55), launches the app's executable (0.70),
publisher parent folder (0.20), publisher folder with no siblings (0.45), signer (0.25), created on
install day (0.15). They combine as a noisy-OR, `1 − Π(1 − pᵢ)`, and penalties multiply the result
(shared publisher folder × 0.3; claimed by one / several other apps × 0.45 / × 0.25).

A sibling's claim counts only if it is at least as strong in kind: another app sharing the *name*
does not outweigh an item inside *our* install folder.

A hard veto list (`leftover::is_protected`) returns 0 for system folders, profile roots and registry
roots, whatever the signals say. Depth sets two thresholds: show (80/50/30) and preselect (90/75/60).

## Consequences
Every item shows a percentage and the reasons, and the thresholds can be tuned with tests in one
place. Weights were chosen by hand against fixtures and real machines; collecting anonymised
accept/reject data is deliberately *not* done (zero telemetry).
