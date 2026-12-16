import { useEffect, useRef, useState } from "react";
import { ArrowLeft, ArrowRight } from "lucide-react";
import { Segmented } from "./components";
import { ill } from "./illustrations";
import { useT, type TKey } from "./i18n";
import { currentTheme, setTheme, type Theme } from "./theme";

const KEY = "raze.onboarded";

/** First launch only (and `?onboard` in development). */
export function shouldOnboard() {
  if (import.meta.env.DEV && new URLSearchParams(location.search).has("onboard")) return true;
  return !localStorage.getItem(KEY);
}

const STEPS: { image: string; title: TKey; body: TKey }[] = [
  { image: ill.pickApp, title: "onb.1t", body: "onb.1b" },
  { image: ill.review, title: "onb.2t", body: "onb.2b" },
  { image: ill.historyEmpty, title: "onb.3t", body: "onb.3b" },
];

/** Three short screens: what Raze does, how it stays safe, and two preferences. */
export function Onboarding({ onDone }: { onDone: () => void }) {
  const { t, lang, setLang } = useT();
  const [step, setStep] = useState(0);
  const [theme, setThemeState] = useState<Theme>(currentTheme());
  const next = useRef<HTMLButtonElement>(null);
  const last = step === STEPS.length - 1;
  const s = STEPS[step];

  useEffect(() => { next.current?.focus(); }, [step]);

  const finish = () => {
    localStorage.setItem(KEY, "1");
    onDone();
  };

  return (
    <div className="scrim confirm-scrim" onKeyDown={(e) => {
      if (e.key === "Escape") finish();
      if (e.key === "ArrowRight" && !last) setStep(step + 1);
      if (e.key === "ArrowLeft" && step > 0) setStep(step - 1);
    }}>
      <div className="confirm onboard" role="dialog" aria-modal="true" aria-labelledby="onb-title" aria-describedby="onb-body">
        <button className="btn ghost sm onboard-skip" onClick={finish}>{t("onb.skip")}</button>
        <div className="confirm-art"><img key={step} src={s.image} alt="" draggable={false} /></div>
        <h2 id="onb-title">{t(s.title)}</h2>
        <p id="onb-body" className="confirm-msg">{t(s.body)}</p>

        {last && (
          <div className="onboard-prefs">
            <Segmented label={t("set.language")} value={lang} onChange={setLang}
              options={[{ value: "tr", label: "Türkçe" }, { value: "en", label: "English" }]} />
            <Segmented<Theme> label={t("set.theme")} value={theme} onChange={(v) => { setThemeState(v); setTheme(v); }} options={[
              { value: "system", label: t("set.themeSystem") }, { value: "light", label: t("set.themeLight") }, { value: "dark", label: t("set.themeDark") },
            ]} />
          </div>
        )}

        <div className="onboard-dots" aria-label={t("onb.step", { n: step + 1, of: STEPS.length })}>
          {STEPS.map((_, i) => <span key={i} data-on={i === step || undefined} />)}
        </div>

        <div className="confirm-actions">
          <button className="btn lg" disabled={step === 0} onClick={() => setStep(step - 1)}><ArrowLeft /> {t("onb.back")}</button>
          <button ref={next} className="btn lg primary" onClick={() => (last ? finish() : setStep(step + 1))}>
            {last ? t("onb.start") : <>{t("onb.next")} <ArrowRight /></>}
          </button>
        </div>
      </div>
    </div>
  );
}
