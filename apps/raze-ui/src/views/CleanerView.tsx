import { useEffect, useMemo, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { Eraser, Globe, RefreshCw, ShieldAlert, Sparkles, Trash } from "lucide-react";
import { api, bytes, errorText, type Env, type TargetSummary } from "../api";
import { Banner, Spinner, useAsync } from "../components";
import { useT, type TKey } from "../i18n";

const GROUPS: { id: "junk" | "browser" | "privacy"; title: TKey; blurb: TKey; icon: typeof Trash }[] = [
  { id: "junk", title: "clean.junk", blurb: "clean.junkD", icon: Trash },
  { id: "browser", title: "clean.browser", blurb: "clean.browserD", icon: Globe },
  { id: "privacy", title: "clean.privacy", blurb: "clean.privacyD", icon: Eraser },
];

/** Target labels come from the engine in English; Turkish versions live here. */
const TARGET_TR: Record<string, [string, string]> = {
  "user-temp": ["Geçici dosyalarınız", "Programların %TEMP% klasöründe bıraktıkları. Kullanımdakiler atlanır."],
  "windows-temp": ["Windows geçici klasörü", "C:\\Windows\\Temp."],
  "crash-dumps": ["Çökme dökümleri", "Çöken programların bellek dökümleri."],
  "error-reports": ["Windows hata raporları", "Bekleyen ve arşivlenmiş hata raporları."],
  "thumbnail-cache": ["Küçük resim önbelleği", "Kendiliğinden yeniden oluşturulur."],
  "installer-leftovers": ["Kurulum artıkları", "30 günden eski indirilmiş kurulum önbellekleri."],
  "delivery-optimization": ["Teslim İyileştirme önbelleği", "Windows Update eşler arası önbelleği."],
  "chromium-cache": ["Chrome, Edge, Brave, Opera: önbellek", "Sayfa, kod ve grafik önbellekleri."],
  "firefox-cache": ["Firefox: önbellek", "Tüm profillerin önbelleği."],
  "chromium-cookies": ["Chromium tarayıcıları: çerezler", "Tüm sitelerden çıkış yaparsınız."],
  "chromium-history": ["Chromium tarayıcıları: geçmiş", "Gezinme ve indirme geçmişi."],
  "firefox-cookies": ["Firefox: çerezler", "Tüm sitelerden çıkış yaparsınız."],
  "firefox-history": ["Firefox: geçmiş", "Yer imleri Firefox yedeklerinden geri gelir."],
  "recent-docs": ["Son kullanılanlar", "Son açılan dosyaların listesi."],
  "jump-lists": ["Atlama listeleri", "Görev çubuğundaki son öğeler (sabitlenenler de gider)."],
  "run-history": ["Çalıştır geçmişi", "Çalıştır penceresi ve Gezgin adres çubuğu geçmişi."],
  "prefetch": ["Prefetch", "Hangi programların çalıştığının kaydı. Sonraki açılış biraz yavaşlar."],
  "event-logs": ["Olay günlükleri", "Uygulama, Sistem ve Kurulum günlüklerini temizler."],
};

export function CleanerView({ env, toast }: { env: Env | null; toast: (msg: string) => void }) {
  const { t, lang } = useT();
  const scan = useAsync(api.cleanScan);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [volume, setVolume] = useState("C:");
  const [wiping, setWiping] = useState(false);

  useEffect(() => {
    if (scan.data) {
      setPicked(new Set(scan.data.filter((x) => !x.target.opt_in && x.items > 0 && (!x.target.needs_admin || env?.elevated)).map((x) => x.target.id)));
    }
  }, [scan.data, env?.elevated]);

  const byGroup = useMemo(() => {
    const m: Record<string, TargetSummary[]> = {};
    for (const x of scan.data ?? []) (m[x.target.group] ??= []).push(x);
    return m;
  }, [scan.data]);

  const total = (scan.data ?? []).filter((x) => picked.has(x.target.id)).reduce((s, x) => s + x.bytes, 0);
  const label = (x: TargetSummary) => (lang === "tr" && TARGET_TR[x.target.id]) || [x.target.label, x.target.detail];

  async function run() {
    setBusy(true);
    setError(null);
    try {
      const r = await api.cleanRun([...picked]);
      setResult(t("clean.done", { n: r.removed.toLocaleString(), size: bytes(r.bytes) }) + (r.failed ? t("clean.skipped", { n: r.failed }) : ""));
      toast(bytes(r.bytes));
      scan.reload();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function wipe() {
    if (!(await ask(t("clean.wipeAsk", { v: volume }), { title: "Raze", kind: "warning" }))) return;
    setWiping(true);
    try {
      await api.wipeFreeSpace(volume);
      toast(t("common.done"));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWiping(false);
    }
  }

  return (
    <>
      <div className="head">
        <h1>{t("clean.title")}</h1>
        <span className="sub">{t("clean.sub")}</span>
        <span className="spacer" />
        <button className="btn ghost" onClick={scan.reload} disabled={scan.loading}><RefreshCw /> {t("clean.rescan")}</button>
      </div>
      <div className="content">
        <div className="stack" style={{ maxWidth: 900 }}>
          <div className="card hero-clean">
            <Sparkles size={28} />
            <div className="grow">
              <b className="num">{scan.loading ? t("clean.measuring") : bytes(total) || "0 B"}</b>
              <span className="muted">{t("clean.sub")}</span>
            </div>
            <button className="btn danger lg" disabled={busy || !picked.size || scan.loading} onClick={run}>
              {busy ? <Spinner /> : null} {t("clean.run", { size: bytes(total) || "0 B" })}
            </button>
          </div>
          {result && <Banner kind="ok">{result}</Banner>}
          {error && <Banner kind="error">{error}</Banner>}
          {GROUPS.map((g) => (
            <section key={g.id} className="card">
              <div className="group-head" style={{ paddingTop: 0 }}>
                <span className="kind-icon"><g.icon size={14} /></span>
                <div className="grow"><b>{t(g.title)}</b><div className="muted" style={{ fontWeight: 400, fontSize: 12 }}>{t(g.blurb)}</div></div>
              </div>
              {(byGroup[g.id] ?? []).map((x) => {
                const blocked = x.target.needs_admin && !env?.elevated;
                const [name, detail] = label(x);
                return (
                  <label key={x.target.id} className="clean-row" data-disabled={blocked || !x.items || undefined}>
                    <input type="checkbox" className="check" disabled={blocked || !x.items} checked={picked.has(x.target.id)}
                      onChange={(e) => {
                        const n = new Set(picked);
                        if (e.target.checked) n.add(x.target.id);
                        else n.delete(x.target.id);
                        setPicked(n);
                      }} />
                    <div className="grow">
                      <div className="row-flex">
                        <span>{name}</span>
                        {x.target.opt_in && <span className="badge warn">{t("clean.optin")}</span>}
                        {blocked && <span className="badge"><ShieldAlert size={12} style={{ marginRight: 3 }} />{t("clean.admin")}</span>}
                      </div>
                      <div className="muted" style={{ fontSize: 12 }}>{detail}</div>
                    </div>
                    <span className="num muted">{x.items ? t("clean.items", { n: x.items.toLocaleString() }) : t("clean.empty")}</span>
                    <b className="num" style={{ width: 80, textAlign: "right" }}>{bytes(x.bytes)}</b>
                  </label>
                );
              })}
            </section>
          ))}
          <section className="card row-flex">
            <Eraser size={18} />
            <div className="grow">
              <b>{t("clean.evidence")}: {t("clean.wipe")}</b>
              <div className="muted" style={{ fontSize: 12 }}>{t("clean.wipeD")}</div>
            </div>
            <input className="input" style={{ width: 64 }} value={volume} onChange={(e) => setVolume(e.target.value)} aria-label="Volume" />
            <button className="btn" disabled={wiping} onClick={wipe}>{wiping ? <Spinner /> : null} {t("clean.wipeBtn")}</button>
          </section>
        </div>
      </div>
    </>
  );
}
