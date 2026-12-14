import { useEffect, useMemo, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import {
  api, bytes, errorText, type Depth, type Disposal, type InstalledApp, type Leftover, type Report, type ShredMethod,
} from "./api";
import { Banner, LeftoverReview, Segmented, Spinner } from "./components";

type Step = "confirm" | "uninstalling" | "scanning" | "review" | "removing" | "done";

type Props =
  | { mode: "uninstall"; apps: InstalledApp[]; initialDepth?: Depth; skipUninstaller?: boolean; onClose: (changed: boolean) => void }
  | { mode: "review"; app: InstalledApp; items: Leftover[]; kind: string; onClose: (changed: boolean) => void };

const STEPS: [Step, string][] = [["confirm", "Confirm"], ["uninstalling", "Uninstall"], ["review", "Review leftovers"], ["done", "Done"]];

export function RemovalSheet(props: Props) {
  const queue = props.mode === "uninstall" ? props.apps : [props.app];
  const batch = queue.length > 1;
  const [index, setIndex] = useState(0);
  const app = queue[index];
  const [step, setStep] = useState<Step>(props.mode === "review" ? "review" : "confirm");
  const [depth, setDepth] = useState<Depth>(props.mode === "uninstall" ? props.initialDepth ?? "moderate" : "advanced");
  const [quiet, setQuiet] = useState(batch);
  const [disposalKind, setDisposalKind] = useState<"backup" | "delete" | "shred">("backup");
  const [method, setMethod] = useState<ShredMethod>("dod3");
  const [plan, setPlan] = useState<{ command: string | null; quiet_supported: boolean } | null>(null);
  const [items, setItems] = useState<Leftover[]>(props.mode === "review" ? props.items : []);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ op: number; report: Report } | null>(null);
  const [changed, setChanged] = useState(false);
  const skipUninstaller = props.mode === "uninstall" && !!props.skipUninstaller;

  useEffect(() => {
    if (props.mode !== "uninstall" || app.id.startsWith("forced:")) return;
    api.uninstallPlan(app.id).then(setPlan).catch(() => setPlan(null));
  }, [app.id, props.mode]);

  const disposal: Disposal = disposalKind === "shred" ? { kind: "shred", method } : { kind: disposalKind };
  const selected = useMemo(() => items.filter((l) => l.selected), [items]);
  const selectedBytes = selected.reduce((s, l) => s + l.size_bytes, 0);

  async function scan(d: Depth = depth) {
    setStep("scanning");
    try {
      setItems(await api.scanLeftovers(app.id, d));
      setStep("review");
    } catch (e) {
      setError(errorText(e));
      setStep("review");
    }
  }

  async function start() {
    setError(null);
    setNote(null);
    if (skipUninstaller || !plan?.command) return scan();
    setStep("uninstalling");
    try {
      const o = await api.runUninstaller(app.id, quiet);
      setChanged(true);
      setNote(o.entry_removed
        ? `The vendor uninstaller finished in ${(o.elapsed_ms / 1000).toFixed(0)} s.`
        : "The uninstaller exited but the app is still registered. It may have been cancelled; leftovers are shown anyway.");
    } catch (e) {
      setNote(`Uninstaller: ${errorText(e)}. Continuing with a leftover scan.`);
    }
    await scan();
  }

  async function remove(dryRun: boolean) {
    setError(null);
    setStep("removing");
    try {
      const r = await api.removeLeftovers(app, items, depth, dryRun, disposal, props.mode === "review" ? props.kind : undefined);
      setResult({ op: r.operation_id, report: r.report });
      if (!dryRun) setChanged(true);
      if (r.restore_point && r.restore_point !== "created" && !dryRun) setNote(`No restore point (${r.restore_point}). Raze's own backup covers this removal.`);
      setStep(dryRun ? "review" : "done");
      if (dryRun) setNote(`Dry run: ${r.report.totals.to_remove} item(s), ${bytes(r.report.totals.bytes_to_remove)} would be removed. Nothing was changed. Report #${r.operation_id} is in the journal.`);
    } catch (e) {
      setError(errorText(e));
      setStep("review");
    }
  }

  async function next() {
    if (index + 1 < queue.length) {
      setIndex(index + 1);
      setItems([]);
      setResult(null);
      setNote(null);
      setStep("confirm");
    } else {
      props.onClose(changed);
    }
  }

  async function exportReport() {
    if (!result) return;
    const path = await save({ defaultPath: `raze-${result.op}.html`, filters: [{ name: "Report", extensions: ["html", "json"] }] });
    if (path) await api.exportReport(result.op, path);
  }

  const stepIndex = STEPS.findIndex(([s]) => s === (step === "scanning" ? "uninstalling" : step === "removing" ? "review" : step));

  return (
    <div className="scrim" onKeyDown={(e) => e.key === "Escape" && step !== "uninstalling" && step !== "removing" && props.onClose(changed)}>
      <div className="sheet" role="dialog" aria-modal="true" aria-labelledby="sheet-title">
        <div className="sheet-head">
          <div className="row-flex">
            <h2 id="sheet-title" className="grow trunc">
              {props.mode === "review" ? `Review: ${app.name}` : `Uninstall ${app.name}`}
            </h2>
            {batch && <span className="badge">{index + 1} of {queue.length}</span>}
          </div>
          {props.mode === "uninstall" && (
            <div className="steps">
              {STEPS.map(([s, label], i) => (
                <span key={s} data-state={i < stepIndex ? "done" : i === stepIndex ? "now" : "next"}>{i + 1}. {label}</span>
              ))}
            </div>
          )}
        </div>

        <div className="sheet-body">
          {error && <Banner kind="error">{error}</Banner>}
          {note && <div style={{ marginBottom: 12 }}><Banner kind="info">{note}</Banner></div>}

          {step === "confirm" && (
            <div className="stack">
              <div className="kv" style={{ margin: 0 }}>
                <dt>Publisher</dt><dd>{app.publisher ?? "Unknown"}</dd>
                <dt>Version</dt><dd>{app.version ?? "—"}</dd>
                <dt>Folder</dt><dd className="mono selectable">{app.install_location ?? "—"}</dd>
                <dt>Uninstaller</dt>
                <dd className="mono selectable">{skipUninstaller ? "skipped (forced removal)" : plan?.command ?? "none registered: Raze removes traces directly"}</dd>
              </div>
              <div className="row-flex">
                <span className="grow">How hard to look for leftovers</span>
                <Segmented label="Scan depth" value={depth} onChange={setDepth} options={[
                  { value: "safe", label: "Safe" }, { value: "moderate", label: "Moderate" }, { value: "advanced", label: "Advanced" },
                ]} />
              </div>
              <div className="faint" style={{ fontSize: 12, marginTop: -6 }}>
                {depth === "safe" && "Only exact matches: the install folder, the uninstall entry, and items named exactly like the app."}
                {depth === "moderate" && "Adds per-user data, publisher folders, services, scheduled tasks and startup entries. Recommended."}
                {depth === "advanced" && "Adds partial-name matches and deep registry locations. Review carefully: lower-confidence items are listed but not preselected."}
              </div>
              {plan?.quiet_supported && !skipUninstaller && (
                <label className="row-flex"><input type="checkbox" className="check" checked={quiet} onChange={(e) => setQuiet(e.target.checked)} />
                  Run the uninstaller silently</label>
              )}
            </div>
          )}

          {(step === "uninstalling" || step === "scanning") && (
            <div className="empty">
              <Spinner />
              <b>{step === "uninstalling" ? "The vendor uninstaller is running" : "Scanning for leftovers"}</b>
              <div>{step === "uninstalling" ? "Follow its window if it shows one. Raze waits until the app is unregistered." : "Files, folders, registry, services, tasks and startup entries."}</div>
            </div>
          )}

          {(step === "review" || step === "removing") && <LeftoverReview items={items} onChange={setItems} />}

          {step === "done" && result && (
            <div className="stack">
              <Banner kind={result.report.totals.failed ? "error" : "ok"}>
                Removed {result.report.totals.removed} item(s)
                {result.report.totals.failed ? `, ${result.report.totals.failed} could not be removed` : ""}.
                {disposalKind === "backup" && " Everything is backed up: undo from the Journal at any time."}
              </Banner>
              {result.report.items.filter((i) => i.outcome?.startsWith("failed")).map((i) => (
                <div key={i.path + (i.value ?? "")} className="mono selectable">{i.path}: <span className="muted">{i.outcome}</span></div>
              ))}
            </div>
          )}
        </div>

        <div className="sheet-foot">
          {step === "confirm" && (
            <>
              <button className="btn ghost" onClick={() => props.onClose(changed)}>Cancel</button>
              <span className="grow" />
              {!skipUninstaller && plan?.command && <button className="btn" onClick={() => scan()}>Scan only</button>}
              <button className="btn danger" onClick={start} autoFocus>
                {skipUninstaller || !plan?.command ? "Find leftovers" : "Uninstall"}
              </button>
            </>
          )}
          {(step === "review" || step === "removing") && (
            <>
              <select className="input" value={disposalKind} aria-label="How to remove" onChange={(e) => setDisposalKind(e.target.value as typeof disposalKind)}>
                <option value="backup">Remove with backup (undoable)</option>
                <option value="delete">Delete without backup</option>
                <option value="shred">Shred files (unrecoverable)</option>
              </select>
              {disposalKind === "shred" && (
                <select className="input" value={method} aria-label="Shred method" onChange={(e) => setMethod(e.target.value as ShredMethod)}>
                  <option value="zero">1 pass, zeros</option>
                  <option value="dod3">DoD 5220.22-M, 3 passes</option>
                  <option value="dod7">DoD 5220.22-M ECE, 7 passes</option>
                  <option value="gutmann">Gutmann, 35 passes</option>
                </select>
              )}
              <span className="grow muted num">{selected.length} selected · {bytes(selectedBytes)}</span>
              <button className="btn" disabled={step === "removing"} onClick={() => remove(true)}>Dry run</button>
              {props.mode === "uninstall" && <button className="btn" disabled={step === "removing"} onClick={() => (batch ? next() : props.onClose(changed))}>{batch ? "Skip" : "Close"}</button>}
              <button className="btn danger" disabled={!selected.length || step === "removing"} onClick={() => remove(false)}>
                {step === "removing" ? <Spinner /> : null} Remove {selected.length || ""}
              </button>
            </>
          )}
          {step === "done" && (
            <>
              <button className="btn" onClick={exportReport}>Export report</button>
              <span className="grow" />
              <button className="btn primary" onClick={next} autoFocus>{index + 1 < queue.length ? "Next app" : "Done"}</button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
