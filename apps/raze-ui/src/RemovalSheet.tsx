import { useEffect, useMemo, useRef, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { ArchiveRestore, ArrowRight, Check, ClipboardList, Flame, PackageX, Settings2, Trash2 } from "lucide-react";
import {
  api, bytes, errorText, type Depth, type Disposal, type InstalledApp, type Leftover, type Report, type ShredMethod,
} from "./api";
import { ArtDepth } from "./art";
import { ill } from "./illustrations";
import { AppIcon, Banner, LeftoverReview, Spinner, ErrorBanner } from "./components";
import { useConfirm } from "./confirm";
import { outcomeText } from "./errors";
import { Select } from "./Select";
import { useT, type TKey } from "./i18n";

type Step = "confirm" | "uninstalling" | "scanning" | "review" | "removing" | "done";

type Props =
  | { mode: "uninstall"; apps: InstalledApp[]; icons: Record<string, string>; initialDepth?: Depth; initialQuiet?: boolean; onClose: Close }
  | { mode: "review"; app: InstalledApp; items: Leftover[]; kind: string; icons: Record<string, string>; onClose: Close };

/** `summary` is set when items were removed with a backup, so the caller can offer undo. */
type Close = (changed: boolean, summary?: { op: number; removed: number }) => void;

const STEPS: { key: TKey; icon: typeof Check }[] = [
  { key: "wiz.step1", icon: Settings2 },
  { key: "wiz.step2", icon: PackageX },
  { key: "wiz.step3", icon: ClipboardList },
  { key: "wiz.step4", icon: Check },
];

const DEPTHS: { value: Depth; level: 0 | 1 | 2; title: TKey; desc: TKey }[] = [
  { value: "safe", level: 0, title: "wiz.safe", desc: "wiz.safeD" },
  { value: "moderate", level: 1, title: "wiz.moderate", desc: "wiz.moderateD" },
  { value: "advanced", level: 2, title: "wiz.advanced", desc: "wiz.advancedD" },
];

export function RemovalSheet(props: Props) {
  const { t, lang } = useT();
  const confirm = useConfirm();
  const queue = props.mode === "uninstall" ? props.apps : [props.app];
  const batch = queue.length > 1;
  const [index, setIndex] = useState(0);
  const app = queue[index];
  const icon = props.icons[app.id];
  const [step, setStep] = useState<Step>(props.mode === "review" ? "review" : "confirm");
  const [depth, setDepth] = useState<Depth>(props.mode === "uninstall" ? props.initialDepth ?? "moderate" : "advanced");
  const [quiet, setQuiet] = useState(batch || (props.mode === "uninstall" && !!props.initialQuiet));
  const [disposalKind, setDisposalKind] = useState<"backup" | "delete" | "shred">("backup");
  const [method] = useState<ShredMethod>("dod3");
  const [plan, setPlan] = useState<{ command: string | null; quiet_supported: boolean } | null>(null);
  const [items, setItems] = useState<Leftover[]>(props.mode === "review" ? props.items : []);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<{ op: number; report: Report } | null>(null);
  const [changed, setChanged] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const [showHow, setShowHow] = useState(false);
  // Bumped when the user stops waiting, so a late uninstaller result is ignored.
  const runId = useRef(0);

  useEffect(() => {
    if (step !== "uninstalling") return;
    setElapsed(0);
    const started = Date.now();
    const h = window.setInterval(() => setElapsed(Math.floor((Date.now() - started) / 1000)), 1000);
    return () => window.clearInterval(h);
  }, [step]);

  useEffect(() => {
    if (props.mode !== "uninstall") return;
    api.uninstallPlan(app.id).then(setPlan).catch(() => setPlan(null));
  }, [app.id, props.mode]);

  const disposal: Disposal = disposalKind === "shred" ? { kind: "shred", method } : { kind: disposalKind };
  const selected = useMemo(() => items.filter((l) => l.selected), [items]);
  const selectedBytes = selected.reduce((s, l) => s + l.size_bytes, 0);
  const busy = step === "uninstalling" || step === "scanning" || step === "removing";

  async function scan() {
    setStep("scanning");
    try {
      setItems(await api.scanLeftovers(app.id, depth));
    } catch (e) {
      setError(errorText(e));
    }
    setStep("review");
  }

  async function start() {
    api.restorePointStart(`before removing ${app.name}`).catch(() => {});
    setError(null);
    setNote(null);
    if (!plan?.command) return scan();
    setStep("uninstalling");
    const me = ++runId.current;
    try {
      const o = await api.runUninstaller(app.id, quiet);
      if (me !== runId.current) return;
      setChanged(true);
      setNote(o.entry_removed ? t("wiz.finished", { s: Math.max(1, Math.round(o.elapsed_ms / 1000)) }) : t("wiz.notRemoved"));
    } catch (e) {
      if (me !== runId.current) return;
      setNote(errorText(e));
    }
    await scan();
  }

  /** The user says the uninstaller is gone: stop waiting and look for leftovers now. */
  function stopWaiting() {
    runId.current++;
    setChanged(true);
    scan();
  }

  async function remove(dryRun: boolean) {
    if (!dryRun && disposalKind !== "backup") {
      const ok = await confirm({
        title: t(disposalKind === "shred" ? "confirm.shredTitle" : "confirm.noBackupTitle"),
        message: t(disposalKind === "shred" ? "confirm.wizShredMsg" : "confirm.noBackupMsg", { n: selected.length }),
        confirmLabel: t("wiz.remove", { n: selected.length }),
        danger: true,
        image: ill.uninstall,
      });
      if (!ok) return;
    }
    setError(null);
    setStep("removing");
    try {
      const r = await api.removeLeftovers(app, items, depth, dryRun, disposal, props.mode === "review" ? props.kind : undefined);
      setResult({ op: r.operation_id, report: r.report });
      if (dryRun) {
        setNote(t("wiz.dry", { n: r.report.totals.to_remove, size: bytes(r.report.totals.bytes_to_remove) }));
        setStep("review");
      } else {
        setChanged(true);
        setStep("done");
      }
    } catch (e) {
      setError(errorText(e));
      setStep("review");
    }
  }

  function next() {
    if (index + 1 < queue.length) {
      setIndex(index + 1);
      setItems([]);
      setResult(null);
      setNote(null);
      setStep("confirm");
    } else {
      props.onClose(changed, undoSummary());
    }
  }

  function undoSummary() {
    return result && !result.report.dry_run && disposalKind === "backup" && result.report.totals.removed
      ? { op: result.op, removed: result.report.totals.removed }
      : undefined;
  }

  async function exportReport() {
    if (!result) return;
    const path = await save({ defaultPath: `raze-${result.op}.html`, filters: [{ name: "Report", extensions: ["html", "json"] }] });
    if (path) await api.exportReport(result.op, path);
  }

  const current = step === "confirm" ? 0 : step === "uninstalling" || step === "scanning" ? 1 : step === "done" ? 3 : 2;
  const freed = result ? result.report.items.filter((i) => i.outcome === "removed" || i.outcome === "shredded").reduce((s, i) => s + i.size_bytes, 0) : 0;

  return (
    <div className="scrim" onKeyDown={(e) => e.key === "Escape" && !busy && props.onClose(changed)}>
      <div className="sheet wizard" role="dialog" aria-modal="true" aria-labelledby="sheet-title">
        <div className="sheet-head">
          <div className="row-flex">
            <AppIcon src={icon} name={app.name} size={28} />
            <h2 id="sheet-title" className="grow trunc">
              {props.mode === "review" ? t("wiz.reviewTitle", { name: app.name }) : t("wiz.title", { name: app.name })}
            </h2>
            {batch && <span className="badge">{index + 1} / {queue.length}</span>}
          </div>
          {props.mode === "uninstall" && (
            <ol className="stepper">
              {STEPS.map((s, i) => (
                <li key={s.key} data-state={i < current ? "done" : i === current ? "now" : "next"}>
                  <span className="dot">{i < current ? <Check size={14} /> : <s.icon size={14} />}</span>
                  <span>{t(s.key)}</span>
                </li>
              ))}
            </ol>
          )}
        </div>

        <div className="sheet-body">
          {error && <ErrorBanner error={error} />}

          {step === "confirm" && (
            <div className="stack">
              <img className="phase-img prep" src={ill.prepare} alt="" draggable={false} />
              <div className="section-title" style={{ margin: "4px 0 0" }}>{t("wiz.depthQ")}</div>
              <div className="depths" role="radiogroup" aria-label={t("wiz.depthQ")}>
                {DEPTHS.map((d) => (
                  <button key={d.value} role="radio" aria-checked={depth === d.value} className="depth" onClick={() => setDepth(d.value)}>
                    <ArtDepth level={d.level} />
                    <b>{t(d.title)}</b>
                    <span>{t(d.desc)}</span>
                  </button>
                ))}
              </div>
              {plan && !plan.command && <Banner kind="info">{t("wiz.noUninstaller")}</Banner>}
              {plan?.quiet_supported && (
                <label className="row-flex"><input type="checkbox" className="check" checked={quiet} onChange={(e) => setQuiet(e.target.checked)} />{t("wiz.quiet")}</label>
              )}
            </div>
          )}

          {step === "uninstalling" && (
            <div className="phase">
              <img className="phase-img float" src={ill.uninstall} alt="" draggable={false} />
              <b>{t("wiz.running")}</b>
              <span>{t("wiz.runningD")}</span>
              <span className="num faint">{t("wiz.elapsed", { s: elapsed })}</span>
            </div>
          )}
          {step === "scanning" && (
            <div className="phase"><img className="phase-img sweep" src={ill.scan} alt="" draggable={false} /><b>{t("wiz.scanning")}</b><span>{t("wiz.scanningD")}</span></div>
          )}

          {(step === "review" || step === "removing") && (
            <>
              {note && <div style={{ marginBottom: 12 }}><Banner kind="info">{note}</Banner></div>}
              {items.length > 0 && (
                <div className="review-head">
                  <img className="review-img" src={ill.review} alt="" draggable={false} />
                  <div>
                    <b>{t("wiz.reviewHead", { n: items.length })}</b>
                    <div className="muted">{t("wiz.reviewD")}</div>
                    <button className="link" onClick={() => setShowHow(!showHow)}>{t("wiz.howFound")}</button>
                    {showHow && <div className="how">{t("wiz.howFoundD")}</div>}
                  </div>
                </div>
              )}
              <LeftoverReview items={items} onChange={setItems} />
            </>
          )}

          {step === "done" && result && (
            <div className="phase">
              <img className="phase-img pop" src={ill.done} alt="" draggable={false} />
              <b>{t("wiz.doneTitle")}</b>
              <span>{t("wiz.doneD", { n: result.report.totals.removed, size: bytes(freed) })}</span>
              {result.report.totals.failed > 0 && (
                <>
                  <span className="muted">{t("wiz.doneFailed", { n: result.report.totals.failed })}</span>
                  <ul className="failed-list">
                    {result.report.items.filter((i) => i.outcome && !["removed", "shredded", "already gone"].includes(i.outcome)).slice(0, 8).map((i) => (
                      <li key={i.path + (i.value ?? "")}>
                        <span className="mono trunc">{i.path}{i.value ? ` → ${i.value}` : ""}</span>
                        <span className="why">{outcomeText(i.outcome!, lang)}</span>
                      </li>
                    ))}
                  </ul>
                </>
              )}
              {disposalKind === "backup" && <span className="muted">{t("wiz.doneBackup")}</span>}
            </div>
          )}
        </div>

        <div className="sheet-foot">
          {step === "confirm" && (
            <>
              <button className="btn ghost" onClick={() => props.onClose(changed)}>{t("wiz.cancel")}</button>
              <span className="grow" />
              {plan?.command && <button className="btn" onClick={scan}>{t("wiz.findOnly")}</button>}
              <button className="btn danger lg" onClick={start} autoFocus>
                {plan?.command ? t("wiz.start") : t("wiz.next")} <ArrowRight size={16} />
              </button>
            </>
          )}
          {busy && step !== "removing" && (
            <>
              <Spinner />
              <span className="grow" />
              {step === "uninstalling" && elapsed >= 5 && <button className="btn primary" onClick={stopWaiting}>{t("wiz.continue")}</button>}
            </>
          )}
          {(step === "review" || step === "removing") && (
            <>
              <Select label={t("wiz.how")} value={disposalKind} onChange={setDisposalKind} minWidth={300} options={[
                { value: "backup", label: t("wiz.backup"), description: t("wiz.backupD"), icon: <ArchiveRestore size={16} /> },
                { value: "delete", label: t("wiz.delete"), description: t("wiz.deleteD"), icon: <Trash2 size={16} /> },
                { value: "shred", label: t("wiz.shred"), description: t("wiz.shredD"), icon: <Flame size={16} />, danger: true },
              ]} />
              <span className="grow muted num">{t("wiz.selected", { n: selected.length, size: bytes(selectedBytes) })}</span>
              <button className="btn" disabled={step === "removing" || !items.length} onClick={() => remove(true)}>{t("wiz.preview")}</button>
              {!items.length ? (
                <button className="btn primary" onClick={next}>{batch && index + 1 < queue.length ? t("wiz.nextApp") : t("wiz.done")}</button>
              ) : (
                <button className="btn" disabled={step === "removing"} onClick={next}>
                  {batch && index + 1 < queue.length ? t("wiz.skip") : t("wiz.finishNoDelete")}
                </button>
              )}
              {items.length > 0 && (
                <button className="btn danger lg" disabled={!selected.length || step === "removing"} onClick={() => remove(false)}>
                  {step === "removing" ? <Spinner /> : null} {t("wiz.remove", { n: selected.length })} <ArrowRight size={16} />
                </button>
              )}
            </>
          )}
          {step === "done" && (
            <>
              <button className="btn" onClick={exportReport}>{t("wiz.export")}</button>
              <span className="grow" />
              <button className="btn primary lg" onClick={next} autoFocus>{index + 1 < queue.length ? t("wiz.nextApp") : t("wiz.done")}</button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
