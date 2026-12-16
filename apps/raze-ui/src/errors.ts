import type { Lang } from "./i18n";

/** Turns raw engine messages ("failed: Access is denied. (os error 5) (run elevated to force)")
 *  into a sentence in the user's language that says what happened and what to do. The original
 *  text is kept as a short technical detail. */
type Rule = { test: RegExp; tr: string; en: string };

const RULES: Rule[] = [
  { test: /os error 5|access is denied|erişim engellendi/i, tr: "Windows erişimi reddetti. Dosya başka bir program tarafından kullanılıyor ya da korumalı olabilir.", en: "Windows denied access. The file may be in use or protected." },
  { test: /os error 32|being used by another process|başka bir işlem tarafından kullanıl/i, tr: "Dosya şu an başka bir program tarafından kullanılıyor. Programı kapatıp tekrar deneyin.", en: "Another program is using the file. Close it and try again." },
  { test: /os error 2|cannot find the file|sistem belirtilen dosyayı bulamıyor|not found/i, tr: "Öğe artık yok; zaten silinmiş olabilir.", en: "The item no longer exists; it may already be gone." },
  { test: /scheduled for reboot/i, tr: "Kullanımda olduğu için bir sonraki yeniden başlatmada silinecek.", en: "In use; it will be deleted at the next restart." },
  { test: /skipped: protected/i, tr: "Korunan bir sistem konumu olduğu için atlandı.", en: "Skipped: a protected system location." },
  { test: /^close (.+) first$/i, tr: "Önce $1 tarayıcısını tamamen kapatın.", en: "Close $1 completely first." },
  { test: /no uninstaller/i, tr: "Bu uygulamanın kaldırıcısı yok. Araçlar → Zorla kaldır ile izlerini silebilirsiniz.", en: "This app has no uninstaller. Use Tools → Forced removal to clear its traces." },
  { test: /elevation (was )?cancelled|elevation cancelled or failed/i, tr: "Yönetici izni verilmedi; işlem başlatılamadı.", en: "Administrator permission was not given, so it could not start." },
  { test: /could not start (.+?):/i, tr: "$1 başlatılamadı.", en: "Could not start $1." },
  { test: /no trace in progress/i, tr: "Devam eden bir kurulum kaydı yok.", en: "No install recording is in progress." },
  { test: /no backup for operation (\d+)/i, tr: "#$1 numaralı işlemin yedeği yok; geri alınamaz.", en: "Operation #$1 has no backup, so it cannot be undone." },
  { test: /already undone/i, tr: "Bu işlem zaten geri alınmış.", en: "This operation was already undone." },
  { test: /refusing to shred protected location (.+)/i, tr: "Korunan bir konum kurtarılamaz şekilde silinemez: $1", en: "A protected location cannot be shredded: $1" },
  { test: /exists again; not overwriting/i, tr: "Aynı yerde yeni bir öğe var; üzerine yazmamak için geri yüklenmedi.", en: "Something new is in that place, so it was not overwritten." },
  { test: /backup:/i, tr: "Yedek alınamadığı için silinmedi.", en: "Not deleted because a backup could not be made." },
  { test: /unknown app/i, tr: "Uygulama listede bulunamadı. Listeyi yenileyip tekrar deneyin.", en: "The app is no longer in the list. Refresh and try again." },
];

export function humanError(raw: unknown, lang: Lang): { text: string; detail: string } {
  const detail = (typeof raw === "string" ? raw : raw instanceof Error ? raw.message : JSON.stringify(raw)).replace(/^failed:\s*/i, "").trim();
  for (const r of RULES) {
    const m = detail.match(r.test);
    if (m) return { text: (lang === "tr" ? r.tr : r.en).replace(/\$(\d)/g, (_, i) => m[Number(i)] ?? ""), detail };
  }
  return { text: lang === "tr" ? "Bir şeyler ters gitti." : "Something went wrong.", detail };
}

/** One line for an item outcome in a report: localised, with the raw cause only if unmapped. */
export function outcomeText(outcome: string, lang: Lang): string {
  if (outcome === "removed") return lang === "tr" ? "silindi" : "removed";
  if (outcome === "shredded") return lang === "tr" ? "kurtarılamaz şekilde silindi" : "shredded";
  if (outcome === "already gone") return lang === "tr" ? "zaten yoktu" : "already gone";
  const h = humanError(outcome, lang);
  return h.text;
}
