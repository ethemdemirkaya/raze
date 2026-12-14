-- Raze journal, schema v1.
CREATE TABLE IF NOT EXISTS operations (
    id              INTEGER PRIMARY KEY,
    kind            TEXT    NOT NULL,           -- uninstall | forced | clean | privacy | shred | trace | rollback
    app_id          TEXT,
    app_name        TEXT,
    started_at      TEXT    NOT NULL,           -- RFC 3339, UTC
    finished_at     TEXT,
    status          TEXT    NOT NULL,           -- running | ok | partial | failed | undone
    dry_run         INTEGER NOT NULL DEFAULT 0,
    bytes_reclaimed INTEGER NOT NULL DEFAULT 0,
    items_removed   INTEGER NOT NULL DEFAULT 0,
    backup_dir      TEXT,
    report_json     TEXT
);
CREATE INDEX IF NOT EXISTS operations_app ON operations(app_id);

-- An install trace session: one row per traced installer run.
CREATE TABLE IF NOT EXISTS traces (
    id          INTEGER PRIMARY KEY,
    app_id      TEXT,
    label       TEXT    NOT NULL,
    command     TEXT,
    started_at  TEXT    NOT NULL,
    finished_at TEXT
);

-- Every change a trace observed. Rollback replays these in reverse.
CREATE TABLE IF NOT EXISTS trace_changes (
    id        INTEGER PRIMARY KEY,
    trace_id  INTEGER NOT NULL REFERENCES traces(id) ON DELETE CASCADE,
    seq       INTEGER NOT NULL,
    domain    TEXT    NOT NULL,
    change    TEXT    NOT NULL,
    path      TEXT    NOT NULL,
    value     TEXT
);
CREATE INDEX IF NOT EXISTS trace_changes_trace ON trace_changes(trace_id, seq);
