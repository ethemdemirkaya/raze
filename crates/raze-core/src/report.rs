//! Deterministic operation reports, as JSON and as a self-contained HTML page.
//!
//! Same input, same bytes: items are sorted, maps are ordered, and the timestamp is passed in
//! (tests and `--deterministic` pass `None`). Reports are safe to diff and to check into a ticket.

use serde::{Deserialize, Serialize};

use crate::leftover::{Leftover, TraceKind};

pub const SCHEMA: &str = "raze.report/1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Remove,
    Keep,
    /// Refused: protected path, below threshold, or locked.
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportItem {
    pub kind: TraceKind,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub size_bytes: u64,
    pub confidence: u8,
    pub action: Action,
    pub reasons: Vec<String>,
    /// Filled after a real run: `removed`, `failed: <why>`, `scheduled for reboot`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
}

impl From<&Leftover> for ReportItem {
    fn from(l: &Leftover) -> Self {
        ReportItem {
            kind: l.kind,
            path: l.path.clone(),
            value: l.value.clone(),
            size_bytes: l.size_bytes,
            confidence: l.confidence,
            action: if l.selected {
                Action::Remove
            } else {
                Action::Keep
            },
            reasons: l.reasons.clone(),
            outcome: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub items: u64,
    pub to_remove: u64,
    pub bytes_to_remove: u64,
    pub removed: u64,
    pub failed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub schema: String,
    pub operation: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub dry_run: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<String>,
    pub totals: Totals,
    pub items: Vec<ReportItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Report {
    pub fn new(operation: &str, target: Option<&str>, dry_run: bool) -> Self {
        Report {
            schema: SCHEMA.into(),
            operation: operation.into(),
            target: target.map(str::to_string),
            dry_run,
            generated_at: None,
            depth: None,
            totals: Totals::default(),
            items: Vec::new(),
            notes: Vec::new(),
        }
    }

    pub fn with_items(mut self, items: impl IntoIterator<Item = ReportItem>) -> Self {
        self.items.extend(items);
        self.finalise();
        self
    }

    /// Sort items and recompute totals. Call after mutating items.
    pub fn finalise(&mut self) {
        self.items.sort_by(|a, b| {
            (a.kind, a.path.to_lowercase(), &a.value).cmp(&(
                b.kind,
                b.path.to_lowercase(),
                &b.value,
            ))
        });
        let mut t = Totals {
            items: self.items.len() as u64,
            ..Totals::default()
        };
        for i in &self.items {
            if i.action == Action::Remove {
                t.to_remove += 1;
                t.bytes_to_remove += i.size_bytes;
            }
            match i.outcome.as_deref() {
                Some("removed") | Some("scheduled for reboot") => t.removed += 1,
                Some(o) if o.starts_with("failed") => t.failed += 1,
                _ => {}
            }
        }
        self.totals = t;
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("report is always serialisable") + "\n"
    }

    pub fn to_html(&self) -> String {
        let mut rows = String::new();
        for i in &self.items {
            let path = match &i.value {
                Some(v) => format!("{} <span class=v>→ {}</span>", esc(&i.path), esc(v)),
                None => esc(&i.path),
            };
            rows.push_str(&format!(
                "<tr class={action}><td>{kind}</td><td class=p>{path}</td><td class=n>{size}</td>\
                 <td class=n><span class=c style=\"--c:{conf}\">{conf}%</span></td><td>{action}</td>\
                 <td>{outcome}</td><td class=r>{reasons}</td></tr>\n",
                action = esc(&format!("{:?}", i.action).to_lowercase()),
                kind = esc(&serde_json::to_value(i.kind).unwrap().as_str().unwrap_or("").replace('_', " ")),
                size = human_bytes(i.size_bytes),
                conf = i.confidence,
                outcome = esc(i.outcome.as_deref().unwrap_or("")),
                reasons = esc(&i.reasons.join("; ")),
            ));
        }
        let notes: String = self
            .notes
            .iter()
            .map(|n| format!("<li>{}</li>", esc(n)))
            .collect();
        let title = format!(
            "Raze {} report{}",
            self.operation,
            self.target
                .as_deref()
                .map(|t| format!(": {t}"))
                .unwrap_or_default()
        );
        format!(
            r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title}</title>
<style>
:root{{color-scheme:light dark;--bg:#f7f7f5;--fg:#1b1b1f;--mute:#6b6b75;--line:#e2e2dc;--accent:#c2410c}}
@media (prefers-color-scheme:dark){{:root{{--bg:#111113;--fg:#ececf0;--mute:#9a9aa6;--line:#26262c;--accent:#fb923c}}}}
body{{margin:0;padding:32px;font:14px/1.45 ui-sans-serif,system-ui,"Segoe UI",sans-serif;background:var(--bg);color:var(--fg)}}
h1{{font-size:20px;margin:0 0 4px}} .meta{{color:var(--mute);margin-bottom:20px}}
.tot{{display:flex;gap:28px;margin:0 0 20px}} .tot b{{display:block;font-size:22px;font-variant-numeric:tabular-nums}}
.tot span{{color:var(--mute);font-size:12px;text-transform:uppercase;letter-spacing:.04em}}
table{{border-collapse:collapse;width:100%}} th,td{{text-align:left;padding:6px 10px;border-bottom:1px solid var(--line);vertical-align:top}}
th{{font-size:12px;color:var(--mute);font-weight:600}} .p{{font-family:ui-monospace,Consolas,monospace;word-break:break-all}}
.n{{text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}} .r{{color:var(--mute);font-size:12px}} .v{{color:var(--mute)}}
tr.keep td,tr.skip td{{opacity:.55}} tr.remove td:nth-child(5){{color:var(--accent);font-weight:600}}
.dry{{display:inline-block;padding:2px 8px;border:1px solid var(--accent);color:var(--accent);border-radius:4px;font-size:12px;margin-left:8px}}
</style></head><body>
<h1>{title}{dry}</h1>
<div class=meta>{schema}{generated}{depth}</div>
<div class=tot><div><b>{items}</b><span>found</span></div><div><b>{to_remove}</b><span>to remove</span></div>
<div><b>{bytes}</b><span>reclaimable</span></div><div><b>{removed}</b><span>removed</span></div><div><b>{failed}</b><span>failed</span></div></div>
{notes_block}<table><thead><tr><th>Kind</th><th>Path</th><th class=n>Size</th><th class=n>Confidence</th><th>Action</th><th>Outcome</th><th>Why</th></tr></thead>
<tbody>
{rows}</tbody></table>
</body></html>
"#,
            title = esc(&title),
            dry = if self.dry_run {
                "<span class=dry>dry run</span>"
            } else {
                ""
            },
            schema = esc(&self.schema),
            generated = self
                .generated_at
                .as_deref()
                .map(|g| format!(" · {}", esc(g)))
                .unwrap_or_default(),
            depth = self
                .depth
                .as_deref()
                .map(|d| format!(" · depth {}", esc(d)))
                .unwrap_or_default(),
            items = self.totals.items,
            to_remove = self.totals.to_remove,
            bytes = human_bytes(self.totals.bytes_to_remove),
            removed = self.totals.removed,
            failed = self.totals.failed,
            notes_block = if notes.is_empty() {
                String::new()
            } else {
                format!("<ul>{notes}</ul>\n")
            },
        )
    }
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

/// `1536` -> `"1.5 KB"`. Binary units with conventional labels, one decimal.
pub fn human_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if b < 1024 {
        return format!("{b} B");
    }
    let mut v = b as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    format!("{v:.1} {}", UNITS[u])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Report {
        let items = vec![
            ReportItem {
                kind: TraceKind::RegistryKey,
                path: r"HKCU\Software\Acme\Widget".into(),
                value: None,
                size_bytes: 0,
                confidence: 88,
                action: Action::Remove,
                reasons: vec!["name matches the app exactly".into()],
                outcome: None,
            },
            ReportItem {
                kind: TraceKind::Folder,
                path: r"C:\Users\u\AppData\Roaming\Acme\Widget <beta>".into(),
                value: None,
                size_bytes: 4096,
                confidence: 97,
                action: Action::Remove,
                reasons: vec!["inside the app's install folder".into()],
                outcome: None,
            },
            ReportItem {
                kind: TraceKind::Folder,
                path: r"C:\Users\u\AppData\Roaming\Acme".into(),
                value: None,
                size_bytes: 100,
                confidence: 20,
                action: Action::Keep,
                reasons: vec!["publisher folder shared with other installed apps".into()],
                outcome: None,
            },
        ];
        let mut r = Report::new("uninstall", Some("Acme Widget"), true).with_items(items);
        r.depth = Some("moderate".into());
        r
    }

    #[test]
    fn json_is_sorted_and_stable() {
        let a = sample();
        let mut shuffled = a.clone();
        shuffled.items.reverse();
        shuffled.finalise();
        assert_eq!(a.to_json(), shuffled.to_json());
        assert_eq!(a.totals.to_remove, 2);
        assert_eq!(a.totals.bytes_to_remove, 4096);
        insta::assert_snapshot!("report_json", a.to_json());
    }

    #[test]
    fn html_escapes_and_is_stable() {
        let html = sample().to_html();
        assert!(html.contains("Widget &lt;beta&gt;"));
        assert!(!html.contains("<beta>"));
        assert_eq!(html, sample().to_html());
    }

    #[test]
    fn human_bytes_formats() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1536), "1.5 KB");
        assert_eq!(human_bytes(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}
