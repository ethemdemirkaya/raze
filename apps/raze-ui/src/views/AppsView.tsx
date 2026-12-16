import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowDown, ArrowUp, ArrowUpDown, Download, FolderOpen, KeyRound, RefreshCw, Search, Trash2, X } from "lucide-react";
import { save } from "@tauri-apps/plugin-dialog";
import { api, bytes, sourceLabel, type InstalledApp } from "../api";
import { AppIcon, Empty, PageHero, Segmented, Spinner } from "../components";
import { useT } from "../i18n";
import { ill } from "../illustrations";

type SortKey = "name" | "publisher" | "size" | "date";
type Filter = "all" | "desktop" | "store" | "packages";

export function AppsView({ apps, icons, loading, onRefresh, onUninstall, focusSearch, toast }: {
  toast: (msg: string) => void;
  apps: InstalledApp[];
  icons: Record<string, string>;
  loading: boolean;
  onRefresh: () => void;
  onUninstall: (apps: InstalledApp[]) => void;
  focusSearch: number;
}) {
  const { t, lang } = useT();
  const [q, setQ] = useState("");
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>({ key: "name", desc: false });
  const [filter, setFilter] = useState<Filter>("all");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => { if (focusSearch) searchRef.current?.focus(); }, [focusSearch]);

  // Dev preview only: `?select=<n>` opens the detail of the n-th app.
  useEffect(() => {
    const n = import.meta.env.DEV ? new URLSearchParams(location.search).get("select") : null;
    if (n != null && apps[Number(n)]) setSelectedId(apps[Number(n)].id);
  }, [apps]);

  const shown = useMemo(() => {
    const needle = q.trim().toLocaleLowerCase(lang);
    const list = apps.filter((a) => {
      if (filter === "desktop" && a.source.kind !== "registry") return false;
      if (filter === "store" && a.source.kind !== "msix") return false;
      if (filter === "packages" && !(a.managed_by || ["winget", "chocolatey", "scoop"].includes(a.source.kind))) return false;
      return !needle || a.name.toLocaleLowerCase(lang).includes(needle) || (a.publisher ?? "").toLocaleLowerCase(lang).includes(needle);
    });
    // Ascending by default; size and date read best largest/newest first, so their first click is descending.
    const by: Record<SortKey, (a: InstalledApp, b: InstalledApp) => number> = {
      name: (a, b) => a.name.localeCompare(b.name, lang),
      publisher: (a, b) => (a.publisher ?? "\uffff").localeCompare(b.publisher ?? "\uffff", lang) || a.name.localeCompare(b.name, lang),
      size: (a, b) => (a.size_bytes ?? -1) - (b.size_bytes ?? -1),
      date: (a, b) => (a.install_date ?? "").localeCompare(b.install_date ?? ""),
    };
    const dir = sort.desc ? -1 : 1;
    return [...list].sort((a, b) => dir * by[sort.key](a, b));
  }, [apps, q, sort, filter, lang]);

  const counts = useMemo(() => ({
    all: apps.length,
    desktop: apps.filter((a) => a.source.kind === "registry").length,
    store: apps.filter((a) => a.source.kind === "msix").length,
    packages: apps.filter((a) => a.managed_by || ["winget", "chocolatey", "scoop"].includes(a.source.kind)).length,
  }), [apps]);

  function sortBy(key: SortKey) {
    setSort((s) => (s.key === key ? { key, desc: !s.desc } : { key, desc: key === "size" || key === "date" }));
  }

  function SortHead({ k, label, right }: { k: SortKey; label: string; right?: boolean }) {
    const active = sort.key === k;
    return (
      <button className={`col-sort ${right ? "r" : ""}`} data-active={active || undefined} onClick={() => sortBy(k)}
        aria-sort={active ? (sort.desc ? "descending" : "ascending") : "none"}>
        {label}
        {active ? (sort.desc ? <ArrowDown size={13} /> : <ArrowUp size={13} />) : <ArrowUpDown size={13} className="col-sort-idle" />}
      </button>
    );
  }

  const selected = apps.find((a) => a.id === selectedId) ?? null;
  const batch = apps.filter((a) => checked.has(a.id));

  function toggle(id: string) {
    const n = new Set(checked);
    if (n.has(id)) n.delete(id);
    else n.add(id);
    setChecked(n);
  }

  function onKey(e: React.KeyboardEvent) {
    if (!shown.length) return;
    const i = shown.findIndex((a) => a.id === selectedId);
    if (e.key === "ArrowDown") { e.preventDefault(); setSelectedId(shown[Math.min(i + 1, shown.length - 1)].id); }
    if (e.key === "ArrowUp") { e.preventDefault(); setSelectedId(shown[Math.max(i - 1, 0)].id); }
    if (e.key === "Escape") setSelectedId(null);
    if ((e.key === "Delete" || e.key === "Enter") && selected) onUninstall([selected]);
    if (e.key === " " && selected) { e.preventDefault(); toggle(selected.id); }
  }

  // Windowed rendering: with many apps only the rows in view (plus a margin) are drawn.
  const ROW = 58;
  const VIRTUAL_FROM = 150;
  const listRef = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ top: 0, height: 900 });
  const virtual = shown.length > VIRTUAL_FROM;
  const first = virtual ? Math.max(0, Math.floor(view.top / ROW) - 10) : 0;
  const last = virtual ? Math.min(shown.length, Math.ceil((view.top + view.height) / ROW) + 10) : shown.length;

  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    const update = () => setView({ top: Math.max(0, el.scrollTop - 40), height: el.clientHeight });
    update();
    el.addEventListener("scroll", update, { passive: true });
    window.addEventListener("resize", update);
    return () => { el.removeEventListener("scroll", update); window.removeEventListener("resize", update); };
  }, [loading]);

  // Keep the selected row in view (it may not be rendered yet when windowed).
  useEffect(() => {
    const el = listRef.current;
    const i = shown.findIndex((a) => a.id === selectedId);
    if (!el || i < 0) return;
    const rowTop = i * ROW + 40;
    if (rowTop < el.scrollTop + 40) el.scrollTop = rowTop - 40;
    else if (rowTop + ROW > el.scrollTop + el.clientHeight) el.scrollTop = rowTop + ROW - el.clientHeight;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedId]);

  return (
    <>
      <PageHero title={t("apps.title")} sub={t("apps.lead")} art={ill.appsHero}
        stats={[
          { label: t("ov.statApps"), value: apps.length.toLocaleString(lang) },
          { label: t("hero.totalSize"), value: bytes(apps.reduce((n, a) => n + (a.size_bytes ?? 0), 0)) || "0 B" },
        ]}
        actions={batch.length > 0 ? (
          <>
            <button className="btn" onClick={() => setChecked(new Set())}>{t("apps.clear")}</button>
            <button className="btn danger" onClick={() => onUninstall(batch)}><Trash2 /> {t("apps.batch", { n: batch.length })}</button>
          </>
        ) : undefined} />
      <div className="toolbar">
        <div className="search">
          <Search />
          <input ref={searchRef} className="input" placeholder={t("apps.search")} value={q}
            onChange={(e) => setQ(e.target.value)} aria-label={t("apps.search")}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" && shown[0]) {
                setSelectedId(shown[0].id);
                (document.querySelector(".apps-table") as HTMLElement)?.focus();
              }
            }} />
        </div>
        <Segmented label={t("apps.filter")} value={filter} onChange={setFilter} options={[
          { value: "all", label: `${t("apps.f.all")} ${counts.all}` },
          { value: "desktop", label: `${t("apps.f.desktop")} ${counts.desktop}` },
          { value: "store", label: `${t("apps.f.store")} ${counts.store}` },
          ...(counts.packages ? [{ value: "packages" as const, label: `${t("apps.f.packages")} ${counts.packages}` }] : []),
        ]} />
        <span className="grow" />
        {loading ? <Spinner label={t("apps.loading")} /> : (
          <>
            <button className="btn ghost" onClick={async () => {
              const p = await save({ defaultPath: "raze-uygulamalar.csv", filters: [{ name: "CSV", extensions: ["csv"] }, { name: "JSON", extensions: ["json"] }] });
              if (p) { await api.exportApps(p); toast(t("apps.exported")); }
            }}><Download /> {t("apps.export")}</button>
            <button className="btn ghost" onClick={onRefresh} title="F5"><RefreshCw /> {t("apps.refresh")}</button>
          </>
        )}
      </div>
      <div className="split" data-detail={selected ? "" : undefined} data-batch={batch.length ? "" : undefined}>
        <div ref={listRef} className="content apps-table" tabIndex={0} onKeyDown={onKey} aria-label={t("apps.title")}>
          {loading && !apps.length ? (
            <ul className="app-list" aria-busy="true" aria-label={t("apps.loading")}>
              {Array.from({ length: 12 }, (_, i) => (
                <li key={i} className="app-row skeleton">
                  <span /><span className="sk sk-icon" />
                  <span className="grow"><span className="sk" style={{ width: `${45 + ((i * 23) % 40)}%` }} /><span className="sk sm" style={{ width: "22%" }} /></span>
                  <span className="sk" style={{ width: `${40 + ((i * 17) % 45)}%` }} />
                  <span className="sk" style={{ width: "70%" }} />
                  <span className="sk" style={{ width: "60%", justifySelf: "end" }} />
                  <span />
                </li>
              ))}
            </ul>
          ) : !loading && !shown.length ? (
            <Empty title={q ? t("apps.noMatch", { q }) : t("apps.none")} image={ill.pickApp}>{q ? t("apps.noMatchHint") : null}</Empty>
          ) : (
            <>
              <div className="app-cols">
                <input type="checkbox" className="check pick-all" aria-label={t("apps.selectAll")} title={t("apps.selectAll")}
                  checked={shown.length > 0 && shown.every((a) => checked.has(a.id))}
                  ref={(el) => { if (el) el.indeterminate = shown.some((a) => checked.has(a.id)) && !shown.every((a) => checked.has(a.id)); }}
                  onChange={(e) => {
                    const n = new Set(checked);
                    for (const a of shown) {
                      if (e.target.checked) n.add(a.id);
                      else n.delete(a.id);
                    }
                    setChecked(n);
                  }} />
                <span />
                <SortHead k="name" label={t("apps.colName")} />
                <SortHead k="publisher" label={t("apps.publisher")} />
                <SortHead k="date" label={t("apps.installed")} />
                <SortHead k="size" label={t("apps.size")} right />
                <span />
              </div>
              <ul className="app-list" role="listbox" aria-multiselectable="false"
                style={virtual ? { paddingTop: first * ROW, paddingBottom: (shown.length - last) * ROW } : undefined}>
                {shown.slice(first, last).map((a) => (
                  <li key={a.id} data-app-id={a.id} role="option" aria-selected={a.id === selectedId} className="app-row"
                    onClick={() => setSelectedId(a.id === selectedId ? null : a.id)} onDoubleClick={() => onUninstall([a])}>
                    <input type="checkbox" className="check pick" checked={checked.has(a.id)} aria-label={a.name}
                      onClick={(e) => e.stopPropagation()} onChange={() => toggle(a.id)} data-on={checked.has(a.id) || undefined} />
                    <AppIcon src={icons[a.id]} name={a.name} />
                    <div className="cell-name">
                      <b>{a.name}</b>
                      <span>{a.version ?? ""}</span>
                    </div>
                    <span className="publisher trunc">{a.publisher ?? t("apps.unknownPublisher")}</span>
                    <span className="num muted date">{a.install_date ?? "—"}</span>
                    <span className="num size">{a.size_bytes ? bytes(a.size_bytes) : "—"}</span>
                    <button className="btn sm ghost row-action" title={t("apps.uninstall")} aria-label={`${t("apps.uninstall")} ${a.name}`}
                      onClick={(e) => { e.stopPropagation(); onUninstall([a]); }}><Trash2 /></button>
                  </li>
                ))}
              </ul>
            </>
          )}
        </div>
        {selected && (
          <aside className="detail" aria-label={selected.name}>
            <button className="btn sm ghost icon-only detail-close" aria-label={t("common.close")} onClick={() => setSelectedId(null)}><X size={16} /></button>
            <Detail app={selected} icon={icons[selected.id]} onUninstall={onUninstall} />
          </aside>
        )}
      </div>
    </>
  );
}

function Detail({ app, icon, onUninstall }: { app: InstalledApp; icon?: string; onUninstall: (apps: InstalledApp[]) => void }) {
  const { t } = useT();
  return (
    <div className="detail-inner">
      <AppIcon src={icon} name={app.name} size={64} />
      <h2>{app.name}</h2>
      <div className="muted">{app.publisher ?? t("apps.unknownPublisher")}</div>
      <div className="facts">
        <div><b className="num">{bytes(app.size_bytes) || "—"}</b><span>{t("apps.size")}</span></div>
        <div><b className="num">{app.version ?? "—"}</b><span>{t("apps.version")}</span></div>
        <div><b className="num">{app.install_date ?? "—"}</b><span>{t("apps.installed")}</span></div>
      </div>
      <button className="btn danger lg wide" onClick={() => onUninstall([app])}><Trash2 /> {t("apps.uninstall")}</button>
      <p className="faint" style={{ fontSize: 12, margin: "14px 0" }}>{t("apps.how")}</p>
      <div className="detail-links">
        {app.install_location && (
          <button className="btn sm" onClick={() => api.reveal("folder", app.install_location!.replace(/\\+$/, "")).catch(() => {})}>
            <FolderOpen size={14} /> {t("reveal.folder")}
          </button>
        )}
        {app.source.kind === "registry" && app.source.key && (
          <button className="btn sm" onClick={() => api.reveal("registry_key", (app.source as { key: string }).key).catch(() => {})}>
            <KeyRound size={14} /> {t("reveal.registry")}
          </button>
        )}
      </div>
      <details className="tech">
        <summary>{t("apps.details")}</summary>
        <dl className="kv selectable">
          <dt>{t("apps.source")}</dt><dd>{sourceLabel(app.source)}{app.managed_by ? ` + ${sourceLabel(app.managed_by)}` : ""} · {app.arch}</dd>
          <dt>{t("apps.folder")}</dt><dd className="mono">{app.install_location ?? "—"}</dd>
          <dt>{t("apps.uninstaller")}</dt><dd className="mono">{app.uninstall_command ?? "—"}</dd>
          <dt>ID</dt><dd className="mono faint">{app.id}</dd>
        </dl>
      </details>
    </div>
  );
}
