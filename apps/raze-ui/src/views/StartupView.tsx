import { useState } from "react";
import { RefreshCw } from "lucide-react";
import { api, errorText, type Autorun, type StartupLocation } from "../api";
import { Banner, Empty, Spinner, Switch, useAsync } from "../components";

const WHERE: Record<StartupLocation, string> = {
  run_key_machine: "Run (all users)",
  run_key_user: "Run (you)",
  run_once: "RunOnce",
  startup_folder: "Startup folder",
  scheduled_task_logon: "Scheduled task",
  scheduled_task_boot: "Boot task",
  service: "Service",
};

function seconds(ms: number) {
  return `${(ms / 1000).toFixed(1)} s`;
}

export function StartupView() {
  const list = useAsync(api.startupList);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const items = list.data ?? [];
  const enabledCost = items.filter((a) => a.entry.enabled).reduce((s, a) => s + a.impact.est_ms, 0);
  const max = Math.max(1, ...items.map((a) => a.impact.est_ms));

  async function set(a: Autorun, on: boolean) {
    setError(null);
    try {
      await api.startupSet(a.entry, on);
      list.setData(items.map((x) => (x === a ? { ...x, entry: { ...x.entry, enabled: on }, impact: { ...x.impact, est_ms: on ? x.impact.est_ms : x.impact.est_ms } } : x)));
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <>
      <div className="head">
        <h1>Startup</h1>
        <span className="sub num">Enabled entries cost about {seconds(enabledCost)} at sign-in</span>
        <span className="spacer" />
        <button className="btn ghost" onClick={list.reload} disabled={list.loading}><RefreshCw /> Refresh</button>
      </div>
      <div className="content">
        {error && <Banner kind="error">{error}</Banner>}
        {list.loading ? <Spinner label="Reading autoruns…" /> : !items.length ? <Empty title="Nothing starts with Windows" /> : (
          <table className="table">
            <thead>
              <tr><th style={{ width: 48 }} /><th>Name</th><th>Where</th><th style={{ width: 200 }}>Estimated impact</th></tr>
            </thead>
            <tbody>
              {items.map((a) => {
                const key = a.entry.source + a.entry.name;
                return (
                  <tr key={key} className="row" onClick={() => setOpen(open === key ? null : key)}>
                    <td onClick={(e) => e.stopPropagation()}>
                      <Switch checked={a.entry.enabled} onChange={(v) => set(a, v)} label={`Start ${a.entry.name} with Windows`} />
                    </td>
                    <td style={{ maxWidth: 520 }}>
                      <div className="cell-name">
                        <b style={{ opacity: a.entry.enabled ? 1 : 0.5 }}>{a.entry.name}</b>
                        <span className="mono">{a.entry.command}</span>
                      </div>
                      {open === key && <div className="why" style={{ marginTop: 6 }}>{a.impact.factors.join(" · ")}</div>}
                    </td>
                    <td className="muted">{WHERE[a.entry.location]}</td>
                    <td>
                      <div className="row-flex">
                        <div className="hbar" style={{ display: "block", flex: 1, padding: 0 }}>
                          <div className="track"><i style={{ width: `${(a.impact.est_ms / max) * 100}%`, opacity: a.entry.enabled ? 1 : 0.3 }} /></div>
                        </div>
                        <span className="num muted" style={{ width: 56, textAlign: "right" }}>{a.impact.est_ms} ms</span>
                      </div>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
        <p className="faint" style={{ fontSize: 12, marginTop: 16 }}>
          Estimates come from what each entry launches (runtime, image size, scope), not from a boot trace. Turning an entry off uses the same switch as Task Manager and can be turned back on any time.
        </p>
      </div>
    </>
  );
}
