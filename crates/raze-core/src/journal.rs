//! Install Journal: SQLite provenance for every trace and every operation Raze performs.

use std::path::Path;

use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::snapshot::{Change, ChangeKind, Domain};
use crate::Result;

/// Ordered list of migrations. Append only: never edit one that has shipped.
const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_init.sql")];

pub struct Journal {
    conn: Connection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub id: i64,
    pub kind: String,
    pub app_id: Option<String>,
    pub app_name: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: String,
    pub dry_run: bool,
    pub bytes_reclaimed: u64,
    pub items_removed: u64,
    pub backup_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceSummary {
    pub id: i64,
    pub app_id: Option<String>,
    pub label: String,
    pub command: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub changes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceStats {
    pub lifetime_bytes: u64,
    pub operations: u64,
    pub items_removed: u64,
    /// (app name, bytes) sorted by bytes, largest first.
    pub by_app: Vec<(String, u64)>,
    /// (`YYYY-MM`, bytes), oldest first.
    pub by_month: Vec<(String, u64)>,
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn enum_str<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn parse_enum<T: for<'de> Deserialize<'de>>(s: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(s.to_string())).ok()
}

impl Journal {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| crate::Error::io(parent, e))?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            conn.execute_batch(sql)?;
            conn.pragma_update(None, "user_version", (i + 1) as i64)?;
        }
        Ok(Journal { conn })
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    // ---- operations -------------------------------------------------------------------------

    pub fn begin_operation(
        &self,
        kind: &str,
        app_id: Option<&str>,
        app_name: Option<&str>,
        dry_run: bool,
        backup_dir: Option<&str>,
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO operations (kind, app_id, app_name, started_at, status, dry_run, backup_dir)
             VALUES (?1, ?2, ?3, ?4, 'running', ?5, ?6)",
            params![kind, app_id, app_name, now(), dry_run as i64, backup_dir],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn finish_operation(
        &self,
        id: i64,
        status: &str,
        bytes_reclaimed: u64,
        items_removed: u64,
        report_json: Option<&str>,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE operations SET finished_at = ?2, status = ?3, bytes_reclaimed = ?4,
             items_removed = ?5, report_json = ?6 WHERE id = ?1",
            params![
                id,
                now(),
                status,
                bytes_reclaimed as i64,
                items_removed as i64,
                report_json
            ],
        )?;
        Ok(())
    }

    pub fn set_status(&self, id: i64, status: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE operations SET status = ?2 WHERE id = ?1",
            params![id, status],
        )?;
        Ok(())
    }

    pub fn operation(&self, id: i64) -> Result<Option<Operation>> {
        Ok(self
            .conn
            .query_row(
                &format!("{OP_SELECT} WHERE id = ?1"),
                [id],
                row_to_operation,
            )
            .optional()?)
    }

    pub fn operation_report(&self, id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT report_json FROM operations WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    pub fn recent_operations(&self, limit: usize) -> Result<Vec<Operation>> {
        let mut stmt = self
            .conn
            .prepare(&format!("{OP_SELECT} ORDER BY id DESC LIMIT ?1"))?;
        let rows = stmt.query_map([limit as i64], row_to_operation)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Space Reclaimed dashboard numbers. Dry runs and failures do not count.
    pub fn space_stats(&self) -> Result<SpaceStats> {
        let real = "dry_run = 0 AND status IN ('ok', 'partial')";
        let (lifetime_bytes, operations, items_removed): (i64, i64, i64) = self.conn.query_row(
            &format!(
                "SELECT COALESCE(SUM(bytes_reclaimed),0), COUNT(*), COALESCE(SUM(items_removed),0)
                 FROM operations WHERE {real}"
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT COALESCE(app_name, kind), SUM(bytes_reclaimed) AS b FROM operations
             WHERE {real} GROUP BY 1 HAVING b > 0 ORDER BY b DESC, 1 ASC"
        ))?;
        let by_app = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
            })?
            .collect::<std::result::Result<_, _>>()?;
        let mut stmt = self.conn.prepare(&format!(
            "SELECT substr(started_at, 1, 7), SUM(bytes_reclaimed) FROM operations
             WHERE {real} GROUP BY 1 ORDER BY 1 ASC"
        ))?;
        let by_month = stmt
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(SpaceStats {
            lifetime_bytes: lifetime_bytes as u64,
            operations: operations as u64,
            items_removed: items_removed as u64,
            by_app,
            by_month,
        })
    }

    // ---- install traces ---------------------------------------------------------------------

    pub fn begin_trace(
        &self,
        label: &str,
        command: Option<&str>,
        app_id: Option<&str>,
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO traces (label, command, app_id, started_at) VALUES (?1, ?2, ?3, ?4)",
            params![label, command, app_id, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Append changes to a trace in one transaction. Sequence numbers continue from the last one.
    pub fn record_changes(&mut self, trace_id: i64, changes: &[Change]) -> Result<()> {
        let tx = self.conn.transaction()?;
        let mut seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), -1) FROM trace_changes WHERE trace_id = ?1",
            [trace_id],
            |r| r.get(0),
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO trace_changes (trace_id, seq, domain, change, path, value)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for c in changes {
                seq += 1;
                stmt.execute(params![
                    trace_id,
                    seq,
                    enum_str(&c.domain),
                    enum_str(&c.kind),
                    c.path,
                    c.value
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn finish_trace(&self, trace_id: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE traces SET finished_at = ?2 WHERE id = ?1",
            params![trace_id, now()],
        )?;
        Ok(())
    }

    pub fn link_trace(&self, trace_id: i64, app_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE traces SET app_id = ?2 WHERE id = ?1",
            params![trace_id, app_id],
        )?;
        Ok(())
    }

    pub fn traces(&self) -> Result<Vec<TraceSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.id, t.app_id, t.label, t.command, t.started_at, t.finished_at,
                    (SELECT COUNT(*) FROM trace_changes c WHERE c.trace_id = t.id)
             FROM traces t ORDER BY t.id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(TraceSummary {
                id: r.get(0)?,
                app_id: r.get(1)?,
                label: r.get(2)?,
                command: r.get(3)?,
                started_at: r.get(4)?,
                finished_at: r.get(5)?,
                changes: r.get::<_, i64>(6)? as u64,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Changes recorded by a trace, in the order they were observed.
    /// With `upto_seq`, only changes up to and including that journal point.
    pub fn trace_changes(
        &self,
        trace_id: i64,
        upto_seq: Option<i64>,
    ) -> Result<Vec<(i64, Change)>> {
        let mut stmt = self.conn.prepare(
            "SELECT seq, domain, change, path, value FROM trace_changes
             WHERE trace_id = ?1 AND seq <= ?2 ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![trace_id, upto_seq.unwrap_or(i64::MAX)], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (seq, domain, change, path, value) = row?;
            let (Some(domain), Some(kind)) = (
                parse_enum::<Domain>(&domain),
                parse_enum::<ChangeKind>(&change),
            ) else {
                continue;
            };
            out.push((
                seq,
                Change {
                    domain,
                    kind,
                    path,
                    value,
                },
            ));
        }
        Ok(out)
    }

    /// The undo plan to roll a trace back to journal point `to_seq` (exclusive):
    /// every change *after* that point, newest first. `None` undoes the whole trace.
    pub fn rollback_plan(&self, trace_id: i64, to_seq: Option<i64>) -> Result<Vec<Change>> {
        let keep_upto = to_seq.unwrap_or(-1);
        let mut all = self.trace_changes(trace_id, None)?;
        all.retain(|(seq, _)| *seq > keep_upto);
        all.reverse();
        Ok(all.into_iter().map(|(_, c)| c).collect())
    }
}

const OP_SELECT: &str = "SELECT id, kind, app_id, app_name, started_at, finished_at, status,
    dry_run, bytes_reclaimed, items_removed, backup_dir FROM operations";

fn row_to_operation(r: &rusqlite::Row<'_>) -> rusqlite::Result<Operation> {
    Ok(Operation {
        id: r.get(0)?,
        kind: r.get(1)?,
        app_id: r.get(2)?,
        app_name: r.get(3)?,
        started_at: r.get(4)?,
        finished_at: r.get(5)?,
        status: r.get(6)?,
        dry_run: r.get::<_, i64>(7)? != 0,
        bytes_reclaimed: r.get::<_, i64>(8)? as u64,
        items_removed: r.get::<_, i64>(9)? as u64,
        backup_dir: r.get(10)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str) -> Change {
        Change {
            domain: Domain::File,
            kind: ChangeKind::Added,
            path: path.into(),
            value: None,
        }
    }

    #[test]
    fn migrations_apply_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("j.db");
        assert_eq!(Journal::open(&path).unwrap().schema_version().unwrap(), 1);
        assert_eq!(Journal::open(&path).unwrap().schema_version().unwrap(), 1);
    }

    #[test]
    fn space_stats_ignore_dry_runs_and_failures() {
        let j = Journal::in_memory().unwrap();
        let a = j
            .begin_operation("uninstall", Some("x"), Some("Foo"), false, None)
            .unwrap();
        j.finish_operation(a, "ok", 1000, 3, None).unwrap();
        let b = j
            .begin_operation("uninstall", Some("y"), Some("Bar"), true, None)
            .unwrap();
        j.finish_operation(b, "ok", 5000, 9, None).unwrap();
        let c = j.begin_operation("clean", None, None, false, None).unwrap();
        j.finish_operation(c, "failed", 7000, 1, None).unwrap();
        let d = j
            .begin_operation("uninstall", Some("x"), Some("Foo"), false, None)
            .unwrap();
        j.finish_operation(d, "partial", 500, 1, None).unwrap();

        let s = j.space_stats().unwrap();
        assert_eq!(s.lifetime_bytes, 1500);
        assert_eq!(s.operations, 2);
        assert_eq!(s.items_removed, 4);
        assert_eq!(s.by_app, vec![("Foo".to_string(), 1500)]);
        assert_eq!(s.by_month.len(), 1);
    }

    #[test]
    fn rollback_plan_is_reverse_and_respects_journal_points() {
        let mut j = Journal::in_memory().unwrap();
        let t = j
            .begin_trace("setup.exe", Some("setup.exe /S"), None)
            .unwrap();
        j.record_changes(t, &[change("a"), change("b")]).unwrap();
        j.record_changes(t, &[change("c")]).unwrap();
        j.finish_trace(t).unwrap();

        let all: Vec<String> = j
            .rollback_plan(t, None)
            .unwrap()
            .into_iter()
            .map(|c| c.path)
            .collect();
        assert_eq!(all, ["c", "b", "a"]);
        let partial: Vec<String> = j
            .rollback_plan(t, Some(0))
            .unwrap()
            .into_iter()
            .map(|c| c.path)
            .collect();
        assert_eq!(partial, ["c", "b"]);
        assert_eq!(j.traces().unwrap()[0].changes, 3);
    }
}
