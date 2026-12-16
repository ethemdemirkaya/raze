import { useEffect, useState } from "react";
import { FolderOpen } from "lucide-react";
import { api, bytes, errorText, type Depth, type Env, type Settings } from "../api";
import { Segmented, Switch, PageHero, ErrorBanner } from "../components";
import { ill } from "../illustrations";
import { countSkippedConfirmations, resetConfirmations, useConfirm } from "../confirm";
import { Select } from "../Select";
import { currentTheme, setTheme, type Theme } from "../theme";
import { useT } from "../i18n";

export function SettingsView({ env, toast }: { env: Env | null; toast: (msg: string) => void }) {
  const { t, lang, setLang } = useT();
  const confirm = useConfirm();
  const [theme, setThemeState] = useState<Theme>(currentTheme());
  const [skipped, setSkipped] = useState(countSkippedConfirmations());
  const [s, setS] = useState<Settings | null>(null);
  const [backupBytes, setBackupBytes] = useState(0);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.settingsGet().then(setS).catch((e) => setError(errorText(e)));
    api.backups().then((b) => setBackupBytes(b.reduce((n, x) => n + x.bytes, 0))).catch(() => {});
  }, []);

  async function update(patch: Partial<Settings>) {
    if (!s) return;
    const next = { ...s, ...patch };
    setS(next);
    try {
      await api.settingsSet(next);
    } catch (e) {
      setError(errorText(e));
    }
  }

  async function purgeAll() {
    if (!(await confirm({ title: t("confirm.purgeAllTitle"), message: t("set.purgeAsk"), confirmLabel: t("set.purgeAll"), danger: true, image: ill.historyEmpty }))) return;
    const freed = await api.purgeAllBackups();
    setBackupBytes(0);
    toast(t("set.purged", { size: bytes(freed) || "0 B" }));
  }

  return (
    <div className="page">
      <PageHero title={t("set.title")} sub={t("set.sub")} art={ill.settingsHero} />
      <div className="page-body">
        {error && <ErrorBanner error={error} />}
        {s && (
          <>
            <section className="block">
              <h2 className="day">{t("set.general")}</h2>
              <ul className="rows settings">
                <li><div className="row-item">
                  <span className="grow"><span className="row-title">{t("set.language")}</span></span>
                  <Segmented label={t("set.language")} value={lang} onChange={setLang} options={[{ value: "tr", label: "Türkçe" }, { value: "en", label: "English" }]} />
                </div></li>
                <li><div className="row-item">
                  <span className="grow"><span className="row-title">{t("set.theme")}</span><span className="row-sub">{t("set.themeD")}</span></span>
                  <Segmented<Theme> label={t("set.theme")} value={theme} onChange={(v) => { setThemeState(v); setTheme(v); }} options={[
                    { value: "system", label: t("set.themeSystem") }, { value: "light", label: t("set.themeLight") }, { value: "dark", label: t("set.themeDark") },
                  ]} />
                </div></li>
              </ul>
            </section>

            <section className="block">
              <h2 className="day">{t("set.removal")}</h2>
              <ul className="rows settings">
                <li><div className="row-item">
                  <span className="grow"><span className="row-title">{t("set.depth")}</span><span className="row-sub">{t("set.depthD")}</span></span>
                  <Segmented<Depth> label={t("set.depth")} value={s.default_depth} onChange={(v) => update({ default_depth: v })} options={[
                    { value: "safe", label: t("wiz.safe") }, { value: "moderate", label: t("wiz.moderate") }, { value: "advanced", label: t("wiz.advanced") },
                  ]} />
                </div></li>
                <li><div className="row-item">
                  <span className="grow"><span className="row-title">{t("set.quiet")}</span><span className="row-sub">{t("set.quietD")}</span></span>
                  <Switch checked={s.quiet_uninstall} onChange={(v) => update({ quiet_uninstall: v })} label={t("set.quiet")} />
                </div></li>
                <li><div className="row-item">
                  <span className="grow"><span className="row-title">{t("set.allUsers")}</span><span className="row-sub">{t("set.allUsersD")}</span></span>
                  <Switch checked={s.scan_all_users} onChange={(v) => update({ scan_all_users: v })} label={t("set.allUsers")} />
                </div></li>
                <li><div className="row-item">
                  <span className="grow"><span className="row-title">{t("set.restore")}</span><span className="row-sub">{t("set.restoreD")}</span></span>
                  <Switch checked={s.restore_points} onChange={(v) => update({ restore_points: v })} label={t("set.restore")} />
                </div></li>
              </ul>
            </section>

            <section className="block">
              <h2 className="day">{t("set.confirms")}</h2>
              <ul className="rows settings">
                <li><div className="row-item">
                  <span className="grow"><span className="row-title">{t("set.confirmsReset")}</span><span className="row-sub">{t("set.confirmsD", { n: skipped })}</span></span>
                  <button className="btn sm" disabled={!skipped} onClick={() => { resetConfirmations(); setSkipped(0); toast(t("set.confirmsDone")); }}>{t("set.confirmsBtn")}</button>
                </div></li>
              </ul>
            </section>

            <section className="block">
              <h2 className="day">{t("set.backups")}</h2>
              <ul className="rows settings">
                <li><div className="row-item">
                  <span className="grow"><span className="row-title">{t("set.retention")}</span><span className="row-sub">{t("set.retentionD")}</span></span>
                  <Select label={t("set.retention")} value={s.backup_retention_days} minWidth={150}
                    onChange={(v) => update({ backup_retention_days: v })}
                    options={[...[7, 14, 30, 90, 365].map((d) => ({ value: d, label: t("set.days", { n: d }) })), { value: 0, label: t("set.forever") }]} />
                </div></li>
                <li><div className="row-item">
                  <span className="grow">
                    <span className="row-title">{t("set.backupSize")}</span>
                    <span className="row-sub mono trunc">{env?.data_dir}\backups</span>
                  </span>
                  <b className="num">{bytes(backupBytes) || "0 B"}</b>
                  <button className="btn sm" onClick={() => env && api.openFolder(env.data_dir)}><FolderOpen size={14} /> {t("set.open")}</button>
                  <button className="btn sm danger" disabled={!backupBytes} onClick={purgeAll}>{t("set.purgeAll")}</button>
                </div></li>
              </ul>
            </section>

            <section className="block">
              <h2 className="day">{t("set.about")}</h2>
              <p className="footnote">
                Raze {env?.version}{env?.portable ? ` · ${t("set.portable")}` : ""} · {env?.elevated ? t("set.elevated") : t("set.notElevated")} · {t("nav.footer")}
              </p>
            </section>
          </>
        )}
      </div>
    </div>
  );
}
