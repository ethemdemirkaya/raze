import { useEffect, useRef, useState, type ReactNode } from "react";
import { Check, ChevronDown } from "lucide-react";

export type SelectOption<T extends string | number> = {
  value: T;
  label: string;
  /** Second line under the label, for options that need explaining. */
  description?: string;
  icon?: ReactNode;
  /** Shown in signal red: the option deletes something for good. */
  danger?: boolean;
};

/** Raze's dropdown: a styled trigger and a floating option list (Select2-style), positioned
 *  against the viewport so no card can clip it. Keyboard: arrows, Home/End, Enter, Esc, and
 *  typing a letter jumps to the next option starting with it. */
export function Select<T extends string | number>({ value, options, onChange, label, minWidth }: {
  value: T;
  options: SelectOption<T>[];
  onChange: (v: T) => void;
  label: string;
  minWidth?: number;
}) {
  const [pos, setPos] = useState<{ left: number; top: number; width: number; up: boolean } | null>(null);
  const [active, setActive] = useState(0);
  const btn = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const current = options.find((o) => o.value === value) ?? options[0];

  function open() {
    const r = btn.current!.getBoundingClientRect();
    const height = Math.min(options.length * 52 + 12, 320);
    const up = window.innerHeight - r.bottom < height + 12 && r.top > height;
    setPos({ left: r.left, top: up ? r.top - 6 : r.bottom + 6, width: Math.max(r.width, minWidth ?? 0), up });
    setActive(Math.max(0, options.findIndex((o) => o.value === value)));
  }

  // Dev preview only: `?openselect=<label>` opens this dropdown on load.
  useEffect(() => {
    if (import.meta.env.DEV && new URLSearchParams(location.search).get("openselect") === label) setTimeout(open, 300);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function choose(i: number) {
    const o = options[i];
    if (o) onChange(o.value);
    setPos(null);
    btn.current?.focus();
  }

  useEffect(() => {
    if (!pos) return;
    list.current?.focus({ preventScroll: true });
    const close = (e: Event) => {
      const inside = list.current?.contains(e.target as Node) || btn.current?.contains(e.target as Node);
      // Scrolling the option list itself, or clicking inside, must not close it.
      if (inside && (e.type === "mousedown" || e.type === "scroll")) return;
      setPos(null);
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("resize", close);
    window.addEventListener("scroll", close, true);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("scroll", close, true);
    };
  }, [pos]);

  function onListKey(e: React.KeyboardEvent) {
    if (e.key === "ArrowDown") { e.preventDefault(); setActive((a) => Math.min(a + 1, options.length - 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setActive((a) => Math.max(a - 1, 0)); }
    else if (e.key === "Home") { e.preventDefault(); setActive(0); }
    else if (e.key === "End") { e.preventDefault(); setActive(options.length - 1); }
    else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); choose(active); }
    else if (e.key === "Escape" || e.key === "Tab") { setPos(null); btn.current?.focus(); }
    else if (e.key.length === 1) {
      const k = e.key.toLocaleLowerCase();
      const n = options.length;
      for (let step = 1; step <= n; step++) {
        const i = (active + step) % n;
        if (options[i].label.toLocaleLowerCase().startsWith(k)) { setActive(i); break; }
      }
    }
  }

  return (
    <>
      <button ref={btn} type="button" className="select-trigger" aria-haspopup="listbox" aria-expanded={!!pos} aria-label={label}
        data-danger={current?.danger || undefined} style={minWidth ? { minWidth } : undefined}
        onClick={() => (pos ? setPos(null) : open())}
        onKeyDown={(e) => { if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); open(); } }}>
        {current?.icon && <span className="select-icon">{current.icon}</span>}
        <span className="select-value">{current?.label}</span>
        <ChevronDown className="chev" data-open={pos ? "" : undefined} size={16} />
      </button>
      {pos && (
        <ul ref={list} className="select-list" role="listbox" aria-label={label} tabIndex={-1} onKeyDown={onListKey}
          aria-activedescendant={`opt-${String(options[active]?.value)}`}
          style={{ left: pos.left, top: pos.top, minWidth: pos.width, transform: pos.up ? "translateY(-100%)" : undefined }}>
          {options.map((o, i) => (
            <li key={String(o.value)} id={`opt-${String(o.value)}`} role="option" aria-selected={o.value === value}
              data-active={i === active || undefined} data-danger={o.danger || undefined}
              onMouseEnter={() => setActive(i)} onClick={() => choose(i)}>
              {o.icon && <span className="select-icon">{o.icon}</span>}
              <span className="select-text">
                <b>{o.label}</b>
                {o.description && <span>{o.description}</span>}
              </span>
              {o.value === value && <Check className="select-check" size={16} />}
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
