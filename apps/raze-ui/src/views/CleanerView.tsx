import { ask } from "@tauri-apps/plugin-dialog";
import { useEffect, useMemo, useState } from "react";
import { RefreshCw, ShieldAlert } from "lucide-react";
import { api, bytes, errorText, type Env, type TargetSummary } from "../api";
import { Banner, Spinner, useAsync } from "../components";

const GROUPS = [
  { id: "junk", title: "Junk", blurb: "Temporary files and caches Windows and apps rebuild on their own." },
  { id: "browser", title: "Browsers", blurb: "Close the browser first. Cookies and history are opt-in." },
  { id: "privacy", title: "Privacy sweep", blurb: "Traces of what you opened and ran." },
] as const;

export function CleanerView({ env, toast }: { env: Env | null; toast: (msg: string) => void }) {
  const scan = useAsync(api.cleanScan);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [volume, setVolume] = useState("C:");
  const [wiping, setWiping] = useState(false);

  useEffect(() => {
    if (scan.data) {
      setPicked(new Set(scan.data.filter((t) => !t.target.opt_in && t.items > 0 && (!t.target.needs_admin || env?.elevated)).map((t) => t.target.id)));
    }
  }, [scan.data, env?.elevated]);

  const byGroup = useMemo(() => {
    const m: Record<string, TargetSummary[]> = {};
    for (const t of scan.data ?? []) (m[t.target.group] ??= []).push(t);
    return m;
  }, [scan.data]);

  const total = (scan.data ?? []).filter((t) => picked.has(t.target.id)).reduce((s, t) => s + t.bytes, 0);

  async function run() {
    setBusy(true);
    setError(null);
    try {
      const r = await api.cleanRun([...picked]);
      setResult(`Removed ${r.removed.toLocaleString()} item(s), ${bytes(r.bytes)} reclaimed${r.failed ? `. ${r.failed} item(s) were in use and skipped` : ""}.`);
      toast(`Cleaned ${bytes(r.bytes)}`);
      scan.reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function wipe() {
    if (!(await ask(`Overwrite all free space on ${volume}? This takes a long time and temporarily fills the disk.`, { title: "Raze", kind: "warning" }))) return;
    setWiping(true);
    try {
      await api.wipeFreeSpace(volume);
      toast(`Free space on ${volume} overwritten`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWiping(false);
    }
  }

  return (
    <>
      <div className="head">
        <h1>Cleaner</h1>
        <span className="sub">Exactly what is listed is removed. Nothing else.</span>
        <span className="spacer" />
        <button className="btn ghost" onClick={scan.reload} disabled={scan.loading}><RefreshCw /> Rescan</button>
        <button className="btn danger" disabled={busy || !picked.size || scan.loading} onClick={run}>
          {busy ? <Spinner /> : null} Clean {bytes(total)}
        </button>
      </div>
      <div className="content">
        <div className="stack">
          {result && <Banner kind="ok">{result}</Banner>}
          {error && <Banner kind="error">{error}</Banner>}
          {scan.loading && <Spinner label="Measuring…" />}
          {GROUPS.map((g) => (
            <section key={g.id}>
              <div className="section-title">{g.title}</div>
              <div className="faint" style={{ marginTop: -4, marginBottom: 8, fontSize: 12 }}>{g.blurb}</div>
              <table className="table">
                <tbody>
                  {(byGroup[g.id] ?? []).map((t) => {
                    const blocked = t.target.needs_admin && !env?.elevated;
                    return (
                      <tr key={t.target.id} className="row">
                        <td style={{ width: 28 }}>
                          <input type="checkbox" className="check" disabled={blocked || !t.items}
                            checked={picked.has(t.target.id)} aria-label={t.target.label}
                            onChange={(e) => {
                              const n = new Set(picked);
                              e.target.checked ? n.add(t.target.id) : n.delete(t.target.id);
                              setPicked(n);
                            }} />
                        </td>
                        <td>
                          <div className="row-flex">
                            <b style={{ fontWeight: 600 }}>{t.target.label}</b>
                            {t.target.opt_in && <span className="badge warn">opt-in</span>}
                            {blocked && <span className="badge"><ShieldAlert size={12} style={{ marginRight: 3 }} />admin</span>}
                          </div>
                          <div className="muted" style={{ fontSize: 12 }}>{t.target.detail}</div>
                        </td>
                        <td className="r num muted" style={{ width: 110 }}>{t.items ? `${t.items.toLocaleString()} items` : "clean"}</td>
                        <td className="r num" style={{ width: 90 }}>{bytes(t.bytes)}</td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </section>
          ))}
          <section>
            <div className="section-title">Evidence remover</div>
            <div className="card row-flex">
              <div className="grow">
                <b>Overwrite free space</b>
                <div className="muted" style={{ fontSize: 12 }}>
                  Makes already-deleted files unrecoverable by overwriting unused disk space (zeros, ones, then random). On SSDs, TRIM usually handles this already.
                </div>
              </div>
              <input className="input" style={{ width: 64 }} value={volume} onChange={(e) => setVolume(e.target.value)} aria-label="Volume" />
              <button className="btn" disabled={wiping} onClick={wipe}>{wiping ? <Spinner /> : null} Wipe free space</button>
            </div>
          </section>
        </div>
      </div>
    </>
  );
}
