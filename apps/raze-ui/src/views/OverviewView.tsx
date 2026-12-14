import { useEffect, useMemo, useState } from "react";
import { ArrowRight, HardDrive, History as HistoryIcon, Rocket, Trash2 } from "lucide-react";
import { api, bytes, type Autorun, type Drive, type Env, type InstalledApp, type Operation } from "../api";
import { defaultReclaimable, measureAll, useCleanStore } from "../cleanStore";
import { AppIcon, Spinner, PageHero } from "../components";
import { ill } from "../illustrations";
import { displayName } from "../names";
import { useT } from "../i18n";

type Go = (view: "apps" | "cleaner" | "startup" | "history") => void;

export function OverviewView({ env, apps, icons, go, onUninstall }: {
  env: Env | null;
  apps: InstalledApp[];
  icons: Record<string, string>;
  go: Go;
  onUninstall: (apps: InstalledApp[]) => void;
}) {
  const { t, lang } = useT();
  const clean = useCleanStore();
  const [drives, setDrives] = useState<Drive[] | null>(null);
  const [startup, setStartup] = useState<Autorun[] | null>(null);
  const [ops, setOps] = useState<Operation[] | null>(null);
  const [freed, setFreed] = useState<number>(0);

  useEffect(() => {
    measureAll().catch(() => {});
    api.drives().then(setDrives).catch(() => setDrives([]));
    api.startupList().then(setStartup).catch(() => setStartup([]));
    api.operations(20).then(setOps).catch(() => setOps([]));
    api.spaceStats().then((s) => setFreed(s.lifetime_bytes)).catch(() => {});
  }, []);

  const reclaim = defaultReclaimable(clean, !!env?.elevated);
  const measuring = clean.pending.size > 0 || !clean.catalogue.length;
  const enabled = (startup ?? []).filter((a) => a.entry.enabled);
  const startupCost = enabled.reduce((n, a) => n + a.impact.est_ms, 0);
  const heavy = [...enabled].sort((a, b) => b.impact.est_ms - a.impact.est_ms).slice(0, 3);
  const biggest = useMemo(() => [...apps].filter((a) => a.size_bytes).sort((a, b) => (b.size_bytes ?? 0) - (a.size_bytes ?? 0)).slice(0, 5), [apps]);
  const totalAppBytes = apps.reduce((n, a) => n + (a.size_bytes ?? 0), 0);
  const recent = (ops ?? []).filter((o) => !o.dry_run).slice(0, 4);
  const sec = (ms: number) => (ms / 1000).toLocaleString(lang, { maximumFractionDigits: 1 });

  return (
    <div className="page">
      <PageHero title={t("ov.title")} sub={t("ov.sub")} art={ill.overviewHero}
        stats={[
          { label: t("ov.statApps"), value: apps.length.toLocaleString(lang) },
          { label: t("ov.statStartup"), value: startup ? `${sec(startupCost)} ${t("start.secondsShort")}` : "…" },
          { label: t("ov.statFreed"), value: bytes(freed) || "0 B", tone: "ok" },
        ]} />
      <div className="page-body">
        <section className="ov-hero">
          <img src={ill.cleanHero} alt="" className="ov-hero-art" draggable={false} />
          <div className="grow">
            <span className="ov-kicker-free">{t("ov.reclaimLead")}</span>
            <b className="ov-big num">{measuring && !reclaim.total ? <Spinner /> : bytes(reclaim.total) || "0 B"}</b>
            <div className="ov-split num">
              <span><i className="dot junk" />{t("clean.junk")} <b>{bytes(reclaim.junk) || "0 B"}</b></span>
              <span><i className="dot browser" />{t("clean.browser")} <b>{bytes(reclaim.browser) || "0 B"}</b></span>
              <span><i className="dot privacy" />{t("clean.privacy")} <b>{bytes(reclaim.privacy) || "0 B"}</b></span>
              {measuring && <span className="faint">{t("ov.stillMeasuring")}</span>}
            </div>
          </div>
          <button className="btn danger lg" onClick={() => go("cleaner")}>{t("ov.toCleaner")} <ArrowRight size={16} /></button>
        </section>

        <div className="ov-grid">
          <section className="panel">
            <header><HardDrive size={16} /><h2>{t("ov.disks")}</h2></header>
            {drives === null ? <Spinner /> : drives.map((d) => {
              const used = d.total - d.free;
              const pct = used / d.total;
              return (
                <div key={d.root} className="disk">
                  <div className="row-flex">
                    <b>{d.label ? `${d.label} (${d.root})` : d.root}</b>
                    <span className="grow" />
                    <span className="num muted">{t("ov.free", { free: bytes(d.free), total: bytes(d.total) })}</span>
                  </div>
                  <div className="disk-bar" data-tight={pct > 0.9 || undefined}><i style={{ width: `${pct * 100}%` }} /></div>
                </div>
              );
            })}
          </section>

          <section className="panel">
            <header><Rocket size={16} /><h2>{t("ov.startup")}</h2><span className="grow" /><button className="link-btn" onClick={() => go("startup")}>{t("ov.manage")} <ArrowRight size={14} /></button></header>
            {startup === null ? <Spinner /> : (
              <>
                <p className="ov-line">{t("ov.startupLine", { n: enabled.length })} <b className="num">{sec(startupCost)} {t("start.seconds")}</b></p>
                <ul className="mini-list">
                  {heavy.map((a) => (
                    <li key={a.entry.source + a.entry.name}>
                      <span className="grow trunc">{displayName(a.entry.name)}</span>
                      <span className="num muted">{a.impact.est_ms} ms</span>
                    </li>
                  ))}
                </ul>
              </>
            )}
          </section>

          <section className="panel">
            <header><Trash2 size={16} /><h2>{t("ov.biggest")}</h2><span className="grow" /><button className="link-btn" onClick={() => go("apps")}>{t("ov.allApps", { n: apps.length })} <ArrowRight size={14} /></button></header>
            <p className="ov-line">{t("ov.appsLine", { size: bytes(totalAppBytes) || "0 B" })}</p>
            <ul className="mini-list">
              {biggest.map((a) => (
                <li key={a.id}>
                  <AppIcon src={icons[a.id]} name={a.name} size={22} />
                  <span className="grow trunc">{a.name}</span>
                  <span className="num muted">{bytes(a.size_bytes)}</span>
                  <button className="btn sm ghost danger-text" onClick={() => onUninstall([a])}>{t("apps.uninstall")}</button>
                </li>
              ))}
            </ul>
          </section>

          <section className="panel">
            <header><HistoryIcon size={16} /><h2>{t("ov.recent")}</h2><span className="grow" /><button className="link-btn" onClick={() => go("history")}>{t("ov.history")} <ArrowRight size={14} /></button></header>
            {ops === null ? <Spinner /> : !recent.length ? (
              <div className="ov-empty">
                <img src={ill.historyEmpty} alt="" draggable={false} />
                <span className="muted">{t("hist.emptyD")}</span>
              </div>
            ) : (
              <>
                <p className="ov-line">{t("hist.freedLead")} <b className="num ok-text">{bytes(freed) || "0 B"}</b></p>
                <ul className="mini-list">
                  {recent.map((o) => (
                    <li key={o.id}>
                      <span className="grow trunc">{o.kind === "uninstall" ? o.app_name : o.kind === "clean" ? t("hist.kind.clean") : o.app_name ?? o.kind}</span>
                      <span className="num muted">{new Date(o.started_at).toLocaleDateString(lang, { day: "numeric", month: "short" })}</span>
                      <span className="num ok-text">{o.bytes_reclaimed ? bytes(o.bytes_reclaimed) : ""}</span>
                    </li>
                  ))}
                </ul>
              </>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}
