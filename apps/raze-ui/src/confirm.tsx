import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { AlertTriangle } from "lucide-react";
import { useT } from "./i18n";

export type ConfirmOptions = {
  title: string;
  message: ReactNode;
  confirmLabel: string;
  /** Red confirm button: the action deletes something. */
  danger?: boolean;
  /** Illustration shown at the top of the dialog. */
  image?: string;
  /** Offer "don't ask again" for this kind of action. Leave unset for irreversible actions. */
  dontAskKey?: string;
};

type Pending = ConfirmOptions & { resolve: (ok: boolean) => void };

const Ctx = createContext<(o: ConfirmOptions) => Promise<boolean>>(async () => false);

const storageKey = (k: string) => `raze.dontAsk.${k}`;

/** Forget every "don't ask again" choice. */
export function resetConfirmations() {
  for (const k of Object.keys(localStorage)) if (k.startsWith("raze.dontAsk.")) localStorage.removeItem(k);
}

export function countSkippedConfirmations() {
  return Object.keys(localStorage).filter((k) => k.startsWith("raze.dontAsk.")).length;
}

/** Raze's own confirmation dialog, replacing the plain system message box. */
export function ConfirmProvider({ children }: { children: ReactNode }) {
  const { t } = useT();
  const [pending, setPending] = useState<Pending | null>(null);
  const [dontAsk, setDontAsk] = useState(false);
  const confirmBtn = useRef<HTMLButtonElement>(null);
  const cancelBtn = useRef<HTMLButtonElement>(null);

  const confirm = useCallback((o: ConfirmOptions) => {
    if (o.dontAskKey && localStorage.getItem(storageKey(o.dontAskKey)) === "1") return Promise.resolve(true);
    return new Promise<boolean>((resolve) => {
      setDontAsk(false);
      setPending({ ...o, resolve });
    });
  }, []);

  function close(ok: boolean) {
    if (!pending) return;
    if (ok && dontAsk && pending.dontAskKey) localStorage.setItem(storageKey(pending.dontAskKey), "1");
    pending.resolve(ok);
    setPending(null);
  }

  useEffect(() => {
    // Destructive dialogs start on Cancel, so a stray Enter never deletes anything.
    if (pending) (pending.danger ? cancelBtn : confirmBtn).current?.focus();
  }, [pending]);

  return (
    <Ctx.Provider value={confirm}>
      {children}
      {pending && (
        <div className="scrim confirm-scrim" onMouseDown={(e) => e.target === e.currentTarget && close(false)}
          onKeyDown={(e) => e.key === "Escape" && close(false)}>
          <div className="confirm" role="alertdialog" aria-modal="true" aria-labelledby="confirm-title" aria-describedby="confirm-msg"
            data-danger={pending.danger || undefined}>
            <div className="confirm-art">
              {pending.image ? <img src={pending.image} alt="" draggable={false} /> : <span className="confirm-icon"><AlertTriangle /></span>}
            </div>
            <h2 id="confirm-title">{pending.title}</h2>
            <div id="confirm-msg" className="confirm-msg">{pending.message}</div>
            {pending.dontAskKey && (
              <label className="confirm-dont">
                <input type="checkbox" className="check" checked={dontAsk} onChange={(e) => setDontAsk(e.target.checked)} />
                {t("confirm.dontAsk")}
              </label>
            )}
            <div className="confirm-actions">
              <button ref={cancelBtn} className="btn lg" onClick={() => close(false)}>{t("wiz.cancel")}</button>
              <button ref={confirmBtn} className={`btn lg ${pending.danger ? "danger" : "primary"}`} onClick={() => close(true)}>
                {pending.confirmLabel}
              </button>
            </div>
          </div>
        </div>
      )}
    </Ctx.Provider>
  );
}

export const useConfirm = () => useContext(Ctx);
