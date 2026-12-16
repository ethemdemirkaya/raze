import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowDownAZ, CalendarDays, Download, HardDrive, RefreshCw, Search, Trash2, X } from "lucide-react";
import { Select } from "../Select";
import { save } from "@tauri-apps/plugin-dialog";
import { api, bytes, sourceLabel, type InstalledApp } from "../api";
import { AppIcon, Empty, Spinner, PageHero } from "../components";
import { useT } from "../i18n";
import { ill } from "../illustrations";

type SortKey = "name" | "size" | "date";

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
  const [sort, setSort] = useState<SortKey>("name");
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
    const list = apps.filter((a) =>
      !needle || a.name.toLocaleLowerCase(lang).includes(needle) || (a.publisher ?? "").toLocaleLowerCase(lang).includes(needle));
    const by: Record<SortKey, (a: InstalledApp, b: InstalledApp) => number> = {
      name: (a, b) => a.name.localeCompare(b.name, lang),
      size: (a, b) => (b.size_bytes ?? -1) - (a.size_bytes ?? -1),
      date: (a, b) => (b.install_date ?? "").localeCompare(a.install_date ?? ""),
    };
    return [...list].sort(by[sort]);
  }, [apps, q, sort, lang]);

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

  useEffect(() => {
    document.querySelector(`[data-app-id="${CSS.escape(selectedId ?? "")}"]`)?.scrollIntoView({ block: "nearest" });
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
        <Select label={t("apps.sortLabel")} value={sort} onChange={setSort} minWidth={170} options={[
          { value: "name", label: t("apps.sort.name"), icon: <ArrowDownAZ size={16} /> },
          { value: "size", label: t("apps.sort.size"), icon: <HardDrive size={16} /> },
          { value: "date", label: t("apps.sort.date"), icon: <CalendarDays size={16} /> },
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
      <div className="split" data-detail={selected ? "" : undefined}>
        <div className="content apps-table" tabIndex={0} onKeyDown={onKey} aria-label={t("apps.title")}>
          {!loading && !shown.length ? (
            <Empty title={q ? t("apps.noMatch", { q }) : t("apps.none")} image={ill.pickApp}>{q ? t("apps.noMatchHint") : null}</Empty>
          ) : (
            <>
              <div className="app-cols" aria-hidden="true">
                <span /><span /><span>{t("apps.colName")}</span><span>{t("apps.publisher")}</span>
                <span>{t("apps.installed")}</span><span className="r">{t("apps.size")}</span><span />
              </div>
              <ul className="app-list" role="listbox" aria-multiselectable="false">
                {shown.map((a) => (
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
                    <span className="num size">{bytes(a.size_bytes) || "—"}</span>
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
