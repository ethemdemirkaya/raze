import { useCallback, useEffect, useMemo, useState } from "react";
import { Boxes, Brush, Command, History, Rocket, Settings as SettingsIcon, ShieldCheck, Trash2, Wrench } from "lucide-react";
import { api, errorText, type Depth, type Env, type InstalledApp, type Leftover } from "./api";
import { AppIcon, Banner, Logo } from "./components";
import { useT, type TKey } from "./i18n";
import { RemovalSheet } from "./RemovalSheet";
import { AppsView } from "./views/AppsView";
import { CleanerView } from "./views/CleanerView";
import { HistoryView } from "./views/HistoryView";
import { SettingsView } from "./views/SettingsView";
import { StartupView } from "./views/StartupView";
import { ToolsView } from "./views/ToolsView";

type ViewId = "apps" | "cleaner" | "startup" | "tools" | "history" | "settings";

const NAV: { id: ViewId; label: TKey; icon: typeof Boxes }[] = [
  { id: "apps", label: "nav.apps", icon: Boxes },
  { id: "cleaner", label: "nav.cleaner", icon: Brush },
  { id: "startup", label: "nav.startup", icon: Rocket },
  { id: "tools", label: "nav.tools", icon: Wrench },
  { id: "history", label: "nav.history", icon: History },
  { id: "settings", label: "nav.settings", icon: SettingsIcon },
];

type Sheet =
  | { mode: "uninstall"; apps: InstalledApp[]; depth?: Depth; quiet?: boolean }
  | { mode: "review"; app: InstalledApp; items: Leftover[]; kind: string };

export default function App() {
  const { t, lang } = useT();
  const [view, setView] = useState<ViewId>(() => {
    const v = new URLSearchParams(location.search).get("view");
    return NAV.some((n) => n.id === v) ? (v as ViewId) : "apps";
  });
  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [env, setEnv] = useState<Env | null>(null);
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [palette, setPalette] = useState(false);
  const [toastMsg, setToastMsg] = useState<string | null>(null);
  const [focusSearch, setFocusSearch] = useState(0);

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

  const toast = useCallback((m: string) => {
    setToastMsg(m);
    window.setTimeout(() => setToastMsg((cur) => (cur === m ? null : cur)), 3500);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((p) => !p);
      } else if (e.ctrlKey && /^[1-6]$/.test(e.key)) {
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
          <button key={n.id} className="nav-item" aria-current={view === n.id ? "page" : undefined} onClick={() => setView(n.id)}
            title={`${t(n.label)} (Ctrl+${i + 1})`}>
            <n.icon /> {t(n.label)}
          </button>
        ))}
        <div className="side-foot">
          <button className="nav-item" onClick={() => setPalette(true)} style={{ padding: "6px 0" }}>
            <Command /> {t("nav.commands")} <span className="kbd" style={{ marginLeft: "auto" }}>Ctrl K</span>
          </button>
          {env && !env.elevated && (
            <button className="btn sm" onClick={() => api.relaunchElevated()}><ShieldCheck /> {t("nav.admin")}</button>
          )}
          {env && <div className="faint">v{env.version}{env.portable ? " · portable" : ""} · {t("nav.footer")}</div>}
        </div>
      </nav>

      <main className="main">
        {error && <div style={{ padding: "12px 24px 0" }}><Banner kind="error">{error}</Banner></div>}
        {view === "apps" && <AppsView apps={apps} icons={icons} loading={loading} onRefresh={load} onUninstall={uninstall} focusSearch={focusSearch} toast={toast} />}
        {view === "cleaner" && <CleanerView env={env} toast={toast} />}
        {view === "startup" && <StartupView />}
        {view === "tools" && <ToolsView icons={icons} onUninstall={uninstall} onReview={review} toast={toast} />}
        {view === "history" && <HistoryView toast={toast} />}
        {view === "settings" && <SettingsView env={env} toast={toast} />}
      </main>

      {sheet?.mode === "uninstall" && (
        <RemovalSheet mode="uninstall" apps={sheet.apps} icons={icons} initialDepth={sheet.depth} initialQuiet={sheet.quiet}
          onClose={(changed) => { setSheet(null); if (changed) load(); }} />
      )}
      {sheet?.mode === "review" && (
        <RemovalSheet mode="review" app={sheet.app} items={sheet.items} kind={sheet.kind} icons={icons}
          onClose={(changed) => { setSheet(null); if (changed) toast(t("common.done")); }} />
      )}
      {palette && (
        <Palette apps={apps} icons={icons} onClose={() => setPalette(false)}
          onView={(v) => { setView(v); setPalette(false); }}
          onUninstall={(a) => { setPalette(false); uninstall([a]); }} />
      )}
      {toastMsg && <div className="toast" role="status">{toastMsg}</div>}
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
        <input autoFocus placeholder={t("palette.placeholder")} value={q} onChange={(e) => setQ(e.target.value)}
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
