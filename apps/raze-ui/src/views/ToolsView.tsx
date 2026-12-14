import { useEffect, useState, type ReactNode } from "react";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { Crosshair, Eraser, Files, Flame, Hammer, Radar, Undo2 } from "lucide-react";
import { api, bytes, errorText, type Change, type DuplicateGroup, type InstalledApp, type Leftover, type TraceSummary } from "../api";
import { AppIcon, Banner, Spinner } from "../components";
import { useT } from "../i18n";

type Review = (app: InstalledApp, items: Leftover[], kind: string) => void;

type ToolId = "hunter" | "forced" | "trace" | "shred" | "wipe" | "dupes";

export function ToolsView({ icons, onUninstall, onReview, toast }: {
  icons: Record<string, string>;
  onUninstall: (apps: InstalledApp[]) => void;
  onReview: Review;
  toast: (msg: string) => void;
}) {
  const { t } = useT();
  const [active, setActive] = useState<ToolId>("hunter");
  const tools: { id: ToolId; icon: ReactNode; title: string; desc: string; body: ReactNode }[] = [
    { id: "hunter", icon: <Crosshair />, title: t("tools.hunter"), desc: t("tools.hunterD"), body: <Hunter icons={icons} onUninstall={onUninstall} /> },
    { id: "forced", icon: <Hammer />, title: t("tools.forced"), desc: t("tools.forcedD"), body: <Forced onReview={onReview} /> },
    { id: "trace", icon: <Radar />, title: t("tools.trace"), desc: t("tools.traceD"), body: <Trace onReview={onReview} /> },
    { id: "shred", icon: <Flame />, title: t("tools.shred"), desc: t("tools.shredD"), body: <Shredder toast={toast} /> },
    { id: "wipe", icon: <Eraser />, title: t("clean.wipe"), desc: t("clean.wipeD"), body: <Wipe toast={toast} /> },
    { id: "dupes", icon: <Files />, title: t("tools.dupes"), desc: t("tools.dupesD"), body: <Dupes /> },
  ];
  const current = tools.find((x) => x.id === active)!;

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <h1>{t("tools.title")}</h1>
          <p>{t("tools.sub")}</p>
        </div>
      </header>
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

function Wipe({ toast }: { toast: (msg: string) => void }) {
  const { t } = useT();
  const [volume, setVolume] = useState("C:");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  async function run() {
    if (!(await ask(t("clean.wipeAsk", { v: volume }), { title: "Raze", kind: "warning" }))) return;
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
      {error && <Banner kind="error">{error}</Banner>}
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
  const find = async (p: string) => setHit(await api.hunt(p));

  return (
    <>
      <div className="row-flex">
        <input className="input grow mono" placeholder="C:\…\program.exe" value={path} onChange={(e) => setPath(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && find(path)} aria-label={t("tools.hunter")} />
        <button className="btn" onClick={async () => { const p = await open({ multiple: false }); if (typeof p === "string") { setPath(p); find(p); } }}>{t("tools.browse")}</button>
        <button className="btn primary" disabled={!path} onClick={() => find(path)}>{t("tools.identify")}</button>
      </div>
      {hit === null && <Banner kind="info">{t("tools.noOwner")}</Banner>}
      {hit && (
        <div className="row-flex found">
          <AppIcon src={icons[hit.id]} name={hit.name} />
          <div className="grow"><b>{hit.name}</b> <span className="muted">{hit.publisher}</span></div>
          <button className="btn danger" onClick={() => onUninstall([hit])}>{t("apps.uninstall")}</button>
        </div>
      )}
    </>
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
      {error && <Banner kind="error">{error}</Banner>}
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
  const { t } = useT();
  const [traces, setTraces] = useState<TraceSummary[]>([]);
  const [label, setLabel] = useState("");
  const [installer, setInstaller] = useState<string | null>(null);
  const [pending, setPending] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [roots, setRoots] = useState<Change[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const reload = () => api.traces().then(setTraces);

  useEffect(() => { api.tracePending().then(setPending); reload(); }, []);

  async function begin() {
    setBusy(true);
    setError(null);
    setRoots(null);
    try {
      setPending(await api.traceBegin(label || "Kurulum", installer ?? undefined));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function finish() {
    setBusy(true);
    try {
      const [, r] = await api.traceFinish();
      setRoots(r);
      setPending(null);
      reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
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

  return (
    <>
      {error && <Banner kind="error">{error}</Banner>}
      {pending == null ? (
        <>
          <div className="row-flex">
            <input className="input grow" placeholder={t("tools.traceLabel")} value={label} onChange={(e) => setLabel(e.target.value)} aria-label={t("tools.traceLabel")} />
            <button className="btn" onClick={async () => {
              const p = await open({ multiple: false, filters: [{ name: "Installer", extensions: ["exe", "msi", "msix", "appx"] }] });
              if (typeof p === "string") { setInstaller(p); if (!label) setLabel(p.split(/[\\/]/).pop() ?? p); }
            }}>{t("tools.traceChoose")}</button>
            <button className="btn primary" disabled={busy} onClick={begin}>{busy ? <Spinner /> : null} {t("tools.traceStart")}</button>
          </div>
          {installer && <div className="mono muted">{installer}</div>}
          <div className="faint" style={{ fontSize: 12 }}>{t("tools.traceNote")}</div>
        </>
      ) : (
        <div className="row-flex">
          <Spinner />
          <span className="grow">{t("tools.tracing", { id: pending })}</span>
          <button className="btn primary" disabled={busy} onClick={finish}>{busy ? <Spinner /> : null} {t("tools.traceDone")}</button>
        </div>
      )}
      {roots && <Banner kind="ok">{t("tools.traceRecorded", { n: roots.length })}</Banner>}
      {traces.length > 0 && (
        <div>
          <div className="section-title">{t("tools.traces")}</div>
          {traces.map((tr) => (
            <div key={tr.id} className="row-flex" style={{ padding: "6px 0", borderTop: "1px solid var(--line)" }}>
              <b className="grow trunc">{tr.label}</b>
              <span className="muted num">{t("tools.changes", { n: tr.changes })}</span>
              <button className="btn sm" disabled={!tr.finished_at} onClick={() => rollback(tr)}><Undo2 size={13} /> {t("tools.rollback")}</button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}

function Shredder({ toast }: { toast: (msg: string) => void }) {
  const { t } = useT();
  const [paths, setPaths] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function add(directory: boolean) {
    const p = await open({ multiple: !directory, directory });
    if (typeof p === "string") setPaths([...paths, p]);
    else if (Array.isArray(p)) setPaths([...paths, ...p]);
  }

  async function run() {
    if (!(await ask(t("tools.shredAsk", { n: paths.length }), { title: "Raze", kind: "warning" }))) return;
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
      {error && <Banner kind="error">{error}</Banner>}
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
