import { useEffect, useMemo, useRef, useState } from "react";
import { RefreshCw, Search, Trash2 } from "lucide-react";
import { bytes, sourceLabel, type Depth, type InstalledApp } from "../api";
import { Empty, Segmented, Spinner } from "../components";

type SortKey = "name" | "size" | "date" | "publisher";
type Filter = "all" | "win32" | "store" | "packages";

export function AppsView({ apps, loading, onRefresh, onUninstall, focusSearch }: {
  apps: InstalledApp[];
  loading: boolean;
  onRefresh: () => void;
  onUninstall: (apps: InstalledApp[], depth?: Depth) => void;
  focusSearch: number;
}) {
  const [q, setQ] = useState("");
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>({ key: "name", desc: false });
  const [filter, setFilter] = useState<Filter>("all");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => { if (focusSearch) searchRef.current?.focus(); }, [focusSearch]);

  const shown = useMemo(() => {
    const needle = q.trim().toLowerCase();
    let list = apps.filter((a) => {
      if (filter === "win32" && a.source.kind !== "registry") return false;
      if (filter === "store" && a.source.kind !== "msix") return false;
      if (filter === "packages" && !(a.managed_by || ["winget", "chocolatey", "scoop"].includes(a.source.kind))) return false;
      return !needle || a.name.toLowerCase().includes(needle) || (a.publisher ?? "").toLowerCase().includes(needle);
    });
    const dir = sort.desc ? -1 : 1;
    const cmp: Record<SortKey, (a: InstalledApp, b: InstalledApp) => number> = {
      name: (a, b) => a.name.localeCompare(b.name),
      size: (a, b) => (a.size_bytes ?? -1) - (b.size_bytes ?? -1),
      date: (a, b) => (a.install_date ?? "").localeCompare(b.install_date ?? ""),
      publisher: (a, b) => (a.publisher ?? "~").localeCompare(b.publisher ?? "~"),
    };
    list = [...list].sort((a, b) => dir * cmp[sort.key](a, b));
    return list;
  }, [apps, q, sort, filter]);

  const selected = apps.find((a) => a.id === selectedId) ?? null;
  const totalSize = shown.reduce((s, a) => s + (a.size_bytes ?? 0), 0);
  const batch = apps.filter((a) => checked.has(a.id));

  function header(key: SortKey, label: string, right = false) {
    const active = sort.key === key;
    return (
      <th className={`sortable ${right ? "r" : ""}`} aria-sort={active ? (sort.desc ? "descending" : "ascending") : "none"}
        onClick={() => setSort({ key, desc: active ? !sort.desc : key === "size" || key === "date" })}>
        {label}{active ? (sort.desc ? " ↓" : " ↑") : ""}
      </th>
    );
  }

  function onKey(e: React.KeyboardEvent) {
    if (!shown.length) return;
    const i = shown.findIndex((a) => a.id === selectedId);
    if (e.key === "ArrowDown") { e.preventDefault(); setSelectedId(shown[Math.min(i + 1, shown.length - 1)].id); }
    if (e.key === "ArrowUp") { e.preventDefault(); setSelectedId(shown[Math.max(i - 1, 0)].id); }
    if (e.key === "Delete" && selected) onUninstall([selected]);
    if (e.key === " " && selected && e.target === e.currentTarget) {
      e.preventDefault();
      toggle(selected.id);
    }
  }

  function toggle(id: string) {
    const n = new Set(checked);
    n.has(id) ? n.delete(id) : n.add(id);
    setChecked(n);
  }

  useEffect(() => {
    document.querySelector(`[data-app-id="${CSS.escape(selectedId ?? "")}"]`)?.scrollIntoView({ block: "nearest" });
  }, [selectedId]);

  return (
    <>
      <div className="head">
        <h1>Apps</h1>
        <span className="sub num">{shown.length} shown · {bytes(totalSize)}</span>
        <span className="spacer" />
        {batch.length > 0 && (
          <>
            <button className="btn ghost" onClick={() => setChecked(new Set())}>Clear</button>
            <button className="btn danger" onClick={() => onUninstall(batch)}><Trash2 /> Uninstall {batch.length}</button>
          </>
        )}
        <button className="btn ghost" onClick={onRefresh} disabled={loading} title="Reload (F5)"><RefreshCw /> Refresh</button>
      </div>
      <div className="toolbar">
        <div className="search">
          <Search />
          <input ref={searchRef} className="input" placeholder="Search apps and publishers" value={q}
            onChange={(e) => setQ(e.target.value)} aria-label="Search apps"
            onKeyDown={(e) => { if (e.key === "ArrowDown" && shown[0]) { setSelectedId(shown[0].id); (document.querySelector(".apps-table") as HTMLElement)?.focus(); } }} />
        </div>
        <Segmented label="Filter" value={filter} onChange={setFilter} options={[
          { value: "all", label: "All" }, { value: "win32", label: "Desktop" }, { value: "store", label: "Store" }, { value: "packages", label: "Package managers" },
        ]} />
        {loading && <Spinner label="Reading installed apps…" />}
      </div>
      <div className="split">
        <div className="content apps-table" tabIndex={0} onKeyDown={onKey} aria-label="Installed apps">
          {!loading && !shown.length ? (
            <Empty title={q ? `Nothing matches “${q}”` : "No apps found"}>
              {q ? "Try a shorter search, or use Tools → Forced removal for apps that are not registered." : null}
            </Empty>
          ) : (
            <table className="table">
              <thead>
                <tr>
                  <th style={{ width: 28 }} />
                  {header("name", "Name")}
                  <th>Version</th>
                  {header("size", "Size", true)}
                  {header("date", "Installed")}
                  <th>Arch</th>
                  <th>Source</th>
                </tr>
              </thead>
              <tbody>
                {shown.map((a) => (
                  <tr key={a.id} data-app-id={a.id} className="row" aria-selected={a.id === selectedId}
                    onClick={() => setSelectedId(a.id)} onDoubleClick={() => onUninstall([a])}>
                    <td>
                      <input type="checkbox" className="check" checked={checked.has(a.id)} aria-label={`Add ${a.name} to batch`}
                        onClick={(e) => e.stopPropagation()} onChange={() => toggle(a.id)} />
                    </td>
                    <td style={{ maxWidth: 360 }}>
                      <div className="cell-name"><b>{a.name}</b><span>{a.publisher ?? "Unknown publisher"}</span></div>
                    </td>
                    <td className="muted trunc" style={{ maxWidth: 130 }}>{a.version}</td>
                    <td className="r num">{bytes(a.size_bytes)}</td>
                    <td className="num muted">{a.install_date}</td>
                    <td className="muted">{a.arch}</td>
                    <td>
                      <span className="badge">{sourceLabel(a.source)}</span>
                      {a.managed_by && <span className="badge" style={{ marginLeft: 4 }}>{sourceLabel(a.managed_by)}</span>}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
        <aside className="detail" aria-label="App details">
          {selected ? <Detail app={selected} onUninstall={onUninstall} /> : (
            <Empty title="Select an app">
              <span>Arrow keys move, <span className="kbd">Del</span> uninstalls, <span className="kbd">Space</span> adds to a batch.</span>
            </Empty>
          )}
        </aside>
      </div>
    </>
  );
}

function Detail({ app, onUninstall }: { app: InstalledApp; onUninstall: (apps: InstalledApp[], depth?: Depth) => void }) {
  return (
    <div>
      <h2>{app.name}</h2>
      <div className="muted">{app.publisher ?? "Unknown publisher"}</div>
      <div className="row-flex" style={{ marginTop: 16 }}>
        <button className="btn danger" onClick={() => onUninstall([app])}><Trash2 /> Uninstall</button>
        <button className="btn" onClick={() => onUninstall([app], "advanced")}>Deep uninstall</button>
      </div>
      <dl className="kv selectable">
        <dt>Version</dt><dd>{app.version ?? "—"}</dd>
        <dt>Size</dt><dd className="num">{bytes(app.size_bytes) || "—"}</dd>
        <dt>Installed</dt><dd className="num">{app.install_date ?? "—"}</dd>
        <dt>Architecture</dt><dd>{app.arch}</dd>
        <dt>Source</dt><dd>{sourceLabel(app.source)}{app.managed_by ? `, managed by ${sourceLabel(app.managed_by)}` : ""}</dd>
        <dt>Scope</dt><dd>{app.user_scope ? `Another user (${app.user_scope})` : app.source.kind === "registry" && app.source.hive === "HKCU" ? "Current user" : "All users"}</dd>
        <dt>Folder</dt><dd className="mono">{app.install_location ?? "—"}</dd>
        <dt>Uninstaller</dt><dd className="mono">{app.uninstall_command ?? "—"}</dd>
        <dt>ID</dt><dd className="mono faint">{app.id}</dd>
      </dl>
      <p className="faint" style={{ fontSize: 12 }}>
        Uninstall runs the vendor's uninstaller, then scans for what it left behind. Nothing is removed until you review it, and every removal is backed up.
      </p>
    </div>
  );
}
