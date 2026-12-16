import { useEffect, useState } from "react";
import { api, type CleanTarget, type TargetSummary } from "./api";

/** Shared cleaner measurements: the Overview and Cleaner screens read the same numbers, and a
 *  measurement started on one screen keeps filling in while the user moves to the other. */
type Snapshot = { catalogue: CleanTarget[]; measured: Record<string, TargetSummary>; pending: Set<string> };

let state: Snapshot = { catalogue: [], measured: {}, pending: new Set() };
const listeners = new Set<(s: Snapshot) => void>();

function emit() {
  for (const l of listeners) l(state);
}

export function useCleanStore(): Snapshot {
  const [s, set] = useState(state);
  useEffect(() => {
    listeners.add(set);
    return () => { listeners.delete(set); };
  }, []);
  return s;
}

let running: Promise<void> | null = null;

/** Measure every target in parallel; rows update as each finishes. Concurrent calls share one run. */
export function measureAll(force = false): Promise<void> {
  if (running && !force) return running;
  running = (async () => {
    const catalogue = state.catalogue.length ? state.catalogue : await api.cleanTargets();
    state = { ...state, catalogue, pending: new Set(catalogue.map((c) => c.id)) };
    emit();
    await Promise.all(catalogue.map(async (c) => {
      try {
        const m = await api.cleanMeasure(c.id);
        state = { ...state, measured: { ...state.measured, [c.id]: m } };
      } finally {
        const pending = new Set(state.pending);
        pending.delete(c.id);
        state = { ...state, pending };
        emit();
      }
    }));
  })().finally(() => { running = null; });
  return running;
}

/** Bytes a default (non-opt-in, permitted) cleanup would free, from what is measured so far. */
export function defaultReclaimable(s: Snapshot, elevated: boolean) {
  const rows = Object.values(s.measured).filter((m) => !m.target.opt_in && m.items > 0 && (!m.target.needs_admin || elevated));
  const by = (group: string) => rows.filter((r) => r.target.group === group).reduce((n, r) => n + r.bytes, 0);
  return { total: rows.reduce((n, r) => n + r.bytes, 0), junk: by("junk"), browser: by("browser"), privacy: by("privacy") };
}

/** Re-measure one target, e.g. after its folder list changed. */
export async function measureOne(id: string) {
  state = { ...state, pending: new Set([...state.pending, id]) };
  emit();
  try {
    const m = await api.cleanMeasure(id);
    state = { ...state, measured: { ...state.measured, [id]: m } };
  } finally {
    const pending = new Set(state.pending);
    pending.delete(id);
    state = { ...state, pending };
    emit();
  }
}
