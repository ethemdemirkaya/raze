import { useState } from "react";
import { ask, save } from "@tauri-apps/plugin-dialog";
import { Download, RefreshCw, Undo2 } from "lucide-react";
import { api, bytes, errorText } from "../api";
import { Banner, Empty, Spinner, useAsync } from "../components";
import { useT, type TKey } from "../i18n";

export function HistoryView({ toast }: { toast: (msg: string) => void }) {
  const { t } = useT();
  const ops = useAsync(() => api.operations(300));
  const backups = useAsync(api.backups);
  const stats = useAsync(api.spaceStats);
  const [error, setError] = useState<string | null>(null);
  const backupFor = new Map((backups.data ?? []).map((b) => [b.operation_id, b]));
  const reload = () => { ops.reload(); backups.reload(); stats.reload(); };

  async function undo(id: number) {
    setError(null);
    try {
      const [n, errors] = await api.undo(id);
      toast(t("hist.restored", { n }));
      if (errors.length) setError(errors.join("\n"));
      reload();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function purge(id: number) {
    if (!(await ask(t("hist.purgeAsk", { id }), { title: "Raze", kind: "warning" }))) return;
    await api.purgeBackup(id).catch((e) => setError(errorText(e)));
    reload();
  }

  async function exportReport(id: number) {
    const path = await save({ defaultPath: `raze-${id}.html`, filters: [{ name: "Report", extensions: ["html", "json"] }] });
    if (path) await api.exportReport(id, path);
  }

  const s = stats.data;

  return (
    <>
      <div className="head">
        <h1>{t("hist.title")}</h1>
        <span className="sub">{t("hist.sub")}</span>
        <span className="spacer" />
        <button className="btn ghost" onClick={reload}><RefreshCw /></button>
      </div>
      <div className="content">
        <div className="stack">
          {error && <Banner kind="error"><span style={{ whiteSpace: "pre-wrap" }}>{error}</span></Banner>}
          {s && (
            <div className="metrics">
              <div className="card metric"><b>{bytes(s.lifetime_bytes) || "0 B"}</b><span>{t("hist.reclaimed")}</span></div>
              <div className="card metric"><b>{s.operations.toLocaleString()}</b><span>{t("hist.ops")}</span></div>
              <div className="card metric"><b>{s.items_removed.toLocaleString()}</b><span>{t("hist.items")}</span></div>
            </div>
          )}
          {ops.loading ? <Spinner /> : !ops.data?.length ? <Empty title={t("hist.empty")}>{t("hist.emptyD")}</Empty> : (
            <ul className="history">
              {ops.data.map((o) => {
                const b = backupFor.get(o.id);
                const status = `hist.status.${o.status}` as TKey;
                return (
                  <li key={o.id} className="card row-flex">
                    <div className="grow">
                      <b>{o.app_name ?? o.kind}</b>
                      <div className="muted num" style={{ fontSize: 12 }}>
                        {new Date(o.started_at).toLocaleString()} · {o.dry_run ? t("hist.dry") : bytes(o.bytes_reclaimed)}
                      </div>
                    </div>
                    <span className={`badge ${o.status === "ok" ? "ok" : o.status === "failed" ? "signal" : o.status === "partial" ? "warn" : ""}`}>{t(status)}</span>
                    <button className="btn sm ghost" onClick={() => exportReport(o.id)} title={t("hist.report")}><Download size={14} /></button>
                    {b && !b.undone && o.status !== "undone" && <button className="btn sm" onClick={() => undo(o.id)}><Undo2 size={14} /> {t("hist.undo")}</button>}
                    {b && <button className="btn sm ghost" onClick={() => purge(o.id)}>{t("hist.purge")}</button>}
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      </div>
    </>
  );
}
