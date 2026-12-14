import { useState } from "react";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { Crosshair, Files, Flame, Hammer } from "lucide-react";
import { api, bytes, errorText, type Depth, type DuplicateGroup, type InstalledApp, type Leftover, type ShredMethod } from "../api";
import { Banner, Segmented, Spinner } from "../components";

export function ToolsView({ onUninstall, onReview, toast }: {
  onUninstall: (apps: InstalledApp[]) => void;
  onReview: (app: InstalledApp, items: Leftover[], kind: string) => void;
  toast: (msg: string) => void;
}) {
  return (
    <>
      <div className="head">
        <h1>Tools</h1>
        <span className="sub">For the apps and files the list can't handle.</span>
      </div>
      <div className="content">
        <div className="stack" style={{ maxWidth: 860 }}>
          <Hunter onUninstall={onUninstall} />
          <Forced onReview={onReview} />
          <Shredder toast={toast} />
          <Dupes />
        </div>
      </div>
    </>
  );
}

function Hunter({ onUninstall }: { onUninstall: (apps: InstalledApp[]) => void }) {
  const [path, setPath] = useState("");
  const [hit, setHit] = useState<InstalledApp | null | undefined>(undefined);

  async function pick() {
    const p = await open({ multiple: false });
    if (typeof p === "string") {
      setPath(p);
      setHit(await api.hunt(p));
    }
  }

  return (
    <section className="card stack">
      <div className="row-flex"><Crosshair size={18} /><b className="grow">Hunter</b></div>
      <div className="muted">Point at any file, shortcut or program and Raze finds the app it belongs to. Handy for tray icons and apps missing from the list under another name.</div>
      <div className="row-flex">
        <input className="input grow mono" placeholder="C:\Path\to\program.exe" value={path} onChange={(e) => setPath(e.target.value)}
          onKeyDown={async (e) => e.key === "Enter" && setHit(await api.hunt(path))} aria-label="File to identify" />
        <button className="btn" onClick={pick}>Browse…</button>
        <button className="btn primary" disabled={!path} onClick={async () => setHit(await api.hunt(path))}>Identify</button>
      </div>
      {hit === null && <Banner kind="info">No installed app owns this path. Use Forced removal below.</Banner>}
      {hit && (
        <div className="row-flex">
          <div className="grow"><b>{hit.name}</b> <span className="muted">{hit.publisher}</span></div>
          <button className="btn danger" onClick={() => onUninstall([hit])}>Uninstall</button>
        </div>
      )}
    </section>
  );
}

function Forced({ onReview }: { onReview: (app: InstalledApp, items: Leftover[], kind: string) => void }) {
  const [name, setName] = useState("");
  const [folder, setFolder] = useState("");
  const [publisher, setPublisher] = useState("");
  const [depth, setDepth] = useState<Depth>("advanced");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function run() {
    setBusy(true);
    setError(null);
    try {
      const [app, items] = await api.scanForced(name, folder, publisher, depth);
      onReview(app, items, "forced");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="card stack">
      <div className="row-flex"><Hammer size={18} /><b className="grow">Forced removal</b></div>
      <div className="muted">For broken, half-installed or never-registered apps: Raze skips the uninstaller and hunts traces by name, folder and publisher.</div>
      {error && <Banner kind="error">{error}</Banner>}
      <div className="row-flex">
        <input className="input grow" placeholder="App name (required)" value={name} onChange={(e) => setName(e.target.value)} aria-label="App name" />
        <input className="input grow" placeholder="Publisher (optional)" value={publisher} onChange={(e) => setPublisher(e.target.value)} aria-label="Publisher" />
      </div>
      <div className="row-flex">
        <input className="input grow mono" placeholder="Install folder (optional)" value={folder} onChange={(e) => setFolder(e.target.value)} aria-label="Install folder" />
        <button className="btn" onClick={async () => { const p = await open({ directory: true }); if (typeof p === "string") setFolder(p); }}>Browse…</button>
      </div>
      <div className="row-flex">
        <Segmented label="Depth" value={depth} onChange={setDepth} options={[{ value: "safe", label: "Safe" }, { value: "moderate", label: "Moderate" }, { value: "advanced", label: "Advanced" }]} />
        <span className="grow" />
        <button className="btn danger" disabled={name.trim().length < 2 || busy} onClick={run}>{busy ? <Spinner /> : null} Find traces</button>
      </div>
    </section>
  );
}

function Shredder({ toast }: { toast: (msg: string) => void }) {
  const [paths, setPaths] = useState<string[]>([]);
  const [method, setMethod] = useState<ShredMethod>("dod3");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function add(directory: boolean) {
    const p = await open({ multiple: !directory, directory });
    if (typeof p === "string") setPaths([...paths, p]);
    else if (Array.isArray(p)) setPaths([...paths, ...p]);
  }

  async function run() {
    if (!(await ask(`Permanently overwrite and delete ${paths.length} item(s)? This cannot be undone.`, { title: "Raze", kind: "warning" }))) return;
    setBusy(true);
    setError(null);
    try {
      const n = await api.shredPaths(paths, method);
      toast(`Shredded ${n} file(s)`);
      setPaths([]);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="card stack">
      <div className="row-flex"><Flame size={18} /><b className="grow">Shred</b></div>
      <div className="muted">Overwrite files before deleting them so undelete tools find nothing. On SSDs, wear-levelling means no overwrite is guaranteed; full-disk encryption is the real protection there.</div>
      {error && <Banner kind="error">{error}</Banner>}
      {paths.map((p) => (
        <div key={p} className="row-flex mono"><span className="grow trunc">{p}</span><button className="btn sm ghost" onClick={() => setPaths(paths.filter((x) => x !== p))}>Remove</button></div>
      ))}
      <div className="row-flex">
        <button className="btn" onClick={() => add(false)}>Add files…</button>
        <button className="btn" onClick={() => add(true)}>Add folder…</button>
        <select className="input" value={method} onChange={(e) => setMethod(e.target.value as ShredMethod)} aria-label="Shred method">
          <option value="zero">1 pass, zeros</option>
          <option value="random">1 pass, random</option>
          <option value="dod3">DoD 5220.22-M, 3 passes</option>
          <option value="dod7">DoD 5220.22-M ECE, 7 passes</option>
          <option value="gutmann">Gutmann, 35 passes</option>
        </select>
        <span className="grow" />
        <button className="btn danger" disabled={!paths.length || busy} onClick={run}>{busy ? <Spinner /> : null} Shred</button>
      </div>
    </section>
  );
}

function Dupes() {
  const [dirs, setDirs] = useState<string[]>([]);
  const [groups, setGroups] = useState<DuplicateGroup[] | null>(null);
  const [busy, setBusy] = useState(false);
  const total = (groups ?? []).reduce((s, g) => s + g.size * g.duplicates.length, 0);

  return (
    <section className="card stack">
      <div className="row-flex"><Files size={18} /><b className="grow">Duplicate finder</b></div>
      <div className="muted">Finds byte-identical files (SHA-256) such as installers and runtimes copied into several leftover folders. Raze keeps the shortest path of each group.</div>
      <div className="row-flex">
        <span className="grow mono trunc">{dirs.join("; ") || "No folders chosen"}</span>
        <button className="btn" onClick={async () => { const p = await open({ directory: true }); if (typeof p === "string") setDirs([...dirs, p]); }}>Add folder…</button>
        <button className="btn primary" disabled={!dirs.length || busy} onClick={async () => { setBusy(true); try { setGroups(await api.findDuplicates(dirs)); } finally { setBusy(false); } }}>
          {busy ? <Spinner /> : null} Find duplicates
        </button>
      </div>
      {groups && (
        <div>
          <div className="muted num" style={{ marginBottom: 6 }}>{groups.length} group(s), {bytes(total)} reclaimable</div>
          {groups.slice(0, 100).map((g) => (
            <div key={g.sha256} style={{ padding: "6px 0", borderTop: "1px solid var(--line)" }}>
              <div className="row-flex"><span className="num">{bytes(g.size)} × {g.duplicates.length + 1}</span><span className="mono grow trunc">{g.keep}</span><span className="badge ok">keep</span></div>
              {g.duplicates.map((d) => <div key={d} className="mono muted trunc" style={{ paddingLeft: 16 }}>{d}</div>)}
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
