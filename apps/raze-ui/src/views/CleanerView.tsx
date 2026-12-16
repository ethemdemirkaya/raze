import { useEffect, useRef, useState } from "react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { CalendarClock, Eraser, FolderPlus, Globe, Lock, RefreshCw, Trash, X } from "lucide-react";
import { api, bytes, errorText, type CleanTarget, type Env, type Settings, type TargetSummary } from "../api";
import { Banner, Spinner, PageHero, ErrorBanner, useAsync } from "../components";
import { Select } from "../Select";
import { ill } from "../illustrations";
import { useConfirm } from "../confirm";
import { useT, type TKey } from "../i18n";
import { measureAll, measureOne, useCleanStore } from "../cleanStore";
import { TARGETS } from "../targets";

const GROUPS: { id: "junk" | "browser" | "privacy"; title: TKey; blurb: TKey; icon: typeof Trash }[] = [
  { id: "junk", title: "clean.junk", blurb: "clean.junkD", icon: Trash },
  { id: "browser", title: "clean.browser", blurb: "clean.browserD", icon: Globe },
  { id: "privacy", title: "clean.privacy", blurb: "clean.privacyD", icon: Eraser },
];

export function CleanerView({ env, toast }: { env: Env | null; toast: (msg: string) => void }) {
  const { t, lang } = useT();
  const confirm = useConfirm();
  const { catalogue, measured, pending } = useCleanStore();
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const touched = useRef(false);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ bytes: number; removed: number; failed: number } | null>(null);
  const [error, setError] = useState<string | null>(null);

  const settings = useAsync(api.settingsGet);
  const folders = settings.data?.custom_clean_folders ?? [];
  const ageDays = settings.data?.custom_clean_age_days ?? 0;
  const schedule = settings.data?.clean_schedule ?? "off";

  async function saveFolders(next: string[], age: number) {
    setError(null);
    try {
      await api.cleanFoldersSet(next, age);
      if (settings.data) settings.setData({ ...settings.data, custom_clean_folders: next, custom_clean_age_days: age });
      await measureOne("custom-folders");
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function addFolder() {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string" && !folders.some((f) => f.toLowerCase() === dir.toLowerCase())) {
      await saveFolders([...folders, dir], ageDays);
    }
  }

  async function saveSchedule(every: Settings["clean_schedule"]) {
    setError(null);
    try {
      const targets = [...picked];
      await api.cleanScheduleSet(every, targets);
      if (settings.data) settings.setData({ ...settings.data, clean_schedule: every, clean_schedule_targets: targets });
      toast(every === "off" ? t("clean.schedOff") : t("clean.schedOn", { n: targets.length }));
    } catch (e) {
      setError(errorText(e));
    }
  }

  const blocked = (x: CleanTarget) => x.needs_admin && !env?.elevated;
  const defaultOn = (x: TargetSummary) => !x.target.opt_in && x.items > 0 && !blocked(x.target);
  const measure = (force = false) => measureAll(force).catch((e) => setError(errorText(e)));

  // Refresh on open; earlier numbers show immediately meanwhile.
  useEffect(() => { measure(true); }, []);

  // Until the user changes the selection, follow the recommended default as numbers land.
  useEffect(() => {
    if (!touched.current) setPicked(new Set(Object.values(measured).filter(defaultOn).map((m) => m.target.id)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [measured, env?.elevated]);

  const rowsOf = (group: string): TargetSummary[] =>
    catalogue.filter((c) => c.group === group).map((c) => measured[c.id] ?? { target: c, items: -1, bytes: 0 });
  const scanning = pending.size > 0;
  const data = Object.values(measured);
  const largest = Math.max(1, ...data.map((x) => x.bytes));

  function set(ids: string[], on: boolean) {
    touched.current = true;
    const n = new Set(picked);
    for (const id of ids) {
      if (on) n.add(id);
      else n.delete(id);
    }
    setPicked(n);
  }

  async function run() {
    const ok = await confirm({
      title: t("confirm.cleanTitle", { size: bytes(total) || "0 B" }),
      message: t("confirm.cleanMsg", { n: chosen.length }),
      confirmLabel: t("clean.run", { size: bytes(total) || "0 B" }),
      danger: true,
      image: ill.cleanHero,
      dontAskKey: "clean-run",
    });
    if (!ok) return;
    setBusy(true);
    setError(null);
    try {
      const r = await api.cleanRun([...picked]);
      setResult({ bytes: r.bytes, removed: r.removed, failed: r.failed });
      toast(t("clean.done", { n: r.removed.toLocaleString(lang), size: bytes(r.bytes) }));
      touched.current = false;
      measure(true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const chosen = data.filter((x) => picked.has(x.target.id));
  const total = chosen.reduce((s, x) => s + x.bytes, 0);
  const totalItems = chosen.reduce((s, x) => s + x.items, 0);

  return (
    <div className="page">
      <PageHero title={t("clean.title")} sub={t("clean.sub")} art={ill.cleanHero}
        stats={[
          { label: t("hero.selected"), value: bytes(total) || "0 B", tone: "ok" },
          { label: t("hero.targets"), value: chosen.length },
          { label: t("hero.status"), value: scanning ? t("hero.measuring", { n: pending.size }) : t("hero.ready") },
        ]}
        actions={<button className="btn" onClick={() => measure(true)} disabled={scanning || busy}><RefreshCw /> {t("clean.rescan")}</button>} />

      <div className="page-body">
        {result && (
          <Banner kind="ok">
            {t("clean.done", { n: result.removed.toLocaleString(lang), size: bytes(result.bytes) || "0 B" })}
            {result.failed ? t("clean.skipped", { n: result.failed }) : ""}
          </Banner>
        )}
        {error && <ErrorBanner error={error} />}

        {GROUPS.map((g) => {
          const rows = rowsOf(g.id);
          const selectable = rows.filter((x) => x.items > 0 && !blocked(x.target));
          const allOn = selectable.length > 0 && selectable.every((x) => picked.has(x.target.id));
          const groupBytes = rows.filter((x) => picked.has(x.target.id)).reduce((s, x) => s + x.bytes, 0);
          return (
            <section key={g.id} className="block">
              <div className="block-head">
                <span className="tile-icon"><g.icon /></span>
                <div className="grow">
                  <h2>{t(g.title)}</h2>
                  <p>{t(g.blurb)}</p>
                </div>
                <span className="num block-total">{groupBytes ? bytes(groupBytes) : ""}</span>
                <label className="select-all">
                  <input type="checkbox" className="check" checked={allOn} disabled={!selectable.length}
                    onChange={(e) => set(selectable.map((x) => x.target.id), e.target.checked)} />
                  {t("clean.all")}
                </label>
              </div>

              {!catalogue.length ? <SkeletonRows n={g.id === "junk" ? 5 : 3} /> : (
                <ul className="rows">
                  {rows.map((x) => {
                    const [name, detail] = TARGETS[x.target.id]?.[lang] ?? [x.target.label, x.target.detail];
                    const lock = blocked(x.target);
                    const loading = x.items < 0;
                    const empty = x.items === 0;
                    return (
                      <li key={x.target.id}>
                        <label className="row-item" data-off={lock || empty || undefined}>
                          <input type="checkbox" className="check" disabled={lock || empty || loading} checked={picked.has(x.target.id)}
                            onChange={(e) => set([x.target.id], e.target.checked)} />
                          <span className="grow">
                            <span className="row-title">
                              {name}
                              {x.target.opt_in && <span className="badge warn">{t("clean.optin")}</span>}
                            </span>
                            <span className="row-sub">{lock ? <><Lock size={12} /> {t("clean.needsAdmin")}</> : detail}</span>
                          </span>
                          <span className="row-meta num">
                            {loading ? <span className="row-loading"><span className="spinner sm" /> {t("clean.measuringOne")}</span> : empty ? <span className="faint">{t("clean.empty")}</span> : (
                              <>
                                <b>{bytes(x.bytes) || "0 B"}</b>
                                <span className="faint">{t("clean.items", { n: x.items.toLocaleString(lang) })}</span>
                              </>
                            )}
                          </span>
                          <span className="size-bar" aria-hidden="true"><i style={{ width: `${(x.bytes / largest) * 100}%` }} /></span>
                        </label>
                        {x.target.id === "custom-folders" && (
                          <div className="custom-folders">
                            {folders.map((f) => (
                              <span key={f} className="folder-chip mono" title={f}>
                                <span className="trunc">{f}</span>
                                <button className="icon-btn" aria-label={t("clean.removeFolder", { f })}
                                  onClick={() => saveFolders(folders.filter((x) => x !== f), ageDays)}><X size={13} /></button>
                              </span>
                            ))}
                            <button className="btn sm" onClick={addFolder}><FolderPlus /> {t("clean.addFolder")}</button>
                            {folders.length > 0 && (
                              <Select label={t("clean.age")} value={ageDays} minWidth={170} onChange={(v) => saveFolders(folders, v)} options={[
                                { value: 0, label: t("clean.ageAll") },
                                { value: 7, label: t("clean.ageDays", { n: 7 }) },
                                { value: 30, label: t("clean.ageDays", { n: 30 }) },
                                { value: 90, label: t("clean.ageDays", { n: 90 }) },
                              ]} />
                            )}
                          </div>
                        )}
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>
          );
        })}

        <section className="card schedule-card">
          <span className="tile-icon"><CalendarClock /></span>
          <div className="grow">
            <h2>{t("clean.sched")}</h2>
            <p className="muted">
              {schedule === "off" ? t("clean.schedD")
                : t(schedule === "daily" ? "clean.schedDaily" : "clean.schedWeekly", { n: settings.data?.clean_schedule_targets.length ?? 0 })}
            </p>
          </div>
          {schedule !== "off" && picked.size > 0
            && [...picked].sort().join() !== [...(settings.data?.clean_schedule_targets ?? [])].sort().join() && (
            <button className="btn" onClick={() => saveSchedule(schedule)}>{t("clean.schedUse", { n: picked.size })}</button>
          )}
          <Select label={t("clean.sched")} value={schedule} minWidth={150} onChange={saveSchedule} options={[
            { value: "off", label: t("clean.schedNone") },
            { value: "daily", label: t("clean.every.daily") },
            { value: "weekly", label: t("clean.every.weekly") },
          ]} />
        </section>
      </div>

      <footer className="action-bar">
        <div className="grow">
          <b className="num action-total">{bytes(total) || "0 B"}</b>
          <span className="muted num">
            {t("clean.selection", { n: totalItems.toLocaleString(lang), targets: chosen.length })}
            {scanning ? ` · ${t("clean.stillMeasuring", { n: pending.size })}` : ""}
          </span>
        </div>
        <button className="btn danger lg" disabled={busy || !picked.size} onClick={run}>
          {busy ? <Spinner /> : null} {t("clean.run", { size: bytes(total) || "0 B" })}
        </button>
      </footer>
    </div>
  );
}

export function SkeletonRows({ n }: { n: number }) {
  return (
    <ul className="rows" aria-hidden="true">
      {Array.from({ length: n }, (_, i) => (
        <li key={i} className="row-item skeleton">
          <span className="sk sk-box" />
          <span className="grow"><span className="sk" style={{ width: `${40 + ((i * 17) % 35)}%` }} /><span className="sk sm" style={{ width: "55%" }} /></span>
          <span className="sk" style={{ width: 64 }} />
        </li>
      ))}
    </ul>
  );
}
