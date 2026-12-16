import { useEffect, useState, type ReactNode } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { Crosshair, Download, FolderSearch, RefreshCw, Eraser, Files, Flame, Hammer, MousePointerClick, Puzzle, Radar, Trash2, Undo2, Upload } from "lucide-react";
import { api, bytes, errorText, type BrowserExtension, type Change, type DuplicateGroup, type InstallLog, type InstalledApp, type LiveBatch, type Leftover, type TraceSummary } from "../api";
import { AppIcon, Banner, Spinner, PageHero, ErrorBanner } from "../components";
import { ill } from "../illustrations";
import { useConfirm } from "../confirm";
import { useT } from "../i18n";

type Toast = (msg: string, action?: { label: string; run: () => void }) => void;
type Review = (app: InstalledApp, items: Leftover[], kind: string) => void;

type ToolId = "hunter" | "orphans" | "forced" | "trace" | "extensions" | "shred" | "wipe" | "dupes";

export function ToolsView({ icons, onUninstall, onReview, toast }: {
  icons: Record<string, string>;
  onUninstall: (apps: InstalledApp[]) => void;
  onReview: Review;
  toast: Toast;
}) {
  const { t } = useT();
  const [active, setActive] = useState<ToolId>(() => (new URLSearchParams(location.search).get("tool") as ToolId) || "hunter");
  const tools: { id: ToolId; icon: ReactNode; title: string; desc: string; body: ReactNode }[] = [
    { id: "hunter", icon: <Crosshair />, title: t("tools.hunter"), desc: t("tools.hunterD"), body: <Hunter icons={icons} onUninstall={onUninstall} /> },
    { id: "orphans", icon: <FolderSearch />, title: t("tools.orphans"), desc: t("tools.orphansD"), body: <Orphans onReview={onReview} /> },
    { id: "forced", icon: <Hammer />, title: t("tools.forced"), desc: t("tools.forcedD"), body: <Forced onReview={onReview} /> },
    { id: "trace", icon: <Radar />, title: t("tools.trace"), desc: t("tools.traceD"), body: <Trace onReview={onReview} /> },
    { id: "extensions", icon: <Puzzle />, title: t("tools.ext"), desc: t("tools.extD"), body: <Extensions toast={toast} /> },
    { id: "shred", icon: <Flame />, title: t("tools.shred"), desc: t("tools.shredD"), body: <Shredder toast={toast} /> },
    { id: "wipe", icon: <Eraser />, title: t("clean.wipe"), desc: t("clean.wipeD"), body: <Wipe toast={toast} /> },
    { id: "dupes", icon: <Files />, title: t("tools.dupes"), desc: t("tools.dupesD"), body: <Dupes /> },
  ];
  const current = tools.find((x) => x.id === active)!;

  return (
    <div className="page">
      <PageHero title={t("tools.title")} sub={t("tools.sub")} art={ill.toolsHero} />
      <div className="tools">
        <nav className="tool-nav" aria-label={t("tools.title")}>
          {tools.map((x) => (
            <button key={x.id} aria-current={x.id === active ? "page" : undefined} onClick={() => setActive(x.id)}>
              <span className="tile-icon">{x.icon}</span>
              <span className="grow">{x.title}</span>
            </button>
          ))}
        </nav>
        <section className="tool-panel" aria-labelledby="tool-title">
          <div className="tool-panel-head">
            <span className="tile-icon lg">{current.icon}</span>
            <div>
              <h2 id="tool-title">{current.title}</h2>
              <p>{current.desc}</p>
            </div>
          </div>
          <div className="stack" key={current.id}>{current.body}</div>
        </section>
      </div>
    </div>
  );
}

function Wipe({ toast }: { toast: Toast }) {
  const { t } = useT();
  const confirm = useConfirm();
  const [volume, setVolume] = useState("C:");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function run() {
    if (!(await confirm({ title: t("confirm.wipeTitle"), message: t("clean.wipeAsk", { v: volume }), confirmLabel: t("clean.wipeBtn"), danger: true, image: ill.cleanHero }))) return;
    setBusy(true);
    setError(null);
    try {
      await api.wipeFreeSpace(volume);
      toast(t("common.done"));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      {error && <ErrorBanner error={error} />}
      <div className="row-flex">
        <label className="field">
          <span>{t("tools.volume")}</span>
          <input className="input" style={{ width: 90 }} value={volume} onChange={(e) => setVolume(e.target.value)} />
        </label>
        <span className="grow" />
        <button className="btn danger" disabled={busy} onClick={run}>{busy ? <Spinner /> : null} {t("clean.wipeBtn")}</button>
      </div>
      {busy && <Banner kind="info">{t("tools.wipeRunning")}</Banner>}
    </>
  );
}

function Hunter({ icons, onUninstall }: { icons: Record<string, string>; onUninstall: (apps: InstalledApp[]) => void }) {
  const { t } = useT();
  const [path, setPath] = useState("");
  const [hit, setHit] = useState<InstalledApp | null | undefined>(undefined);
  const [aiming, setAiming] = useState(false);
  const find = async (p: string) => setHit(await api.hunt(p));

  async function aim() {
    setAiming(true);
    setHit(undefined);
    try {
      const [exe, owner] = await api.huntWindow();
      if (exe) {
        setPath(exe);
        setHit(owner);
      }
    } finally {
      setAiming(false);
    }
  }

  return (
    <>
      <div className="aim">
        <button className="btn primary lg" disabled={aiming} onClick={aim}>
          {aiming ? <Spinner /> : <MousePointerClick size={16} />} {aiming ? t("tools.aiming") : t("tools.aim")}
        </button>
        <span className="muted">{aiming ? t("tools.aimingD") : t("tools.aimD")}</span>
      </div>
      <div className="or"><span>{t("tools.or")}</span></div>
      <div className="row-flex">
        <input className="input grow mono" placeholder={"C:\\…\\program.exe"} value={path} onChange={(e) => setPath(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && find(path)} aria-label={t("tools.hunter")} />
        <button className="btn" onClick={async () => { const p = await open({ multiple: false }); if (typeof p === "string") { setPath(p); find(p); } }}>{t("tools.browse")}</button>
        <button className="btn" disabled={!path} onClick={() => find(path)}>{t("tools.identify")}</button>
      </div>
      {hit === null && <Banner kind="info">{t("tools.noOwner")}</Banner>}
      {hit && (
        <div className="row-flex found">
          <AppIcon src={icons[hit.id]} name={hit.name} />
          <div className="grow"><b>{hit.name}</b> <span className="muted">{hit.publisher}</span></div>
          <button className="btn danger" onClick={() => onUninstall([hit])}>{t("apps.uninstall")}</button>
        </div>
      )}
      <Running icons={icons} onUninstall={onUninstall} />
    </>
  );
}

/** Tray and background programs have no window to click: list what is running instead. */
function Running({ icons, onUninstall }: { icons: Record<string, string>; onUninstall: (apps: InstalledApp[]) => void }) {
  const { t, lang } = useT();
  const [list, setList] = useState<Awaited<ReturnType<typeof api.runningApps>> | null>(null);
  const [busy, setBusy] = useState(false);
  const [all, setAll] = useState(false);
  const load = async () => { setBusy(true); try { setList(await api.runningApps()); } finally { setBusy(false); } };
  const shown = (list ?? []).filter((r) => all || r.owner);

  return (
    <div className="running">
      <div className="row-flex">
        <div className="grow">
          <div className="section-title">{t("tools.running")}</div>
          <p className="muted small">{t("tools.runningD")}</p>
        </div>
        {list && (
          <label className="select-all">
            <input type="checkbox" className="check" checked={all} onChange={(e) => setAll(e.target.checked)} />
            {t("tools.runningAll", { n: list.length })}
          </label>
        )}
        <button className="btn" onClick={load} disabled={busy}>{busy ? <Spinner /> : <RefreshCw size={15} />} {list ? t("apps.refresh") : t("tools.runningShow")}</button>
      </div>
      {list && (shown.length === 0 ? <p className="muted">{t("tools.runningNone")}</p> : (
        <ul className="rows">
          {shown.map((r) => (
            <li key={r.exe}><div className="row-item">
              <AppIcon src={r.owner ? icons[r.owner.id] : undefined} name={r.owner?.name ?? r.name} />
              <span className="grow">
                <span className="row-title">{r.owner?.name ?? r.name}{r.processes > 1 && <span className="badge">{t("tools.procs", { n: r.processes.toLocaleString(lang) })}</span>}</span>
                <span className="row-sub mono trunc" title={r.exe}>{r.exe}</span>
              </span>
              {r.owner
                ? <button className="btn danger-ghost" onClick={() => onUninstall([r.owner!])}><Trash2 /> {t("apps.uninstall")}</button>
                : <span className="faint small">{t("tools.noOwnerShort")}</span>}
            </div></li>
          ))}
        </ul>
      ))}
    </div>
  );
}

function Forced({ onReview }: { onReview: Review }) {
  const { t } = useT();
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const [publisher, setPublisher] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function run() {
    setBusy(true);
    setError(null);
    try {
      const [app, items] = await api.scanForced(name, folder, publisher, "advanced");
      onReview(app, items, "forced");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      {error && <ErrorBanner error={error} />}
      <div className="row-flex">
        <input className="input grow" placeholder={t("tools.name")} value={name} onChange={(e) => setName(e.target.value)} aria-label={t("tools.name")} />
        <input className="input grow" placeholder={t("tools.pub")} value={publisher} onChange={(e) => setPublisher(e.target.value)} aria-label={t("tools.pub")} />
      </div>
      <div className="row-flex">
        <input className="input grow mono" placeholder={t("tools.folder")} value={folder} onChange={(e) => setFolder(e.target.value)} aria-label={t("tools.folder")} />
        <button className="btn" onClick={async () => { const p = await open({ directory: true }); if (typeof p === "string") setFolder(p); }}>{t("tools.browse")}</button>
        <button className="btn danger" disabled={name.trim().length < 2 || busy} onClick={run}>{busy ? <Spinner /> : null} {t("tools.find")}</button>
      </div>
    </>
  );
}

function Trace({ onReview }: { onReview: Review }) {
  const { t, lang } = useT();
  const [traces, setTraces] = useState<TraceSummary[]>([]);
  const [library, setLibrary] = useState<InstallLog[]>([]);
  const [label, setLabel] = useState("");
  const [installer, setInstaller] = useState<string | null>(null);
  const [pending, setPending] = useState<number | null>(null);
  const [busy, setBusy] = useState<"begin" | "finish" | null>(null);
  const [result, setResult] = useState<{ roots: Change[]; linked: string | null } | null>(null);
  const [live, setLive] = useState<{ total: number; events: [string, string][] }>({ total: 0, events: [] });
  const [error, setError] = useState<string | null>(null);
  const [snap, setSnap] = useState<{ done: number; total: number; items: number } | null>(null);
  const reload = () => { api.traces().then(setTraces); api.libraryList().then(setLibrary); };

  // Snapshot progress while the before/after picture is being taken.
  useEffect(() => {
    if (!busy) { setSnap(null); return; }
    const un = listen<{ done: number; total: number; items: number }>("trace-progress", (e) => setSnap(e.payload));
    return () => { un.then((f) => f()); };
  }, [busy]);
  const snapBar = busy && (
    <div className="snap-progress" role="status">
      <div className="row-flex">
        <span className="grow">{t(busy === "begin" ? "tools.snapBefore" : "tools.snapAfter")}</span>
        <span className="num muted">{snap ? t("tools.snapItems", { n: snap.items.toLocaleString(lang), done: snap.done, total: snap.total }) : ""}</span>
      </div>
      <progress max={snap?.total || 1} value={snap?.done ?? 0} aria-label={t("tools.snapBefore")} />
      <p className="footnote">{t("tools.snapNote")}</p>
    </div>
  );

  useEffect(() => { api.tracePending().then(setPending); reload(); }, []);
  useEffect(() => {
    if (pending == null) return;
    const un = listen<LiveBatch>("trace-live", (e) =>
      setLive((prev) => ({ total: e.payload.total, events: [...prev.events, ...e.payload.events].slice(-60) })));
    return () => { un.then((f) => f()); };
  }, [pending]);

  async function begin() {
    setBusy("begin");
    setError(null);
    setResult(null);
    setLive({ total: 0, events: [] });
    try {
      setPending(await api.traceBegin(label || (lang === "tr" ? "Kurulum" : "Install"), installer ?? undefined));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  async function finish() {
    setBusy("finish");
    try {
      const [, roots, linked] = await api.traceFinish();
      setResult({ roots, linked });
      setPending(null);
      reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  async function rollback(tr: TraceSummary) {
    const items = await api.rollbackItems(tr.id);
    onReview({
      id: `trace:${tr.id}`, name: tr.label, version: null, publisher: null, install_date: null, install_location: null,
      uninstall_command: null, quiet_uninstall_command: null, size_bytes: null, arch: "any",
      source: { kind: "registry", hive: "HKLM", view: "any", key: "" }, icon_path: null, system_component: false, user_scope: null,
    }, items, "rollback");
  }

  async function exportLog(tr: TraceSummary) {
    const path = await save({ defaultPath: `${tr.label.replace(/[\\/:*?"<>|]/g, "_")}.raze-log.json`, filters: [{ name: "Raze install log", extensions: ["json"] }] });
    if (path) await api.traceExport(tr.id, tr.label, path).catch((e) => setError(errorText(e)));
  }

  async function importLog() {
    const p = await open({ multiple: false, filters: [{ name: "Raze install log", extensions: ["json"] }] });
    if (typeof p !== "string") return;
    try {
      await api.libraryImport(p);
      reload();
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <>
      {error && <ErrorBanner error={error} />}
      {pending == null ? (
        <>
          <div className="row-flex">
            <input className="input grow" placeholder={t("tools.traceLabel")} value={label} onChange={(e) => setLabel(e.target.value)} aria-label={t("tools.traceLabel")} />
            <button className="btn" onClick={async () => {
              const p = await open({ multiple: false, filters: [{ name: "Installer", extensions: ["exe", "msi", "msix", "appx"] }] });
              if (typeof p === "string") { setInstaller(p); if (!label) setLabel(p.split(/[\\/]/).pop() ?? p); }
            }}>{t("tools.traceChoose")}</button>
            <button className="btn primary" disabled={busy != null} onClick={begin}>{busy === "begin" ? <Spinner /> : <Radar size={15} />} {busy === "begin" ? t("tools.snapshotting") : t("tools.traceStart")}</button>
          </div>
          {installer && <div className="mono muted">{installer}</div>}
          {snapBar}
          <p className="footnote">{t("tools.traceNote")}</p>
        </>
      ) : (
        <div className="live">
          <div className="row-flex">
            <span className="live-dot" aria-hidden="true" />
            <span className="grow">{t("tools.tracing", { id: pending })}</span>
            <span className="num muted">{t("tools.liveCount", { n: live.total.toLocaleString(lang) })}</span>
            <button className="btn primary" disabled={busy != null} onClick={finish}>{busy === "finish" ? <Spinner /> : null} {t("tools.traceDone")}</button>
          </div>
          {snapBar}
          <ol className="live-feed mono" aria-live="polite">
            {live.events.length === 0 && <li className="faint">{t("tools.liveWaiting")}</li>}
            {live.events.slice().reverse().map(([kind, path], i) => (
              <li key={i}><span className={`live-kind ${kind}`}>{t(`tools.live.${kind}` as "tools.live.added")}</span>{path}</li>
            ))}
          </ol>
        </div>
      )}
      {result && (
        <Banner kind="ok">
          {t("tools.traceRecorded", { n: result.roots.length })}
          {result.linked ? ` ${t("tools.linked", { name: result.linked })}` : ""}
        </Banner>
      )}

      {traces.length > 0 && (
        <div>
          <div className="section-title">{t("tools.traces")}</div>
          <ul className="rows">
            {traces.map((tr) => (
              <li key={tr.id}><div className="row-item">
                <span className="grow"><span className="row-title">{tr.label}</span><span className="row-sub num">{t("tools.changes", { n: tr.changes.toLocaleString(lang) })}{tr.app_id ? ` · ${t("tools.linkedShort")}` : ""}</span></span>
                <button className="btn sm ghost" disabled={!tr.finished_at} onClick={() => exportLog(tr)} title={t("tools.exportLog")}><Download size={14} /> {t("tools.exportLog")}</button>
                <button className="btn sm" disabled={!tr.finished_at} onClick={() => rollback(tr)}><Undo2 size={13} /> {t("tools.rollback")}</button>
              </div></li>
            ))}
          </ul>
        </div>
      )}

      <div>
        <div className="row-flex">
          <div className="section-title grow">{t("tools.library")}</div>
          <button className="btn sm" onClick={importLog}><Upload size={14} /> {t("tools.importLog")}</button>
        </div>
        <p className="footnote" style={{ marginBottom: 8 }}>{t("tools.libraryD")}</p>
        {library.length > 0 && (
          <ul className="rows">
            {library.map((l) => (
              <li key={l.app_name}><div className="row-item">
                <span className="grow"><span className="row-title">{l.app_name}</span><span className="row-sub num">{t("tools.changes", { n: l.items.length })} · {l.created}</span></span>
                <button className="btn sm ghost icon-only" aria-label={t("tools.remove")} onClick={() => api.libraryRemove(l.app_name).then(reload)}><Trash2 size={15} /></button>
              </div></li>
            ))}
          </ul>
        )}
      </div>
    </>
  );
}

function Extensions({ toast }: { toast: Toast }) {
  const { t } = useT();
  const confirm = useConfirm();
  const [list, setList] = useState<BrowserExtension[] | null>(null);
  const [q, setQ] = useState("");
  const [error, setError] = useState<string | null>(null);
  const reload = () => api.extensionsList().then(setList).catch((e) => setError(errorText(e)));
  useEffect(() => { reload(); }, []);

  async function remove(e: BrowserExtension) {
    if (!(await confirm({ title: t("confirm.extTitle"), message: t("tools.extAsk", { name: e.name, browser: e.browser }), confirmLabel: t("tools.remove"), danger: true, image: ill.extensionsHero, dontAskKey: "extension-remove" }))) return;
    setError(null);
    try {
      const op = await api.extensionRemove(e);
      toast(t("tools.extRemoved", { name: e.name }), {
        label: t("hist.undo"),
        run: async () => {
          await api.undo(op).catch((err) => setError(errorText(err)));
          toast(t("hist.restored", { n: 1 }));
          reload();
        },
      });
      reload();
    } catch (err) {
      const msg = errorText(err);
      setError(msg.startsWith("close ") ? t("tools.extClose", { browser: e.browser }) : msg);
    }
  }

  const needle = q.trim().toLowerCase();
  const shown = (list ?? []).filter((e) => !needle || e.name.toLowerCase().includes(needle) || e.browser.toLowerCase().includes(needle));
  const browsers = [...new Set(shown.map((e) => e.browser))];

  return (
    <>
      {error && <ErrorBanner error={error} />}
      <input className="input" placeholder={t("tools.extSearch")} value={q} onChange={(e) => setQ(e.target.value)} aria-label={t("tools.extSearch")} />
      {list === null ? <Spinner /> : !shown.length ? <p className="footnote">{t("tools.extNone")}</p> : browsers.map((b) => (
        <div key={b}>
          <div className="section-title">{b}</div>
          <ul className="rows">
            {shown.filter((e) => e.browser === b).map((e) => (
              <li key={e.browser + e.profile_dir + e.id}><div className="row-item" data-off={!e.enabled || undefined}>
                <span className="grow">
                  <span className="row-title">{e.name}{!e.enabled && <span className="badge">{t("tools.extOff")}</span>}</span>
                  <span className="row-sub">{e.profile} · {e.version} · {t("tools.extPerms", { n: e.permissions })}</span>
                </span>
                <button className="btn sm ghost danger-text" onClick={() => remove(e)}><Trash2 size={14} /> {t("tools.remove")}</button>
              </div></li>
            ))}
          </ul>
        </div>
      ))}
      <p className="footnote">{t("tools.extNote")}</p>
    </>
  );
}

function Shredder({ toast }: { toast: Toast }) {
  const { t } = useT();
  const confirm = useConfirm();
  const [paths, setPaths] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function add(directory: boolean) {
    const p = await open({ multiple: !directory, directory });
    if (typeof p === "string") setPaths([...paths, p]);
    else if (Array.isArray(p)) setPaths([...paths, ...p]);
  }

  async function run() {
    if (!(await confirm({ title: t("confirm.shredTitle"), message: t("tools.shredAsk", { n: paths.length }), confirmLabel: t("tools.shredBtn"), danger: true, image: ill.uninstall }))) return;
    setBusy(true);
    setError(null);
    try {
      await api.shredPaths(paths, "dod3");
      toast(t("common.done"));
      setPaths([]);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      {error && <ErrorBanner error={error} />}
      {paths.map((p) => (
        <div key={p} className="row-flex mono"><span className="grow trunc">{p}</span><button className="btn sm ghost" onClick={() => setPaths(paths.filter((x) => x !== p))}>{t("tools.remove")}</button></div>
      ))}
      <div className="row-flex">
        <button className="btn" onClick={() => add(false)}>{t("tools.addFiles")}</button>
        <button className="btn" onClick={() => add(true)}>{t("tools.addFolder")}</button>
        <span className="grow" />
        <button className="btn danger" disabled={!paths.length || busy} onClick={run}>{busy ? <Spinner /> : null} {t("tools.shredBtn")}</button>
      </div>
    </>
  );
}

function Dupes() {
  const { t } = useT();
  const [dirs, setDirs] = useState<string[]>([]);
  const [groups, setGroups] = useState<DuplicateGroup[] | null>(null);
  const [busy, setBusy] = useState(false);
  const total = (groups ?? []).reduce((s, g) => s + g.size * g.duplicates.length, 0);

  return (
    <>
      <div className="row-flex">
        <span className="grow mono trunc">{dirs.join("; ") || t("tools.noFolders")}</span>
        <button className="btn" onClick={async () => { const p = await open({ directory: true }); if (typeof p === "string") setDirs([...dirs, p]); }}>{t("tools.addFolder")}</button>
        <button className="btn primary" disabled={!dirs.length || busy} onClick={async () => { setBusy(true); try { setGroups(await api.findDuplicates(dirs)); } finally { setBusy(false); } }}>
          {busy ? <Spinner /> : null} {t("tools.dupesFind")}
        </button>
      </div>
      {groups && (
        <div>
          <div className="muted num" style={{ marginBottom: 6 }}>{t("tools.groups", { n: groups.length, size: bytes(total) })}</div>
          {groups.slice(0, 100).map((g) => (
            <div key={g.sha256} style={{ padding: "6px 0", borderTop: "1px solid var(--line)" }}>
              <div className="row-flex"><span className="num">{bytes(g.size)} × {g.duplicates.length + 1}</span><span className="mono grow trunc">{g.keep}</span><span className="badge ok">{t("tools.keep")}</span></div>
              {g.duplicates.map((d) => <div key={d} className="mono muted trunc" style={{ paddingLeft: 16 }}>{d}</div>)}
            </div>
          ))}
        </div>
      )}
    </>
  );
}

function Orphans({ onReview }: { onReview: Review }) {
  const { t } = useT();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [none, setNone] = useState(false);

  async function scan() {
    setBusy(true);
    setError(null);
    setNone(false);
    try {
      const [app, items] = await api.orphansScan(t("tools.orphans"));
      if (items.length) onReview(app, items, "orphans");
      else setNone(true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      {error && <ErrorBanner error={error} />}
      <ul className="bullets muted">
        <li>{t("tools.orphansHow1")}</li>
        <li>{t("tools.orphansHow2")}</li>
        <li>{t("tools.orphansHow3")}</li>
      </ul>
      <div className="row-flex">
        <button className="btn primary" disabled={busy} onClick={scan}>
          {busy ? <Spinner /> : <FolderSearch size={15} />} {busy ? t("tools.orphansScanning") : t("tools.orphansScan")}
        </button>
      </div>
      {none && <Banner kind="ok">{t("tools.orphansNone")}</Banner>}
    </>
  );
}
