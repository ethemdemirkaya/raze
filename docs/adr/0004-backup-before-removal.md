# ADR 0004: Back up every removal, undo per operation

**Status:** accepted · 2026-12-14

## Context
System Restore is often disabled, is rate-limited (one point per type per 24 h by default), and
rolls back the whole machine rather than one uninstall.

## Decision
Each operation gets `<data>\backups\<op-id>\` with a manifest. Files and folders are moved there
(rename on the same volume, copy + delete otherwise); keys and services are exported with
`reg export`; single values are stored with exact type and bytes; tasks are exported as XML.
`undo` replays the manifest in reverse and refuses to overwrite anything that has reappeared.
A restore point is still requested when elevated, as a second layer.

## Consequences
One-click undo that works on every machine. Backups use disk space until purged; the Journal
shows their size and offers purge per operation.
