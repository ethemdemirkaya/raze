import { useEffect, useMemo, useRef, useState } from "react";
import { ask, save } from "@tauri-apps/plugin-dialog";
import { Brush, Download, MoreHorizontal, Puzzle, RefreshCw, Trash2, Undo2, Hammer, History as HistoryIcon } from "lucide-react";
import { api, bytes, errorText, type Operation } from "../api";
import { Banner, Empty, useAsync } from "../components";
import { useT } from "../i18n";
import { ill } from "../illustrations";
import { targetName } from "../targets";
import { SkeletonRows } from "./CleanerView";

const KIND_ICON: Record<string, typeof Trash2> = {
  uninstall: Trash2,
  forced: Hammer,
  clean: Brush,
  privacy: Brush,
  rollback: Undo2,
  extension: Puzzle,
};

export function HistoryView({ toast }: { toast: (msg: string) => void }) {
  const { t, lang } = useT();
  const ops = useAsync(() => api.operations(300));
  const backups = useAsync(api.backups);
  const stats = useAsync(api.spaceStats);
  const [error, setError] = useState<string | null>(null);
  const [showPreviews, setShowPreviews] = useState(false);
  const backupFor = new Map((backups.data ?? []).map((b) => [b.operation_id, b]));
  const reload = () => { ops.reload(); backups.reload(); stats.reload(); };

  const title = (o: Operation) => {
    if (o.kind === "clean" || o.kind === "privacy") {
      const ids = (o.app_name ?? "").replace(/^[a-z]+:\s*/, "").split(",").map((s) => s.trim()).filter(Boolean);
      const first = ids.slice(0, 2).map((id) => targetName(id, lang)).join(", ");
      return `${t(o.kind === "privacy" ? "hist.kind.privacy" : "hist.kind.clean")}: ${first}${ids.length > 2 ? ` +${ids.length - 2}` : ""}`;
    }
    if (o.kind === "rollback") return t("hist.kind.rollback", { name: o.app_name ?? "" });
    if (o.kind === "extension") return `${t("hist.kind.extension")}: ${o.app_name ?? ""}`;
    return o.app_name ?? o.kind;
  };

  const groups = useMemo(() => {
    const list = (ops.data ?? []).filter((o) => showPreviews || !o.dry_run);
    const today = new Date();
    const key = (d: Date) => d.toDateString();
    const yesterday = new Date(today.getTime() - 86_400_000);
    const out: { label: string; items: Operation[] }[] = [];
    for (const o of list) {
      const d = new Date(o.started_at);
      const label = key(d) === key(today) ? t("hist.today") : key(d) === key(yesterday) ? t("hist.yesterday")
        : d.toLocaleDateString(lang, { day: "numeric", month: "long", year: "numeric" });
      const g = out.find((x) => x.label === label);
      if (g) g.items.push(o);
      else out.push({ label, items: [o] });
    }
    return out;
  }, [ops.data, showPreviews, lang, t]);

  const previews = (ops.data ?? []).filter((o) => o.dry_run).length;

  async function undo(id: number) {
    setError(null);
    try {
      const [n, errors] = await api.undo(id);
      toast(t("hist.restored", { n }));
      if (errors.length) setError(errors.join("\n"));
      reload();
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function purge(id: number) {
    if (!(await ask(t("hist.purgeAsk", { id }), { title: "Raze", kind: "warning" }))) return;
    await api.purgeBackup(id).catch((e) => setError(errorText(e)));
    reload();
  }

  async function exportReport(id: number) {
    const path = await save({ defaultPath: `raze-${id}.html`, filters: [{ name: "Report", extensions: ["html", "json"] }] });
    if (path) {
      await api.exportReport(id, path);
      toast(t("hist.saved"));
    }
  }

  const s = stats.data;

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <h1>{t("hist.title")}</h1>
          <p>{t("hist.sub")}</p>
        </div>
        <button className="btn ghost" onClick={reload} title={t("apps.refresh")}><RefreshCw /> {t("apps.refresh")}</button>
      </header>

      <div className="page-body">
        {error && <Banner kind="error"><span style={{ whiteSpace: "pre-wrap" }}>{error}</span></Banner>}

        {s && s.operations > 0 && (
          <div className="summary-line">
            <span>
              {t("hist.freedLead")} <b className="num ok-text">{bytes(s.lifetime_bytes) || "0 B"}</b>{" "}
              <span className="muted num">· {t("hist.opsItems", { ops: s.operations, items: s.items_removed.toLocaleString(lang) })}</span>
            </span>
            <span className="grow" />
            {previews > 0 && (
              <label className="select-all">
                <input type="checkbox" className="check" checked={showPreviews} onChange={(e) => setShowPreviews(e.target.checked)} />
                {t("hist.showPreviews", { n: previews })}
              </label>
            )}
          </div>
        )}

        {ops.loading && !ops.data ? <SkeletonRows n={5} /> : !groups.length ? (
          <Empty title={t("hist.empty")} image={ill.historyEmpty}>{t("hist.emptyD")}</Empty>
        ) : groups.map((g) => (
          <section key={g.label} className="block">
            <h2 className="day">{g.label}</h2>
            <ul className="rows">
              {g.items.map((o) => {
                const b = backupFor.get(o.id);
                const canUndo = !!b && !b.undone && o.status !== "undone" && !o.dry_run && o.items_removed > 0;
                const Icon = KIND_ICON[o.kind] ?? HistoryIcon;
                const time = new Date(o.started_at).toLocaleTimeString(lang, { hour: "2-digit", minute: "2-digit" });
                return (
                  <li key={o.id}>
                    <div className="row-item" data-off={o.status === "undone" || o.dry_run || undefined}>
                      <span className="tile-icon"><Icon /></span>
                      <span className="grow">
                        <span className="row-title">
                          {title(o)}
                          {o.dry_run && <span className="badge">{t("hist.dry")}</span>}
                          {o.status === "failed" && <span className="badge signal">{t("hist.status.failed")}</span>}
                          {o.status === "partial" && <span className="badge warn">{t("hist.status.partial")}</span>}
                          {o.status === "undone" && <span className="badge">{t("hist.status.undone")}</span>}
                        </span>
                        <span className="row-sub num">
                          {time}
                          {!o.dry_run && o.items_removed > 0 && ` · ${t("hist.removedN", { n: o.items_removed.toLocaleString(lang) })}`}
                        </span>
                      </span>
                      {!o.dry_run && o.bytes_reclaimed > 0 && <b className="num freed">{bytes(o.bytes_reclaimed)}</b>}
                      {canUndo && <button className="btn sm" onClick={() => undo(o.id)}><Undo2 size={14} /> {t("hist.undo")}</button>}
                      <RowMenu
                        items={[
                          { label: t("hist.saveReport"), icon: <Download size={14} />, run: () => exportReport(o.id) },
                          ...(b ? [{ label: t("hist.purge"), icon: <Trash2 size={14} />, run: () => purge(o.id), danger: true }] : []),
                        ]}
                      />
                    </div>
                  </li>
                );
              })}
            </ul>
          </section>
        ))}
      </div>
    </div>
  );
}

type MenuItem = { label: string; icon: React.ReactNode; run: () => void; danger?: boolean };

/** A small overflow menu for actions that are needed rarely. */
function RowMenu({ items }: { items: MenuItem[] }) {
  const { t } = useT();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => !ref.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);
  return (
    <div className="menu" ref={ref} onKeyDown={(e) => e.key === "Escape" && setOpen(false)}>
      <button className="btn sm ghost icon-only" aria-haspopup="menu" aria-expanded={open} aria-label={t("hist.more")} onClick={() => setOpen(!open)}>
        <MoreHorizontal size={18} strokeWidth={2.75} />
      </button>
      {open && (
        <div className="menu-list" role="menu">
          {items.map((it) => (
            <button key={it.label} role="menuitem" className={it.danger ? "danger-text" : undefined} onClick={() => { setOpen(false); it.run(); }}>
              {it.icon} {it.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
