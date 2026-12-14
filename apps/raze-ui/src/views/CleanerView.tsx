import { useCallback, useEffect, useRef, useState } from "react";
import { Eraser, Globe, Lock, RefreshCw, Trash } from "lucide-react";
import { api, bytes, errorText, type CleanTarget, type Env, type TargetSummary } from "../api";
import { Banner, Spinner } from "../components";
import { useT, type TKey } from "../i18n";
import { TARGETS } from "../targets";

const GROUPS: { id: "junk" | "browser" | "privacy"; title: TKey; blurb: TKey; icon: typeof Trash }[] = [
  { id: "junk", title: "clean.junk", blurb: "clean.junkD", icon: Trash },
  { id: "browser", title: "clean.browser", blurb: "clean.browserD", icon: Globe },
  { id: "privacy", title: "clean.privacy", blurb: "clean.privacyD", icon: Eraser },
];

/** Last measurement, kept across tab switches so returning to the screen is instant. */
let lastMeasure: Record<string, TargetSummary> = {};

export function CleanerView({ env, toast }: { env: Env | null; toast: (msg: string) => void }) {
  const { t, lang } = useT();
  const [catalogue, setCatalogue] = useState<CleanTarget[]>([]);
  const [measured, setMeasured] = useState<Record<string, TargetSummary>>(lastMeasure);
  const [pending, setPending] = useState<Set<string>>(new Set());
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const touched = useRef(false);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ bytes: number; removed: number; failed: number } | null>(null);
  const [error, setError] = useState<string | null>(null);

  const blocked = (x: CleanTarget) => x.needs_admin && !env?.elevated;
  const defaultOn = (x: TargetSummary) => !x.target.opt_in && x.items > 0 && !blocked(x.target);

  /** Measure every target at once; each row fills in as soon as its own number is ready. */
  const measure = useCallback(async (list: CleanTarget[]) => {
    setPending(new Set(list.map((x) => x.id)));
    await Promise.all(list.map(async (x) => {
      try {
        const m = await api.cleanMeasure(x.id);
        lastMeasure = { ...lastMeasure, [x.id]: m };
        setMeasured((prev) => ({ ...prev, [x.id]: m }));
        if (!touched.current) {
          setPicked((prev) => {
            const n = new Set(prev);
            if (defaultOn(m)) n.add(x.id);
            else n.delete(x.id);
            return n;
          });
        }
      } finally {
        setPending((prev) => {
          const n = new Set(prev);
          n.delete(x.id);
          return n;
        });
      }
    }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [env?.elevated]);

  useEffect(() => {
    api.cleanTargets().then((list) => {
      setCatalogue(list);
      // Show the previous numbers immediately, preselected, while fresh ones come in.
      if (Object.keys(lastMeasure).length) {
        setPicked(new Set(Object.values(lastMeasure).filter(defaultOn).map((m) => m.target.id)));
      }
      measure(list);
    }).catch((e) => setError(errorText(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [measure]);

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
    setBusy(true);
    setError(null);
    try {
      const r = await api.cleanRun([...picked]);
      setResult({ bytes: r.bytes, removed: r.removed, failed: r.failed });
      toast(t("clean.done", { n: r.removed.toLocaleString(lang), size: bytes(r.bytes) }));
      touched.current = false;
      measure(catalogue);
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
      <header className="page-head">
        <div>
          <h1>{t("clean.title")}</h1>
          <p>{t("clean.sub")}</p>
        </div>
        <button className="btn ghost" onClick={() => measure(catalogue)} disabled={scanning || busy}><RefreshCw /> {t("clean.rescan")}</button>
      </header>

      <div className="page-body">
        {result && (
          <Banner kind="ok">
            {t("clean.done", { n: result.removed.toLocaleString(lang), size: bytes(result.bytes) || "0 B" })}
            {result.failed ? t("clean.skipped", { n: result.failed }) : ""}
          </Banner>
        )}
        {error && <Banner kind="error">{error}</Banner>}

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
                      </li>
                    );
                  })}
                </ul>
              )}
            </section>
          );
        })}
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
