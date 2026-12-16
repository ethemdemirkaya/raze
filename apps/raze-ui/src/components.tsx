import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  AlertTriangle, AppWindow, Check, ExternalLink, ChevronDown, Clock, Cog, Database, File, Flame, Folder, Info, KeyRound, Link2, Rocket,
} from "lucide-react";
import { api, bytes, type Leftover, type TraceKind } from "./api";
import { humanError } from "./errors";
import { useT } from "./i18n";
import { ill } from "./illustrations";

const KIND_ICON: Record<TraceKind, typeof Folder> = {
  folder: Folder,
  file: File,
  shortcut: Link2,
  registry_key: Database,
  registry_value: KeyRound,
  service: Cog,
  scheduled_task: Clock,
  startup: Rocket,
  firewall: Flame,
};

/** An app's real icon, or a lettered tile when Windows has none. */
export function AppIcon({ src, name, size = 32 }: { src?: string; name: string; size?: number }) {
  if (src) return <img className="app-icon" src={src} width={size} height={size} alt="" draggable={false} />;
  // No icon at all: a quiet, neutral app tile that sits well next to real icons.
  return (
    <span className="app-icon generic" aria-hidden="true" title={name} style={{ width: size, height: size }}>
      <AppWindow size={Math.round(size * 0.56)} strokeWidth={1.75} />
    </span>
  );
}

export function Logo({ size = 26 }: { size?: number }) {
  return (
    <svg viewBox="0 0 512 512" width={size} height={size} aria-hidden="true">
      <rect width="512" height="512" rx="112" fill="currentColor" />
      <path d="M128 128H368L128 368Z" fill="var(--bg)" />
      <path d="M400 192V400H192Z" fill="var(--signal)" />
    </svg>
  );
}

/** Empty-state illustration: an outlined block with its corner gone. Drawn in tokens. */
export function EmptyArt() {
  return (
    <svg viewBox="0 0 120 120" aria-hidden="true">
      <path d="M20 20H84L20 84Z" fill="none" stroke="var(--line-strong)" strokeWidth="3" strokeLinejoin="round" />
      <path d="M100 52V100H52Z" fill="none" stroke="var(--faint)" strokeWidth="3" strokeDasharray="5 6" strokeLinejoin="round" />
    </svg>
  );
}

export function Empty({ title, children, image }: { title: string; children?: ReactNode; image?: string }) {
  return (
    <div className="empty">
      {image ? <img className="empty-img" src={image} alt="" draggable={false} /> : <EmptyArt />}
      <b>{title}</b>
      {children && <div>{children}</div>}
    </div>
  );
}

export function Confidence({ value }: { value: number }) {
  return (
    <span className={`conf ${value >= 85 ? "high" : ""}`} title={`${value}% confident this belongs to the app`}>
      <span className="bar"><i style={{ width: `${value}%` }} /></span>
      <span className="num">{value}%</span>
    </span>
  );
}

export function Banner({ kind, children }: { kind: "ok" | "error" | "info"; children: ReactNode }) {
  const Icon = kind === "ok" ? Check : kind === "error" ? AlertTriangle : Info;
  return (
    <div className={`banner ${kind}`} role={kind === "error" ? "alert" : "status"}>
      <Icon /> <div>{children}</div>
    </div>
  );
}

export function Spinner({ label }: { label?: string }) {
  return (
    <span className="row-flex" role="status">
      <span className="spinner" /> {label && <span className="muted">{label}</span>}
    </span>
  );
}

export function Switch({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label: string }) {
  return <button className="switch" role="switch" aria-checked={checked} aria-label={label} onClick={() => onChange(!checked)} />;
}

export function Segmented<T extends string>({ value, options, onChange, label }: {
  value: T; options: { value: T; label: string }[]; onChange: (v: T) => void; label: string;
}) {
  return (
    <div className="seg" role="group" aria-label={label}>
      {options.map((o) => (
        <button key={o.value} aria-pressed={o.value === value} onClick={() => onChange(o.value)}>{o.label}</button>
      ))}
    </div>
  );
}

const ORDER: TraceKind[] = ["folder", "file", "shortcut", "registry_key", "registry_value", "service", "scheduled_task", "startup", "firewall"];

/** Grouped, selectable leftover list with confidence and reasons. Certain items first; the
 *  uncertain ones sit in a closed section, unselected, so the default is always safe. */
export function LeftoverReview({ items, onChange }: { items: Leftover[]; onChange: (items: Leftover[]) => void }) {
  const { t } = useT();
  const [showUnsure, setShowUnsure] = useState(false);
  const sure = useMemo(() => items.map((_, i) => i).filter((i) => items[i].confidence >= 75), [items]);
  const unsure = useMemo(() => items.map((_, i) => i).filter((i) => items[i].confidence < 75), [items]);

  if (!items.length) return <Empty title={t("wiz.clean")} image={ill.nothingLeft}>{t("wiz.cleanD")}</Empty>;

  // Summary strip: what kinds of things were found, how many, how big; click to jump there.
  const kinds = ORDER.map((k) => {
    const of = items.filter((l) => l.kind === k);
    return { k, n: of.length, bytes: of.reduce((n, l) => n + l.size_bytes, 0) };
  }).filter((x) => x.n > 0);

  return (
    <div>
      <div className="kind-strip">
        {kinds.map(({ k, n, bytes: b }) => {
          const Icon = KIND_ICON[k];
          return (
            <button key={k} className="kind-chip" onClick={() => {
              if (!document.getElementById(`grp-${k}`)) setShowUnsure(true);
              setTimeout(() => document.getElementById(`grp-${k}`)?.scrollIntoView({ behavior: "smooth", block: "start" }), 0);
            }}>
              <Icon size={14} /> <b className="num">{n}</b> {t(`kind.${k}`)}{b ? <span className="num muted"> · {bytes(b)}</span> : null}
            </button>
          );
        })}
      </div>
      {sure.length > 0 && <KindGroups items={items} idx={sure} onChange={onChange} />}
      {unsure.length > 0 && (
        <div className="unsure">
          <button className="unsure-head" aria-expanded={showUnsure} onClick={() => setShowUnsure(!showUnsure)}>
            <span className="grow"><b>{t("wiz.unsure", { n: unsure.length })}</b><span className="muted">{t("wiz.unsureD")}</span></span>
            <ChevronDown className="chev" data-open={showUnsure || undefined} aria-hidden="true" />
          </button>
          {showUnsure && <KindGroups items={items} idx={unsure} onChange={onChange} />}
        </div>
      )}
    </div>
  );
}

function KindGroups({ items, idx: all, onChange }: { items: Leftover[]; idx: number[]; onChange: (items: Leftover[]) => void }) {
  const { t, reason } = useT();
  const [open, setOpen] = useState<number | null>(null);
  const groups = useMemo(() => {
    const m = new Map<TraceKind, number[]>();
    all.forEach((i) => m.set(items[i].kind, [...(m.get(items[i].kind) ?? []), i]));
    return ORDER.filter((k) => m.has(k)).map((k) => [k, m.get(k)!] as const);
  }, [items, all]);
  const toggle = (idx: number[], on: boolean) => onChange(items.map((l, i) => (idx.includes(i) ? { ...l, selected: on } : l)));

  return (
    <>
      {groups.map(([kind, idx]) => {
        const allOn = idx.every((i) => items[i].selected);
        const Icon = KIND_ICON[kind];
        return (
          <div key={kind} id={`grp-${kind}`}>
            <div className="group-head">
              <input type="checkbox" className="check" checked={allOn} aria-label={t(`kind.${kind}`)} onChange={(e) => toggle(idx, e.target.checked)} />
              <span className="kind-icon"><Icon size={14} /></span>
              {t(`kind.${kind}`)}
              <span className="badge num">{idx.filter((i) => items[i].selected).length}/{idx.length}</span>
              <span className="grow" />
              <span className="num muted group-size">{bytes(idx.reduce((n, i) => n + items[i].size_bytes, 0))}</span>
            </div>
            <table className="table">
              <tbody>
                {idx.map((i) => {
                  const l = items[i];
                  return (
                    <tr key={i} className="row" aria-selected={l.selected} onClick={() => setOpen(open === i ? null : i)}>
                      <td style={{ width: 28 }}>
                        <input type="checkbox" className="check" checked={l.selected} aria-label={l.path}
                          onClick={(e) => e.stopPropagation()} onChange={(e) => toggle([i], e.target.checked)} />
                      </td>
                      <td>
                        <div className="mono selectable" style={{ overflowWrap: "anywhere" }}>
                          {l.path}{l.value ? <span className="muted"> → {l.value}</span> : null}
                        </div>
                        <div className="why" style={{ marginTop: 2 }}>
                          {(open === i ? l.reasons : l.reasons.slice(0, 1)).map(reason).join(" · ")}
                        </div>
                      </td>
                      <td className="r num muted" style={{ width: 90 }}>{l.size_bytes ? bytes(l.size_bytes) : ""}</td>
                      <td style={{ width: 110 }}><Confidence value={l.confidence} /></td>
                      <td style={{ width: 40 }}>
                        <button className="btn sm ghost icon-only reveal" title={t("reveal.title")} aria-label={t("reveal.title")}
                          onClick={(e) => { e.stopPropagation(); api.reveal(l.kind, l.path).catch(() => {}); }}><ExternalLink size={15} /></button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        );
      })}
    </>
  );
}

export function useAsync<T>(fn: () => Promise<T>, deps: unknown[] = []) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let live = true;
    setLoading(true);
    fn()
      .then((d) => live && (setData(d), setError(null)))
      .catch((e) => live && setError(String(e)))
      .finally(() => live && setLoading(false));
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, tick]);
  return { data, error, loading, reload: () => setTick((t) => t + 1), setData };
}

export type HeroStat = { label: string; value: ReactNode; tone?: "ok" | "signal" };

/** Every screen's header: the screen's illustration as a page mark, title and purpose, the few
 *  numbers that matter there, and its actions. Compact, so content starts near the top. */
export function PageHero({ title, sub, art, stats, actions, children }: {
  title: string;
  sub: string;
  art: string;
  stats?: HeroStat[];
  actions?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <header className="ph">
      <div className="ph-mark"><img src={art} alt="" draggable={false} /></div>
      <div className="ph-text">
        <h1>{title}</h1>
        <p title={sub}>{sub}</p>
      </div>
      {stats && stats.length > 0 && (
        <dl className="ph-stats">
          {stats.map((s) => (
            <div key={s.label} data-tone={s.tone}>
              <dd className="num">{s.value}</dd>
              <dt>{s.label}</dt>
            </div>
          ))}
        </dl>
      )}
      {actions && <div className="ph-actions">{actions}</div>}
      {children}
    </header>
  );
}

/** An error, in the user's language, with the raw cause tucked into a detail line. */
export function ErrorBanner({ error }: { error: unknown }) {
  const { lang } = useT();
  const h = humanError(error, lang);
  return (
    <Banner kind="error">
      <div>{h.text}</div>
      {h.detail && <div className="err-detail mono">{h.detail}</div>}
    </Banner>
  );
}
