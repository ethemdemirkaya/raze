import { useMemo, useState } from "react";
import { open as openFile } from "@tauri-apps/plugin-dialog";
import { ChevronDown, Clock, ExternalLink, FolderOpen, Plus, RefreshCw, Trash2 } from "lucide-react";
import { api, errorText, type Autorun, type StartupLocation } from "../api";
import { Empty, Segmented, Switch, useAsync, PageHero, ErrorBanner } from "../components";
import { ill } from "../illustrations";
import { displayName } from "../names";
import { useT, type Lang } from "../i18n";
import { SkeletonRows } from "./CleanerView";
import { useConfirm } from "../confirm";
import { Select } from "../Select";

type Toast = (msg: string, action?: { label: string; run: () => void }) => void;

/** Run keys and Startup-folder items become a delayed logon task; services use Windows' delayed start. */
const delayable = (l: StartupLocation) => l === "run_key_user" || l === "run_key_machine" || l === "startup_folder";

const WHERE: Record<Lang, Record<StartupLocation, string>> = {
  en: {
    run_key_machine: "All users", run_key_user: "Your account", run_once: "Once", startup_folder: "Startup folder",
    scheduled_task_logon: "Scheduled task", scheduled_task_boot: "Boot task", service: "Service",
  },
  tr: {
    run_key_machine: "Tüm kullanıcılar", run_key_user: "Hesabınız", run_once: "Bir kez", startup_folder: "Başlangıç klasörü",
    scheduled_task_logon: "Zamanlanmış görev", scheduled_task_boot: "Açılış görevi", service: "Servis",
  },
};

/** The engine explains its estimate in English; these are the Turkish versions. */
const FACTORS_TR: [RegExp, string][] = [
  [/^base cost of a logon process$/, "oturum açılışında başlayan her işlemin temel maliyeti"],
  [/^runs for every user$/, "her kullanıcı için çalışır"],
  [/^starts hidden in the tray$/, "görev çubuğu köşesinde gizli başlar"],
  [/^disabled$/, "kapalı"],
  [/^target missing: costs a failed launch, safe to remove$/, "hedef dosya yok: başarısız bir başlatma, kaldırmak güvenli"],
];

type Filter = "all" | "on" | "off";

export function StartupView({ toast }: { toast: Toast }) {
  const { t, lang } = useT();
  const confirm = useConfirm();
  const [delayBy, setDelayBy] = useState(60);
  const [adding, setAdding] = useState(() => import.meta.env.DEV && new URLSearchParams(location.search).has("adding"));
  const [form, setForm] = useState({ name: "", program: "", args: "" });
  const list = useAsync(api.startupList);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [filter, setFilter] = useState<Filter>("all");
  const items = useMemo(() => list.data ?? [], [list.data]);
  const enabled = items.filter((a) => a.entry.enabled);
  const cost = enabled.reduce((s, a) => s + a.impact.est_ms, 0);
  const shown = items.filter((a) => filter === "all" || (filter === "on") === a.entry.enabled);

  const factor = (f: string) => {
    if (lang !== "tr") return f;
    for (const [re, out] of FACTORS_TR) if (re.test(f)) return f.replace(re, out);
    return f;
  };

  async function set(a: Autorun, on: boolean) {
    setError(null);
    try {
      await api.startupSet(a.entry, on);
      list.setData(items.map((x) => (x === a ? { ...x, entry: { ...x.entry, enabled: on } } : x)));
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function remove(a: Autorun) {
    const name = displayName(a.entry.name);
    if (!(await confirm({ title: t("start.deleteTitle"), message: t("start.deleteAsk", { name }), confirmLabel: t("start.delete"),
      danger: true, image: ill.startupHero, dontAskKey: "startupDelete" }))) return;
    setError(null);
    try {
      const op = await api.startupDelete(a.entry);
      list.setData(items.filter((x) => x !== a));
      toast(t("start.deleted", { name }), { label: t("hist.undo"), run: () => { api.undo(op).then(list.reload, (e) => setError(errorText(e))); } });
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function delay(a: Autorun) {
    setError(null);
    try {
      await api.startupDelay(a.entry, delayBy);
      toast(t("start.delayed", { name: displayName(a.entry.name) }));
      list.reload();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function browse() {
    const path = await openFile({ multiple: false, filters: [{ name: "Program", extensions: ["exe", "bat", "cmd"] }] });
    if (typeof path !== "string") return;
    const base = path.split(/[\\/]/).pop()?.replace(/\.(exe|bat|cmd)$/i, "") ?? "";
    setForm((f) => ({ ...f, program: path, name: f.name || base }));
  }

  async function add() {
    setError(null);
    try {
      await api.startupAdd(form.name.trim(), form.program.trim(), form.args.trim());
      toast(t("start.added", { name: form.name.trim() }));
      setAdding(false);
      setForm({ name: "", program: "", args: "" });
      list.reload();
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <div className="page">
      <PageHero title={t("start.title")} sub={t("start.lead")} art={ill.startupHero}
        stats={[
          { label: t("hero.logonCost"), value: `${(cost / 1000).toLocaleString(lang, { maximumFractionDigits: 1 })} ${t("start.secondsShort")}` },
          { label: t("start.on"), value: enabled.length },
          ...(() => {
            const heavy = items.filter((a) => a.entry.enabled && a.impact.level === "high").length;
            return heavy ? [{ label: t("hero.heavy"), value: heavy, tone: "signal" as const }] : [];
          })(),
        ]}
        actions={<>
          <button className="btn" onClick={() => setAdding((v) => !v)} aria-expanded={adding}><Plus /> {t("start.add")}</button>
          <button className="btn" onClick={list.reload} disabled={list.loading}><RefreshCw /> {t("apps.refresh")}</button>
        </>} />

      <div className="page-body">
        {error && <ErrorBanner error={error} />}

        {adding && (
          <form className="card add-startup" onSubmit={(e) => { e.preventDefault(); add(); }}>
            <header>
              <h2>{t("start.addTitle")}</h2>
              <p className="muted">{t("start.addD")}</p>
            </header>
            <label className="field"><span>{t("start.name")}</span>
              <input className="input" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} required />
            </label>
            <label className="field"><span>{t("start.program")}</span>
              <span className="row-flex">
                <input className="input grow mono" value={form.program} placeholder={"C:\\…\\program.exe"}
                  onChange={(e) => setForm({ ...form, program: e.target.value })} required />
                <button type="button" className="btn" onClick={browse}><FolderOpen /> {t("start.browse")}</button>
              </span>
            </label>
            <label className="field"><span>{t("start.args")}</span>
              <input className="input mono" value={form.args} onChange={(e) => setForm({ ...form, args: e.target.value })} />
            </label>
            <footer className="row-flex">
              <button type="button" className="btn ghost" onClick={() => setAdding(false)}>{t("wiz.cancel")}</button>
              <button type="submit" className="btn primary" disabled={!form.name.trim() || !form.program.trim()}>{t("start.add")}</button>
            </footer>
          </form>
        )}

        <div className="filter-line">
          <Segmented label={t("start.filter")} value={filter} onChange={setFilter} options={[
            { value: "all", label: t("start.all") }, { value: "on", label: t("start.on") }, { value: "off", label: t("start.off") },
          ]} />
        </div>

        {list.loading && !list.data ? <SkeletonRows n={6} /> : !shown.length ? <Empty title={t("start.none")} /> : (
          <ul className="rows startup">
            {shown.map((a) => {
              const key = a.entry.source + a.entry.name;
              const isOpen = open === key || (import.meta.env.DEV && open === null && a === shown[0] && new URLSearchParams(location.search).has("expand"));
              const lvl = a.impact.level === "high" ? 3 : a.impact.level === "medium" ? 2 : a.impact.level === "low" ? 1 : 0;
              return (
                <li key={key} data-off={!a.entry.enabled || undefined}>
                  <div className="row-item">
                    <Switch checked={a.entry.enabled} onChange={(v) => set(a, v)} label={a.entry.name} />
                    <button className="row-main" aria-expanded={isOpen} onClick={() => setOpen(isOpen ? null : key)}>
                      <span className="row-title">{displayName(a.entry.name)}</span>
                      <span className="row-sub mono trunc">{a.entry.command}</span>
                    </button>
                    <button className="chip chip-btn" title={t("reveal.title")}
                      onClick={() => api.reveal(
                        a.entry.location === "service" ? "service" : a.entry.location.startsWith("scheduled") ? "scheduled_task"
                          : a.entry.location === "startup_folder" ? "file" : "registry_key",
                        a.entry.location === "startup_folder" ? a.entry.command : a.entry.source,
                      ).catch(() => {})}>
                      {WHERE[lang][a.entry.location]} <ExternalLink size={12} />
                    </button>
                    <span className="impact" title={`${a.impact.est_ms} ms`}>
                      <span className="meter" data-level={lvl}><i /><i /><i /></span>
                      <span className="impact-label">{t(`start.level.${a.impact.level}`)}</span>
                      <span className="num faint">{a.impact.est_ms} ms</span>
                    </span>
                    <ChevronDown className="chev" data-open={isOpen || undefined} aria-hidden="true" />
                  </div>
                  {isOpen && (
                    <div className="startup-more">
                      <ul className="factors">
                        {a.impact.factors.map((f) => <li key={f}>{factor(f)}</li>)}
                      </ul>
                      <div className="row-flex startup-actions">
                        {delayable(a.entry.location) && a.entry.enabled && (<>
                          <Select label={t("start.delayBy")} value={delayBy} onChange={setDelayBy} minWidth={130} options={[
                            { value: 30, label: t("start.after", { s: 30 }) },
                            { value: 60, label: t("start.afterMin", { m: 1 }) },
                            { value: 120, label: t("start.afterMin", { m: 2 }) },
                            { value: 300, label: t("start.afterMin", { m: 5 }) },
                          ]} />
                          <button className="btn" onClick={() => delay(a)} title={t("start.delayHint")}><Clock /> {t("start.delay")}</button>
                        </>)}
                        {a.entry.location === "service" && a.entry.enabled && (
                          <button className="btn" onClick={() => delay(a)} title={t("start.delayHint")}><Clock /> {t("start.delayService")}</button>
                        )}
                        <button className="btn danger-ghost" onClick={() => remove(a)}><Trash2 /> {t("start.delete")}</button>
                      </div>
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
        <p className="footnote">{t("start.note")}</p>
      </div>
    </div>
  );
}
