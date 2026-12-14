import { useState } from "react";
import { ask, save } from "@tauri-apps/plugin-dialog";
import { Download, FileText, RefreshCw, Undo2 } from "lucide-react";
import { api, bytes, errorText, KIND_LABEL, type Report } from "../api";
import { Banner, Confidence, Empty, Spinner, useAsync } from "../components";

export function JournalView({ toast }: { toast: (msg: string) => void }) {
  const ops = useAsync(() => api.operations(300));
  const backups = useAsync(api.backups);
  const [report, setReport] = useState<{ id: number; r: Report } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const backupFor = new Map((backups.data ?? []).map((b) => [b.operation_id, b]));

  async function undo(id: number) {
    setError(null);
    try {
      const [n, errors] = await api.undo(id);
      toast(`Restored ${n} item(s)`);
      if (errors.length) setError(`Some items could not be restored:\n${errors.join("\n")}`);
      ops.reload();
      backups.reload();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function purge(id: number) {
    if (!(await ask(`Delete backup #${id} permanently? Operation #${id} can no longer be undone.`, { title: "Raze", kind: "warning" }))) return;
    await api.purgeBackup(id).catch((e) => setError(errorText(e)));
    backups.reload();
  }

  async function show(id: number) {
    const r = await api.operationReport(id);
    if (r) setReport({ id, r });
  }

  async function exportReport(id: number) {
    const path = await save({ defaultPath: `raze-${id}.html`, filters: [{ name: "Report", extensions: ["html", "json"] }] });
    if (path) {
      await api.exportReport(id, path);
      toast("Report saved");
    }
  }

  return (
    <>
      <div className="head">
        <h1>Journal</h1>
        <span className="sub">Every operation, its report, and its backup.</span>
        <span className="spacer" />
        <button className="btn ghost" onClick={() => { ops.reload(); backups.reload(); }}><RefreshCw /> Refresh</button>
      </div>
      <div className="content">
        {error && <Banner kind="error"><span style={{ whiteSpace: "pre-wrap" }}>{error}</span></Banner>}
        {ops.loading ? <Spinner /> : !ops.data?.length ? <Empty title="Nothing here yet">Uninstalls, cleans and rollbacks appear here.</Empty> : (
          <table className="table">
            <thead>
              <tr><th>#</th><th>What</th><th>Status</th><th className="r">Reclaimed</th><th>When</th><th className="r">Backup</th><th /></tr>
            </thead>
            <tbody>
              {ops.data.map((o) => {
                const b = backupFor.get(o.id);
                return (
                  <tr key={o.id} className="row">
                    <td className="num muted">{o.id}</td>
                    <td><div className="cell-name"><b>{o.app_name ?? o.kind}</b><span>{o.kind}{o.dry_run ? " · dry run" : ""}</span></div></td>
                    <td>
                      <span className={`badge ${o.status === "ok" ? "ok" : o.status === "failed" ? "signal" : o.status === "partial" ? "warn" : ""}`}>{o.status}</span>
                    </td>
                    <td className="r num">{o.dry_run ? "—" : bytes(o.bytes_reclaimed)}</td>
                    <td className="num muted">{o.started_at.replace("T", " ").replace("Z", "")}</td>
                    <td className="r num muted">{b ? bytes(b.bytes) : ""}</td>
                    <td className="r" style={{ whiteSpace: "nowrap" }}>
                      <button className="btn sm ghost" onClick={() => show(o.id)} title="View report"><FileText size={13} /></button>
                      <button className="btn sm ghost" onClick={() => exportReport(o.id)} title="Export report"><Download size={13} /></button>
                      {b && !b.undone && o.status !== "undone" && <button className="btn sm" onClick={() => undo(o.id)}><Undo2 size={13} /> Undo</button>}
                      {b && <button className="btn sm ghost" onClick={() => purge(o.id)} title="Delete backup">Purge</button>}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
      {report && (
        <div className="scrim" onClick={() => setReport(null)} onKeyDown={(e) => e.key === "Escape" && setReport(null)}>
          <div className="sheet" role="dialog" aria-modal="true" onClick={(e) => e.stopPropagation()}>
            <div className="sheet-head">
              <h2>Report #{report.id}: {report.r.operation}{report.r.target ? ` · ${report.r.target}` : ""}{report.r.dry_run ? " (dry run)" : ""}</h2>
              <div className="muted num" style={{ marginTop: 4 }}>
                {report.r.totals.items} found · {report.r.totals.to_remove} selected · {bytes(report.r.totals.bytes_to_remove)} · {report.r.totals.removed} removed · {report.r.totals.failed} failed
              </div>
            </div>
            <div className="sheet-body">
              <table className="table">
                <tbody>
                  {report.r.items.map((i, n) => (
                    <tr key={n} className="row" style={{ opacity: i.action === "remove" ? 1 : 0.55 }}>
                      <td className="muted" style={{ width: 110 }}>{KIND_LABEL[i.kind]}</td>
                      <td className="mono selectable" style={{ overflowWrap: "anywhere" }}>{i.path}{i.value ? ` → ${i.value}` : ""}</td>
                      <td className="r num muted">{i.size_bytes ? bytes(i.size_bytes) : ""}</td>
                      <td><Confidence value={i.confidence} /></td>
                      <td className="muted">{i.outcome ?? i.action}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <div className="sheet-foot">
              <span className="grow" />
              <button className="btn" onClick={() => exportReport(report.id)}>Export</button>
              <button className="btn primary" onClick={() => setReport(null)} autoFocus>Close</button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
