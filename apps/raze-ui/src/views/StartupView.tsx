import { useMemo, useState } from "react";
import { ChevronDown, RefreshCw } from "lucide-react";
import { api, errorText, type Autorun, type StartupLocation } from "../api";
import { Banner, Empty, Segmented, Switch, useAsync, PageHero } from "../components";
import { ill } from "../illustrations";
import { displayName } from "../names";
import { useT, type Lang } from "../i18n";
import { SkeletonRows } from "./CleanerView";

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

export function StartupView() {
  const { t, lang } = useT();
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
        actions={<button className="btn" onClick={list.reload} disabled={list.loading}><RefreshCw /> {t("apps.refresh")}</button>} />

      <div className="page-body">
        {error && <Banner kind="error">{error}</Banner>}

        <div className="filter-line">
          <Segmented label={t("start.filter")} value={filter} onChange={setFilter} options={[
            { value: "all", label: t("start.all") }, { value: "on", label: t("start.on") }, { value: "off", label: t("start.off") },
          ]} />
        </div>

        {list.loading && !list.data ? <SkeletonRows n={6} /> : !shown.length ? <Empty title={t("start.none")} /> : (
          <ul className="rows startup">
            {shown.map((a) => {
              const key = a.entry.source + a.entry.name;
              const isOpen = open === key;
              const lvl = a.impact.level === "high" ? 3 : a.impact.level === "medium" ? 2 : a.impact.level === "low" ? 1 : 0;
              return (
                <li key={key} data-off={!a.entry.enabled || undefined}>
                  <div className="row-item">
                    <Switch checked={a.entry.enabled} onChange={(v) => set(a, v)} label={a.entry.name} />
                    <button className="row-main" aria-expanded={isOpen} onClick={() => setOpen(isOpen ? null : key)}>
                      <span className="row-title">{displayName(a.entry.name)}</span>
                      <span className="row-sub mono trunc">{a.entry.command}</span>
                    </button>
                    <span className="chip">{WHERE[lang][a.entry.location]}</span>
                    <span className="impact" title={`${a.impact.est_ms} ms`}>
                      <span className="meter" data-level={lvl}><i /><i /><i /></span>
                      <span className="impact-label">{t(`start.level.${a.impact.level}`)}</span>
                      <span className="num faint">{a.impact.est_ms} ms</span>
                    </span>
                    <ChevronDown className="chev" data-open={isOpen || undefined} aria-hidden="true" />
                  </div>
                  {isOpen && (
                    <ul className="factors">
                      {a.impact.factors.map((f) => <li key={f}>{factor(f)}</li>)}
                    </ul>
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
