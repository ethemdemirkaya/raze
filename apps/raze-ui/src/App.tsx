import { Fragment, useCallback, useEffect, useMemo, useState } from "react";
import { Boxes, Brush, LayoutDashboard, Command, History, Rocket, Settings as SettingsIcon, ShieldCheck, Trash2, Wrench } from "lucide-react";
import { api, bytes, errorText, type Depth, type Drive, type Env, type InstalledApp, type Leftover } from "./api";
import { AppIcon, Logo, ErrorBanner } from "./components";
import { useConfirm } from "./confirm";
import { ill } from "./illustrations";
import { useT, type TKey } from "./i18n";
import { RemovalSheet } from "./RemovalSheet";
import { AppsView } from "./views/AppsView";
import { CleanerView } from "./views/CleanerView";
import { HistoryView } from "./views/HistoryView";
import { OverviewView } from "./views/OverviewView";
import { SettingsView } from "./views/SettingsView";
import { StartupView } from "./views/StartupView";
import { Onboarding, shouldOnboard } from "./Onboarding";
import { ToolsView } from "./views/ToolsView";

type ViewId = "overview" | "apps" | "cleaner" | "startup" | "tools" | "history" | "settings";

const NAV: { id: ViewId; label: TKey; icon: typeof Boxes; group?: TKey }[] = [
  { id: "overview", label: "nav.overview", icon: LayoutDashboard },
  { id: "apps", label: "nav.apps", icon: Boxes, group: "nav.groupRemove" },
  { id: "tools", label: "nav.tools", icon: Wrench },
  { id: "cleaner", label: "nav.cleaner", icon: Brush, group: "nav.groupCare" },
  { id: "startup", label: "nav.startup", icon: Rocket },
  { id: "history", label: "nav.history", icon: History, group: "nav.groupRecord" },
  { id: "settings", label: "nav.settings", icon: SettingsIcon },
];

type Sheet =
  | { mode: "uninstall"; apps: InstalledApp[]; depth?: Depth; quiet?: boolean }
  | { mode: "review"; app: InstalledApp; items: Leftover[]; kind: string };

export default function App() {
  const { t, lang } = useT();
  const [view, setView] = useState<ViewId>(() => {
    const v = new URLSearchParams(location.search).get("view");
    return NAV.some((n) => n.id === v) ? (v as ViewId) : "overview";
  });
  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [env, setEnv] = useState<Env | null>(null);
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [palette, setPalette] = useState(false);
  const [onboarding, setOnboarding] = useState(shouldOnboard);
  const [toastMsg, setToastMsg] = useState<{ text: string; action?: { label: string; run: () => void } } | null>(null);
  const [focusSearch, setFocusSearch] = useState(0);
  const [systemDrive, setSystemDrive] = useState<Drive | null>(null);
  useEffect(() => {
    const refresh = () => api.drives().then((d) => setSystemDrive(d.find((x) => x.root.toUpperCase() === "C:") ?? d[0] ?? null)).catch(() => {});
    refresh();
    const h = window.setInterval(refresh, 60_000);
    return () => window.clearInterval(h);
  }, []);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      // Registry first (instant), icons next, package managers last (seconds).
      setApps(await api.listApps(false));
      api.appIcons().then(setIcons).catch(() => {});
      setApps(await api.listApps(true));
      api.appIcons().then(setIcons).catch(() => {});
    } catch (e) {
      setError(errorText(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
    api.environment().then(setEnv);
    document.documentElement.lang = lang;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [load]);

  /** Show a toast; with an action it stays longer so there is time to use it. */
  const toast = useCallback((text: string, action?: { label: string; run: () => void }) => {
    const item = { text, action };
    setToastMsg(item);
    window.setTimeout(() => setToastMsg((cur) => (cur === item ? null : cur)), action ? 8000 : 3500);
  }, []);

  /** After a backed-up removal: say what happened and offer one-click undo. */
  const removedToast = useCallback((summary: { op: number; removed: number } | undefined) => {
    if (!summary || !summary.removed) return;
    toast(t("toast.removed", { n: summary.removed }), {
      label: t("hist.undo"),
      run: async () => {
        setToastMsg(null);
        try {
          const [n] = await api.undo(summary.op);
          toast(t("hist.restored", { n }));
          load();
        } catch (e) {
          setError(errorText(e));
        }
      },
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [toast, t, load]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((p) => !p);
      } else if (e.ctrlKey && /^[1-7]$/.test(e.key)) {
        e.preventDefault();
        setView(NAV[Number(e.key) - 1].id);
      } else if (e.key === "F5") {
        e.preventDefault();
        load();
      } else if (e.key === "/" && !(e.target instanceof HTMLInputElement)) {
        e.preventDefault();
        setView("apps");
        setFocusSearch((n) => n + 1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [load]);

  // Dev preview only: `?mock&confirm` shows the confirmation dialog.
  const confirmDemo = useConfirm();
  useEffect(() => {
    if (import.meta.env.DEV && new URLSearchParams(location.search).has("confirm")) {
      confirmDemo({ title: t("confirm.cleanTitle", { size: "26.6 GB" }), message: t("confirm.cleanMsg", { n: 7 }), confirmLabel: t("clean.run", { size: "26.6 GB" }), danger: true, image: ill.cleanHero, dontAskKey: "demo" });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Dev preview only: `?mock&wizard` opens the removal wizard on the first app.
  useEffect(() => {
    if (import.meta.env.DEV && apps.length && new URLSearchParams(location.search).has("wizard")) setSheet({ mode: "uninstall", apps: [apps[0]] });
  }, [apps]);

  const uninstall = async (list: InstalledApp[], depth?: Depth) => {
    const s = await api.settingsGet().catch(() => null);
    setSheet({ mode: "uninstall", apps: list, depth: depth ?? s?.default_depth, quiet: s?.quiet_uninstall });
  };
  const review = (app: InstalledApp, items: Leftover[], kind: string) => setSheet({ mode: "review", app, items, kind });

  return (
    <div className="shell">
      <nav className="side" aria-label="Raze">
        <div className="brand"><Logo /><b>raze</b></div>
        {NAV.map((n, i) => (
          <Fragment key={n.id}>
            {n.group && <div className="nav-group">{t(n.group)}</div>}
            <button className="nav-item" aria-current={view === n.id ? "page" : undefined} onClick={() => setView(n.id)}
              title={`${t(n.label)} (Ctrl+${i + 1})`}>
              <n.icon /> {t(n.label)}
            </button>
          </Fragment>
        ))}
        <div className="side-foot">
          <button className="nav-item" onClick={() => setPalette(true)} style={{ padding: "6px 0" }}>
            <Command /> {t("nav.commands")} <span className="kbd" style={{ marginLeft: "auto" }}>Ctrl K</span>
          </button>
          {env && (env.elevated ? (
            <div className="admin-badge"><ShieldCheck size={15} /> {t("nav.adminOn")}</div>
          ) : (
            <button className="btn sm" onClick={() => api.relaunchElevated()}><ShieldCheck /> {t("nav.admin")}</button>
          ))}
          {systemDrive && (
            <div className="side-disk" title={t("ov.free", { free: bytes(systemDrive.free), total: bytes(systemDrive.total) })}>
              <div className="row-flex"><span>{systemDrive.root}</span><span className="grow" /><span className="num">{t("nav.freeShort", { free: bytes(systemDrive.free) })}</span></div>
              <div className="disk-bar sm" data-tight={(systemDrive.total - systemDrive.free) / systemDrive.total > 0.9 || undefined}>
                <i style={{ width: `${((systemDrive.total - systemDrive.free) / systemDrive.total) * 100}%` }} />
              </div>
            </div>
          )}
          {env && <div className="faint">v{env.version}{env.portable ? " · portable" : ""} · {t("nav.footer")}</div>}
        </div>
      </nav>

      <main className="main">
        {error && <div style={{ padding: "12px 24px 0" }}><ErrorBanner error={error} /></div>}
        {view === "overview" && <OverviewView env={env} apps={apps} icons={icons} go={setView} onUninstall={uninstall} />}
        {view === "apps" && <AppsView apps={apps} icons={icons} loading={loading} onRefresh={load} onUninstall={uninstall} focusSearch={focusSearch} toast={toast} />}
        {view === "cleaner" && <CleanerView env={env} toast={toast} />}
        {view === "startup" && <StartupView toast={toast} />}
        {view === "tools" && <ToolsView icons={icons} onUninstall={uninstall} onReview={review} toast={toast} />}
        {view === "history" && <HistoryView toast={toast} />}
        {view === "settings" && <SettingsView env={env} toast={toast} />}
      </main>

      {sheet?.mode === "uninstall" && (
        <RemovalSheet mode="uninstall" apps={sheet.apps} icons={icons} initialDepth={sheet.depth} initialQuiet={sheet.quiet}
          onClose={(changed, summary) => { setSheet(null); if (changed) load(); removedToast(summary); }} />
      )}
      {sheet?.mode === "review" && (
        <RemovalSheet mode="review" app={sheet.app} items={sheet.items} kind={sheet.kind} icons={icons}
          onClose={(changed, summary) => { setSheet(null); if (summary) removedToast(summary); else if (changed) toast(t("common.done")); }} />
      )}
      {palette && (
        <Palette apps={apps} icons={icons} onClose={() => setPalette(false)}
          onView={(v) => { setView(v); setPalette(false); }}
          onUninstall={(a) => { setPalette(false); uninstall([a]); }} />
      )}
      {onboarding && <Onboarding onDone={() => setOnboarding(false)} />}
      {toastMsg && (
        <div className="toast" role="status">
          <span>{toastMsg.text}</span>
          {toastMsg.action && <button onClick={toastMsg.action.run}>{toastMsg.action.label}</button>}
        </div>
      )}
    </div>
  );
}

type Entry = { id: string; label: string; hint?: string; icon: React.ReactNode; run: () => void; score: number };

function Palette({ apps, icons, onClose, onView, onUninstall }: {
  apps: InstalledApp[];
  icons: Record<string, string>;
  onClose: () => void;
  onView: (v: ViewId) => void;
  onUninstall: (a: InstalledApp) => void;
}) {
  const { t, lang } = useT();
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);

  const entries = useMemo<Entry[]>(() => {
    const needle = q.trim().toLocaleLowerCase(lang);
    const score = (s: string) => {
      const x = s.toLocaleLowerCase(lang);
      if (!needle) return 1;
      if (x.startsWith(needle)) return 3;
      if (x.includes(needle)) return 2;
      let i = 0;
      for (const c of x) if (c === needle[i]) i++;
      return i === needle.length ? 1 : 0;
    };
    const views: Entry[] = NAV.map((n, i) => ({
      id: `view:${n.id}`, label: t("palette.go", { name: t(n.label) }), hint: `Ctrl ${i + 1}`,
      icon: <n.icon />, run: () => onView(n.id), score: score(t(n.label)),
    }));
    const appEntries: Entry[] = needle
      ? apps.map((a) => ({
          id: a.id, label: t("palette.uninstall", { name: a.name }), hint: a.publisher ?? "",
          icon: icons[a.id] ? <AppIcon src={icons[a.id]} name={a.name} size={16} /> : <Trash2 />,
          run: () => onUninstall(a), score: score(a.name),
        })).filter((e) => e.score > 0).sort((a, b) => b.score - a.score).slice(0, 30)
      : [];
    return [...views.filter((v) => v.score > 0), ...appEntries];
  }, [q, apps, icons, lang, t, onView, onUninstall]);

  useEffect(() => setSel(0), [q]);

  return (
    <div className="scrim" onClick={onClose}>
      <div className="palette" role="dialog" aria-label={t("nav.commands")} onClick={(e) => e.stopPropagation()}>
        <input autoFocus aria-label={t("palette.placeholder")} placeholder={t("palette.placeholder")} value={q} onChange={(e) => setQ(e.target.value)}
          aria-controls="palette-list" aria-activedescendant={entries[sel]?.id}
          onKeyDown={(e) => {
            if (e.key === "Escape") onClose();
            if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, entries.length - 1)); }
            if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
            if (e.key === "Enter") entries[sel]?.run();
          }} />
        <ul id="palette-list" role="listbox">
          {entries.map((e, i) => (
            <li key={e.id} id={e.id} role="option" aria-selected={i === sel} onMouseEnter={() => setSel(i)} onClick={e.run}>
              {e.icon} <span className="trunc">{e.label}</span> {e.hint && <span className="hint trunc">{e.hint}</span>}
            </li>
          ))}
          {!entries.length && <li className="muted">{t("palette.none")}</li>}
        </ul>
      </div>
    </div>
  );
}
