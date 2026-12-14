import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Radar, Undo2 } from "lucide-react";
import { api, errorText, type Change, type InstalledApp, type Leftover } from "../api";
import { Banner, Empty, Spinner, useAsync } from "../components";

export function TraceView({ onReview }: { onReview: (app: InstalledApp, items: Leftover[], kind: string) => void }) {
  const traces = useAsync(api.traces);
  const [label, setLabel] = useState("");
  const [installer, setInstaller] = useState<string | null>(null);
  const [pending, setPending] = useState<number | null>(null);
  const [busy, setBusy] = useState<"begin" | "finish" | null>(null);
  const [roots, setRoots] = useState<Change[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => { api.tracePending().then(setPending); }, []);

  async function pick() {
    const p = await open({ multiple: false, filters: [{ name: "Installers", extensions: ["exe", "msi", "msix", "appx", "bat", "cmd", "ps1"] }] });
    if (typeof p === "string") {
      setInstaller(p);
      if (!label) setLabel(p.split(/[\\/]/).pop() ?? p);
    }
  }

  async function begin() {
    setBusy("begin");
    setError(null);
    setRoots(null);
    try {
      setPending(await api.traceBegin(label || "Untitled install", installer ?? undefined));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  async function finish() {
    setBusy("finish");
    try {
      const [, r] = await api.traceFinish();
      setRoots(r);
      setPending(null);
      traces.reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  async function rollback(id: number, name: string) {
    try {
      const items = await api.rollbackItems(id);
      const app: InstalledApp = {
        id: `trace:${id}`, name: `install trace #${id} (${name})`, version: null, publisher: null, install_date: null,
        install_location: null, uninstall_command: null, quiet_uninstall_command: null, size_bytes: null, arch: "any",
        source: { kind: "registry", hive: "HKLM", view: "any", key: "" }, icon_path: null, system_component: false, user_scope: null,
      };
      onReview(app, items, "rollback");
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <>
      <div className="head">
        <h1>Install tracing</h1>
        <span className="sub">Record exactly what an installer changes, then undo all of it later.</span>
      </div>
      <div className="content">
        <div className="stack">
          {error && <Banner kind="error">{error}</Banner>}
          <div className="card stack">
            {pending == null ? (
              <>
                <div className="row-flex">
                  <input className="input grow" placeholder="What are you installing?" value={label} onChange={(e) => setLabel(e.target.value)} aria-label="Trace label" />
                  <button className="btn" onClick={pick}>{installer ? "Change installer" : "Choose installer…"}</button>
                  <button className="btn primary" onClick={begin} disabled={busy != null}>
                    {busy === "begin" ? <Spinner /> : <Radar />} Start tracing
                  </button>
                </div>
                {installer && <div className="mono muted">{installer}</div>}
                <div className="faint" style={{ fontSize: 12 }}>
                  Raze snapshots Program Files, ProgramData, your profile, System32, the registry, services and tasks; then starts the installer (or you start it yourself). Taking the snapshot can take a minute.
                </div>
              </>
            ) : (
              <div className="row-flex">
                <Spinner />
                <div className="grow">
                  <b>Tracing #{pending}.</b> Install and launch the app once, then come back.
                </div>
                <button className="btn primary" onClick={finish} disabled={busy != null}>
                  {busy === "finish" ? <Spinner /> : null} Installation finished
                </button>
              </div>
            )}
          </div>

          {roots && (
            <div className="card">
              <b>{roots.length} top-level change(s) recorded</b>
              <ul className="mono selectable" style={{ margin: "8px 0 0", paddingLeft: 18 }}>
                {roots.slice(0, 200).map((c, i) => (
                  <li key={i}>{c.domain.replace("_", " ")}: {c.path}{c.value ? ` → ${c.value}` : ""}</li>
                ))}
              </ul>
            </div>
          )}

          <div className="section-title">Journal</div>
          {traces.loading ? <Spinner /> : !traces.data?.length ? (
            <Empty title="No traces yet">Trace your next install so it can be removed perfectly.</Empty>
          ) : (
            <table className="table">
              <thead><tr><th>#</th><th>Install</th><th className="r">Changes</th><th>When</th><th /></tr></thead>
              <tbody>
                {traces.data.map((t) => (
                  <tr key={t.id} className="row">
                    <td className="num muted">{t.id}</td>
                    <td><div className="cell-name"><b>{t.label}</b><span className="mono">{t.command}</span></div></td>
                    <td className="r num">{t.changes.toLocaleString()}</td>
                    <td className="num muted">{t.started_at.replace("T", " ").replace("Z", "")}</td>
                    <td className="r">
                      <button className="btn sm" disabled={!t.finished_at} onClick={() => rollback(t.id, t.label)}><Undo2 size={13} /> Roll back</button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </>
  );
}
