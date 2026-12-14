import { useState } from "react";
import { RefreshCw } from "lucide-react";
import { api, errorText, type Autorun, type StartupLocation } from "../api";
import { Banner, Empty, Spinner, Switch, useAsync } from "../components";
import { useT } from "../i18n";

const WHERE: Record<"tr" | "en", Record<StartupLocation, string>> = {
  en: {
    run_key_machine: "All users", run_key_user: "You", run_once: "Once", startup_folder: "Startup folder",
    scheduled_task_logon: "Scheduled task", scheduled_task_boot: "Boot task", service: "Service",
  },
  tr: {
    run_key_machine: "Tüm kullanıcılar", run_key_user: "Siz", run_once: "Bir kez", startup_folder: "Başlangıç klasörü",
    scheduled_task_logon: "Zamanlanmış görev", scheduled_task_boot: "Açılış görevi", service: "Servis",
  },
};

function seconds(ms: number) {
  return `${(ms / 1000).toFixed(1)} s`;
}

export function StartupView() {
  const { t, lang } = useT();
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
      list.setData(items.map((x) => (x === a ? { ...x, entry: { ...x.entry, enabled: on }, } : x)));
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <>
      <div className="head">
        <h1>{t("start.title")}</h1>
        <span className="sub num">{t("start.sub", { s: seconds(enabledCost).replace(" s", "") })}</span>
        <span className="spacer" />
        <button className="btn ghost" onClick={list.reload} disabled={list.loading}><RefreshCw /> {t("apps.refresh")}</button>
      </div>
      <div className="content">
        {error && <Banner kind="error">{error}</Banner>}
        {list.loading ? <Spinner /> : !items.length ? <Empty title={t("start.none")} /> : (
          <table className="table">
            <thead>
              <tr><th style={{ width: 48 }} /><th>{t("start.name")}</th><th>{t("start.where")}</th><th style={{ width: 200 }}>{t("start.impact")}</th></tr>
            </thead>
            <tbody>
              {items.map((a) => {
                const key = a.entry.source + a.entry.name;
                return (
                  <tr key={key} className="row" onClick={() => setOpen(open === key ? null : key)}>
                    <td onClick={(e) => e.stopPropagation()}>
                      <Switch checked={a.entry.enabled} onChange={(v) => set(a, v)} label={a.entry.name} />
                    </td>
                    <td style={{ maxWidth: 520 }}>
                      <div className="cell-name">
                        <b style={{ opacity: a.entry.enabled ? 1 : 0.5 }}>{a.entry.name}</b>
                        <span className="mono">{a.entry.command}</span>
                      </div>
                      {open === key && <div className="why" style={{ marginTop: 6 }}>{a.impact.factors.join(" · ")}</div>}
                    </td>
                    <td className="muted">{WHERE[lang][a.entry.location]}</td>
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
        <p className="faint" style={{ fontSize: 12, marginTop: 16 }}>{t("start.note")}</p>
      </div>
    </>
  );
}
