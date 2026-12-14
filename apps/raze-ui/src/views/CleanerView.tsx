import { useEffect, useMemo, useState } from "react";
import { Eraser, Globe, Lock, RefreshCw, Trash } from "lucide-react";
import { api, bytes, errorText, type Env, type TargetSummary } from "../api";
import { Banner, Spinner, useAsync } from "../components";
import { useT, type TKey } from "../i18n";
import { TARGETS } from "../targets";

const GROUPS: { id: "junk" | "browser" | "privacy"; title: TKey; blurb: TKey; icon: typeof Trash }[] = [
  { id: "junk", title: "clean.junk", blurb: "clean.junkD", icon: Trash },
  { id: "browser", title: "clean.browser", blurb: "clean.browserD", icon: Globe },
  { id: "privacy", title: "clean.privacy", blurb: "clean.privacyD", icon: Eraser },
];

export function CleanerView({ env, toast }: { env: Env | null; toast: (msg: string) => void }) {
  const { t, lang } = useT();
  const scan = useAsync(api.cleanScan);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ bytes: number; removed: number; failed: number } | null>(null);
  const [error, setError] = useState<string | null>(null);

  const blocked = (x: TargetSummary) => x.target.needs_admin && !env?.elevated;

  useEffect(() => {
    if (scan.data) setPicked(new Set(scan.data.filter((x) => !x.target.opt_in && x.items > 0 && !blocked(x)).map((x) => x.target.id)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scan.data, env?.elevated]);

  const byGroup = useMemo(() => {
    const m: Record<string, TargetSummary[]> = {};
    for (const x of scan.data ?? []) (m[x.target.group] ??= []).push(x);
    return m;
  }, [scan.data]);

  const chosen = (scan.data ?? []).filter((x) => picked.has(x.target.id));
  const total = chosen.reduce((s, x) => s + x.bytes, 0);
  const totalItems = chosen.reduce((s, x) => s + x.items, 0);
  const largest = Math.max(1, ...(scan.data ?? []).map((x) => x.bytes));

  function set(ids: string[], on: boolean) {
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
      scan.reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="page">
      <header className="page-head">
        <div>
          <h1>{t("clean.title")}</h1>
          <p>{t("clean.sub")}</p>
        </div>
        <button className="btn ghost" onClick={scan.reload} disabled={scan.loading || busy}><RefreshCw /> {t("clean.rescan")}</button>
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
          const rows = byGroup[g.id] ?? [];
          const selectable = rows.filter((x) => x.items > 0 && !blocked(x));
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

              {scan.loading && !scan.data ? <SkeletonRows n={g.id === "junk" ? 5 : 3} /> : (
                <ul className="rows">
                  {rows.map((x) => {
                    const [name, detail] = TARGETS[x.target.id]?.[lang] ?? [x.target.label, x.target.detail];
                    const lock = blocked(x);
                    const empty = x.items === 0;
                    return (
                      <li key={x.target.id}>
                        <label className="row-item" data-off={lock || empty || undefined}>
                          <input type="checkbox" className="check" disabled={lock || empty} checked={picked.has(x.target.id)}
                            onChange={(e) => set([x.target.id], e.target.checked)} />
                          <span className="grow">
                            <span className="row-title">
                              {name}
                              {x.target.opt_in && <span className="badge warn">{t("clean.optin")}</span>}
                            </span>
                            <span className="row-sub">{lock ? <><Lock size={12} /> {t("clean.needsAdmin")}</> : detail}</span>
                          </span>
                          <span className="row-meta num">
                            {empty ? <span className="faint">{t("clean.empty")}</span> : (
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
          <b className="num action-total">{scan.loading && !scan.data ? t("clean.measuring") : bytes(total) || "0 B"}</b>
          <span className="muted num">{t("clean.selection", { n: totalItems.toLocaleString(lang), targets: chosen.length })}</span>
        </div>
        <button className="btn danger lg" disabled={busy || !picked.size || scan.loading} onClick={run}>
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
