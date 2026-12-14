import { useEffect, useMemo, useState, type ReactNode } from "react";
import { AlertTriangle, Check, Info } from "lucide-react";
import { bytes, KIND_LABEL, type Leftover, type TraceKind } from "./api";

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

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <EmptyArt />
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

/** Grouped, selectable leftover list with confidence and reasons. Shared by every removal flow. */
export function LeftoverReview({ items, onChange }: { items: Leftover[]; onChange: (items: Leftover[]) => void }) {
  const [open, setOpen] = useState<number | null>(null);
  const groups = useMemo(() => {
    const m = new Map<TraceKind, number[]>();
    items.forEach((l, i) => m.set(l.kind, [...(m.get(l.kind) ?? []), i]));
    return ORDER.filter((k) => m.has(k)).map((k) => [k, m.get(k)!] as const);
  }, [items]);

  const toggle = (idx: number[], on: boolean) =>
    onChange(items.map((l, i) => (idx.includes(i) ? { ...l, selected: on } : l)));

  if (!items.length) return <Empty title="Nothing left behind">The scan found no traces at this depth.</Empty>;

  return (
    <div>
      {groups.map(([kind, idx]) => {
        const all = idx.every((i) => items[i].selected);
        return (
          <div key={kind}>
            <div className="group-head">
              <input type="checkbox" className="check" checked={all} aria-label={`Select all ${KIND_LABEL[kind]}`}
                onChange={(e) => toggle(idx, e.target.checked)} />
              {KIND_LABEL[kind]}s <span className="badge">{idx.length}</span>
            </div>
            <table className="table">
              <tbody>
                {idx.map((i) => {
                  const l = items[i];
                  return (
                    <tr key={i} className="row" aria-selected={l.selected} onClick={() => setOpen(open === i ? null : i)}>
                      <td style={{ width: 28 }}>
                        <input type="checkbox" className="check" checked={l.selected} aria-label={`Select ${l.path}`}
                          onClick={(e) => e.stopPropagation()} onChange={(e) => toggle([i], e.target.checked)} />
                      </td>
                      <td>
                        <div className="mono selectable" style={{ overflowWrap: "anywhere" }}>
                          {l.path}{l.value ? <span className="muted"> → {l.value}</span> : null}
                        </div>
                        {open === i && <div className="why" style={{ marginTop: 4 }}>{l.reasons.join(" · ")}</div>}
                      </td>
                      <td className="r num muted" style={{ width: 90 }}>{l.size_bytes ? bytes(l.size_bytes) : ""}</td>
                      <td style={{ width: 110 }}><Confidence value={l.confidence} /></td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        );
      })}
    </div>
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
