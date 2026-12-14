# ADR 0003: Install tracing by snapshot diff

**Status:** accepted · 2026-12-14

## Context
Real-time install monitors hook file and registry APIs or need a kernel driver for registry
callbacks. They are fragile, need privileges, and miss work done by services, scheduled tasks
or the app's first launch.

## Decision
Capture a snapshot (file metadata under install-relevant roots, registry under `HKLM\SOFTWARE`,
`HKCU\Software` and services, plus services and scheduled tasks) before and after, then diff.
Known Windows churn (prefetch, temp, Defender, shell bags, BAM) is filtered as noise. Changes are
journaled in order; rollback replays *added* items in reverse.

## Consequences
Exact, driver-free, and it captures first-run changes if the user launches the app before finishing.
It cannot show live progress (roadmap: an event view on top) and cannot restore *modified* files
because only metadata is captured (roadmap: content capture for small files).
