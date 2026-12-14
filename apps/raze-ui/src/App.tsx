import { Fragment, useCallback, useEffect, useMemo, useState } from "react";
import {
  BarChart3, Boxes, Brush, Command, History, Radar, Rocket, ShieldCheck, Trash2, Wrench,
} from "lucide-react";
import { api, errorText, type Depth, type Env, type InstalledApp, type Leftover } from "./api";
import { Banner, Logo } from "./components";
import { RemovalSheet } from "./RemovalSheet";
import { AppsView } from "./views/AppsView";
import { CleanerView } from "./views/CleanerView";
import { JournalView } from "./views/JournalView";
import { ReclaimedView } from "./views/ReclaimedView";
import { StartupView } from "./views/StartupView";
import { ToolsView } from "./views/ToolsView";
import { TraceView } from "./views/TraceView";

type ViewId = "apps" | "cleaner" | "startup" | "trace" | "tools" | "journal" | "reclaimed";

const NAV: { id: ViewId; label: string; icon: typeof Boxes; key: string }[] = [
  { id: "apps", label: "Apps", icon: Boxes, key: "1" },
  { id: "cleaner", label: "Cleaner", icon: Brush, key: "2" },
  { id: "startup", label: "Startup", icon: Rocket, key: "3" },
  { id: "trace", label: "Install tracing", icon: Radar, key: "4" },
  { id: "tools", label: "Tools", icon: Wrench, key: "5" },
  { id: "journal", label: "Journal", icon: History, key: "6" },
  { id: "reclaimed", label: "Space reclaimed", icon: BarChart3, key: "7" },
];

type Sheet =
  | { mode: "uninstall"; apps: InstalledApp[]; depth?: Depth }
  | { mode: "review"; app: InstalledApp; items: Leftover[]; kind: string };

export default function App() {
  const [view, setView] = useState<ViewId>("apps");
  const [apps, setApps] = useState<InstalledApp[]>([]);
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
      // Registry first (instant), then package managers (seconds) without blocking the list.
      setApps(await api.listApps(false));
      setApps(await api.listApps(true));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
    api.environment().then(setEnv);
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

  const uninstall = (list: InstalledApp[], depth?: Depth) => setSheet({ mode: "uninstall", apps: list, depth });
  const review = (app: InstalledApp, items: Leftover[], kind: string) => setSheet({ mode: "review", app, items, kind });

  return (
    <div className="shell">
      <nav className="side" aria-label="Sections">
        <div className="brand"><Logo /><b>raze</b></div>
        {NAV.map((n, i) => (
          <Fragment key={n.id}>
            {i === 5 && <div className="nav-sep" />}
            <button className="nav-item" aria-current={view === n.id ? "page" : undefined} onClick={() => setView(n.id)}
              title={`${n.label} (Ctrl+${n.key})`}>
              <n.icon /> {n.label}
            </button>
          </Fragment>
        ))}
        <div className="side-foot">
          <button className="nav-item" onClick={() => setPalette(true)} style={{ padding: "6px 0" }}>
            <Command /> Commands <span className="kbd" style={{ marginLeft: "auto" }}>Ctrl K</span>
          </button>
          {env && !env.elevated && (
            <button className="btn sm" onClick={() => api.relaunchElevated()} title="Some removals, cleaners and restore points need administrator rights">
              <ShieldCheck /> Run as administrator
            </button>
          )}
          {env && (
            <div className="faint">
              v{env.version}{env.portable ? " · portable" : ""}{env.elevated ? " · admin" : ""} · offline, no telemetry
            </div>
          )}
        </div>
      </nav>

      <main className="main">
        {error && <div style={{ padding: "12px 24px 0" }}><Banner kind="error">{error}</Banner></div>}
        {view === "apps" && <AppsView apps={apps} loading={loading} onRefresh={load} onUninstall={uninstall} focusSearch={focusSearch} />}
        {view === "cleaner" && <CleanerView env={env} toast={toast} />}
        {view === "startup" && <StartupView />}
        {view === "trace" && <TraceView onReview={review} />}
        {view === "tools" && <ToolsView onUninstall={uninstall} onReview={review} toast={toast} />}
        {view === "journal" && <JournalView toast={toast} />}
        {view === "reclaimed" && <ReclaimedView />}
      </main>

      {sheet?.mode === "uninstall" && (
        <RemovalSheet mode="uninstall" apps={sheet.apps} initialDepth={sheet.depth}
          onClose={(changed) => { setSheet(null); if (changed) load(); }} />
      )}
      {sheet?.mode === "review" && (
        <RemovalSheet mode="review" app={sheet.app} items={sheet.items} kind={sheet.kind}
          onClose={(changed) => { setSheet(null); if (changed) toast("Done. Undo from the Journal if needed."); }} />
      )}
      {palette && (
        <Palette apps={apps} onClose={() => setPalette(false)}
          onView={(v) => { setView(v); setPalette(false); }}
          onUninstall={(a) => { setPalette(false); uninstall([a]); }} />
      )}
      {toastMsg && <div className="toast" role="status">{toastMsg}</div>}
    </div>
  );
}

type Entry = { id: string; label: string; hint?: string; icon: typeof Boxes; run: () => void };

function Palette({ apps, onClose, onView, onUninstall }: {
  apps: InstalledApp[];
  onClose: () => void;
  onView: (v: ViewId) => void;
  onUninstall: (a: InstalledApp) => void;
}) {
  const [q, setQ] = useState("");
  const [sel, setSel] = useState(0);

  const entries = useMemo<Entry[]>(() => {
    const needle = q.trim().toLowerCase();
    const views: Entry[] = NAV.map((n) => ({ id: `view:${n.id}`, label: `Go to ${n.label}`, hint: `Ctrl ${n.key}`, icon: n.icon, run: () => onView(n.id) }));
    const score = (s: string) => {
      const t = s.toLowerCase();
      if (!needle) return 1;
      if (t.startsWith(needle)) return 3;
      if (t.includes(needle)) return 2;
      // subsequence match: "vsc" -> "Visual Studio Code"
      let i = 0;
      for (const c of t) if (c === needle[i]) i++;
      return i === needle.length ? 1 : 0;
    };
    const appEntries: Entry[] = needle
      ? apps.map((a) => ({ id: a.id, label: `Uninstall ${a.name}`, hint: a.publisher ?? "", icon: Trash2, run: () => onUninstall(a), s: score(a.name) }))
          .filter((e) => e.s > 0).sort((a, b) => b.s - a.s).slice(0, 30)
      : [];
    return [...views.filter((v) => score(v.label) > 0), ...appEntries];
  }, [q, apps, onView, onUninstall]);

  useEffect(() => setSel(0), [q]);

  return (
    <div className="scrim" onClick={onClose}>
      <div className="palette" role="dialog" aria-label="Command palette" onClick={(e) => e.stopPropagation()}>
        <input autoFocus placeholder="Type a command or an app to uninstall…" value={q} onChange={(e) => setQ(e.target.value)}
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
              <e.icon /> <span className="trunc">{e.label}</span> {e.hint && <span className="hint trunc">{e.hint}</span>}
            </li>
          ))}
          {!entries.length && <li className="muted">No matches</li>}
        </ul>
      </div>
    </div>
  );
}
