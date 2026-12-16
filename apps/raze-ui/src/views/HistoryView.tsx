import { useEffect, useMemo, useRef, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Brush, Download, FolderSearch, Rocket, Search, MoreHorizontal, Puzzle, RefreshCw, Trash2, Undo2, Hammer, History as HistoryIcon } from "lucide-react";
import { api, bytes, errorText, type Operation } from "../api";
import { Empty, useAsync, PageHero, ErrorBanner, Segmented } from "../components";
import { useConfirm } from "../confirm";
import { useT } from "../i18n";
import { ill } from "../illustrations";
import { targetName } from "../targets";
import { SkeletonRows } from "./CleanerView";

const KIND_ICON: Record<string, typeof Trash2> = {
  uninstall: Trash2,
  forced: Hammer,
  orphans: FolderSearch,
  clean: Brush,
  privacy: Brush,
  rollback: Undo2,
  extension: Puzzle,
  startup: Rocket,
};

type KindFilter = "all" | "uninstall" | "clean" | "startup" | "extension" | "rollback";
const KIND_GROUP: Record<string, KindFilter> = {
  uninstall: "uninstall",
  forced: "uninstall",
  orphans: "uninstall",
  clean: "clean",
  privacy: "clean",
  extension: "extension",
  rollback: "rollback",
  startup: "startup",
};

export function HistoryView({ toast }: { toast: (msg: string) => void }) {
  const { t, lang } = useT();
  const confirm = useConfirm();
  const ops = useAsync(() => api.operations(300));
  const backups = useAsync(api.backups);
  const stats = useAsync(api.spaceStats);
  const [error, setError] = useState<string | null>(null);
  const [showPreviews, setShowPreviews] = useState(false);
  const [q, setQ] = useState("");
  const [kind, setKind] = useState<KindFilter>("all");
  const backupFor = new Map((backups.data ?? []).map((b) => [b.operation_id, b]));
  const reload = () => { ops.reload(); backups.reload(); stats.reload(); };

  const title = (o: Operation) => {
    if (o.kind === "clean" || o.kind === "privacy") {
      const ids = (o.app_name ?? "").replace(/^[a-z]+:\s*/, "").split(",").map((s) => s.trim()).filter(Boolean);
      const first = ids.slice(0, 2).map((id) => targetName(id, lang)).join(", ");
      return `${t(o.kind === "privacy" ? "hist.kind.privacy" : "hist.kind.clean")}: ${first}${ids.length > 2 ? ` +${ids.length - 2}` : ""}`;
    }
    if (o.kind === "rollback") return t("hist.kind.rollback", { name: o.app_name ?? "" });
    if (o.kind === "startup") return `${t("hist.kind.startup")}: ${o.app_name ?? ""}`;
    if (o.kind === "extension") return `${t("hist.kind.extension")}: ${o.app_name ?? ""}`;
    return o.app_name ?? o.kind;
  };

  const groups = useMemo(() => {
    const needle = q.trim().toLocaleLowerCase(lang);
    const list = (ops.data ?? []).filter((o) => (showPreviews || !o.dry_run)
      && (kind === "all" || KIND_GROUP[o.kind] === kind)
      && (!needle || title(o).toLocaleLowerCase(lang).includes(needle) || (o.app_name ?? "").toLocaleLowerCase(lang).includes(needle)));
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
  }, [ops.data, showPreviews, lang, t, q, kind]);

  const previews = (ops.data ?? []).filter((o) => o.dry_run).length;
  const visible = (ops.data ?? []).filter((o) => showPreviews || !o.dry_run);
  const count = (k: KindFilter) => k === "all" ? visible.length : visible.filter((o) => KIND_GROUP[o.kind] === k).length;
  const kinds = (["all", "uninstall", "clean", "startup", "extension", "rollback"] as KindFilter[]).filter((k) => k === "all" || count(k) > 0);
  const filtering = !!q.trim() || kind !== "all";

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
    if (!(await confirm({ title: t("confirm.purgeTitle"), message: t("hist.purgeAsk", { id }), confirmLabel: t("hist.purge"), danger: true, image: ill.historyEmpty }))) return;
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
      <PageHero title={t("hist.title")} sub={t("hist.sub")} art={ill.historyEmpty}
        stats={s && s.operations > 0 ? [
          { label: t("hist.reclaimed"), value: bytes(s.lifetime_bytes) || "0 B", tone: "ok" },
          { label: t("hist.ops"), value: s.operations.toLocaleString(lang) },
          { label: t("hist.items"), value: s.items_removed.toLocaleString(lang) },
        ] : []}
        actions={<button className="btn" onClick={reload}><RefreshCw /> {t("apps.refresh")}</button>} />

      <div className="page-body">
        {error && <ErrorBanner error={error} />}

        {(ops.data?.length ?? 0) > 0 && (
          <div className="filter-line hist-filter">
            <label className="search hist-search">
              <Search />
              <input className="input" type="search" placeholder={t("hist.search")} aria-label={t("hist.search")}
                value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setQ("")} />
            </label>
            {kinds.length > 2 && (
              <Segmented label={t("hist.filter")} value={kind} onChange={setKind}
                options={kinds.map((k) => ({ value: k, label: `${t(`hist.f.${k}`)} ${count(k)}` }))} />
            )}
            {previews > 0 && (
              <label className="select-all">
                <input type="checkbox" className="check" checked={showPreviews} onChange={(e) => setShowPreviews(e.target.checked)} />
                {t("hist.showPreviews", { n: previews })}
              </label>
            )}
          </div>
        )}

        {ops.loading && !ops.data ? <SkeletonRows n={5} /> : !groups.length ? (
          filtering
            ? <Empty title={t("hist.noMatch")}>
                <button className="btn" onClick={() => { setQ(""); setKind("all"); }}>{t("hist.clearFilter")}</button>
              </Empty>
            : <Empty title={t("hist.empty")} image={ill.historyEmpty}>{t("hist.emptyD")}</Empty>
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

/** A small overflow menu for rare actions. It is positioned against the viewport (not inside
 *  its row), so a card's rounded clipping can never cut it off, and it opens upward when there
 *  is no room below. */
function RowMenu({ items }: { items: MenuItem[] }) {
  const { t } = useT();
  const [pos, setPos] = useState<{ top: number; right: number; up: boolean } | null>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!pos) return;
    const close = (e: Event) => {
      if (e.type === "mousedown" && (list.current?.contains(e.target as Node) || btn.current?.contains(e.target as Node))) return;
      setPos(null);
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [pos]);

  function toggle() {
    if (pos) return setPos(null);
    const r = btn.current!.getBoundingClientRect();
    const up = window.innerHeight - r.bottom < 40 * items.length + 24;
    setPos({ top: up ? r.top - 6 : r.bottom + 6, right: window.innerWidth - r.right, up });
  }

  return (
    <div className="menu" onKeyDown={(e) => e.key === "Escape" && setPos(null)}>
      <button ref={btn} className="btn sm ghost icon-only" aria-haspopup="menu" aria-expanded={!!pos} aria-label={t("hist.more")} onClick={toggle}>
        <MoreHorizontal size={18} strokeWidth={2.75} />
      </button>
      {pos && (
        <div ref={list} className="menu-list" role="menu" data-up={pos.up || undefined}
          style={{ position: "fixed", top: pos.top, right: pos.right, transform: pos.up ? "translateY(-100%)" : undefined }}>
          {items.map((it) => (
            <button key={it.label} role="menuitem" className={it.danger ? "danger-text" : undefined} onClick={() => { setPos(null); it.run(); }}>
              {it.icon} {it.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
