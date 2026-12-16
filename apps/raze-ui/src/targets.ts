import type { Lang } from "./i18n";

/** Cleaner target names and explanations. The engine sends English; these are the UI's words. */
export const TARGETS: Record<string, Record<Lang, [string, string]>> = {
  "custom-folders": {
    tr: ["Sizin klasörleriniz", "Buraya eklediğiniz klasörlerin içi boşaltılır."],
    en: ["Your folders", "Empties the folders you add here."],
  },
  "user-temp": {
    tr: ["Geçici dosyalarınız", "Programların %TEMP% klasöründe bıraktıkları. Kullanımdakiler atlanır."],
    en: ["Your temporary files", "What programs left in %TEMP%. Files in use are skipped."],
  },
  "windows-temp": { tr: ["Windows geçici klasörü", "C:\\Windows\\Temp içindekiler."], en: ["Windows temp folder", "Everything in C:\\Windows\\Temp."] },
  "crash-dumps": { tr: ["Çökme dökümleri", "Çöken programların bellek kayıtları."], en: ["Crash dumps", "Memory dumps from crashed programs."] },
  "error-reports": { tr: ["Hata raporları", "Windows'un gönderilmeyi bekleyen ve arşivlenmiş raporları."], en: ["Error reports", "Queued and archived Windows error reports."] },
  "thumbnail-cache": { tr: ["Küçük resim önbelleği", "Gezgin bunu kendiliğinden yeniden oluşturur."], en: ["Thumbnail cache", "Explorer rebuilds it on its own."] },
  "installer-leftovers": { tr: ["Kurulum artıkları", "30 günden eski indirilmiş kurulum önbellekleri."], en: ["Installer leftovers", "Downloaded installer caches older than 30 days."] },
  "delivery-optimization": { tr: ["Windows Update önbelleği", "Teslim İyileştirme'nin indirdiği güncelleme parçaları."], en: ["Windows Update cache", "Update pieces downloaded by Delivery Optimization."] },
  "chromium-cache": { tr: ["Chrome, Edge, Brave, Opera önbelleği", "Sayfa, kod ve grafik önbellekleri."], en: ["Chrome, Edge, Brave, Opera cache", "Page, code and graphics caches."] },
  "firefox-cache": { tr: ["Firefox önbelleği", "Tüm profillerin önbelleği."], en: ["Firefox cache", "Cache of every profile."] },
  "chromium-cookies": { tr: ["Chromium çerezleri", "Tüm sitelerden çıkış yaparsınız."], en: ["Chromium cookies", "Signs you out of every site."] },
  "chromium-history": { tr: ["Chromium geçmişi", "Gezinme ve indirme geçmişi."], en: ["Chromium history", "Browsing and download history."] },
  "firefox-cookies": { tr: ["Firefox çerezleri", "Tüm sitelerden çıkış yaparsınız."], en: ["Firefox cookies", "Signs you out of every site."] },
  "firefox-history": { tr: ["Firefox geçmişi", "Yer imleri Firefox'un yedeklerinden geri gelir."], en: ["Firefox history", "Bookmarks come back from Firefox's backups."] },
  "recent-docs": { tr: ["Son kullanılanlar", "Son açtığınız dosyaların listesi."], en: ["Recent items", "The list of files you opened recently."] },
  "jump-lists": { tr: ["Atlama listeleri", "Görev çubuğundaki son öğeler; sabitlenenler de gider."], en: ["Jump lists", "Recent items on the taskbar; pinned ones go too."] },
  "run-history": { tr: ["Çalıştır geçmişi", "Çalıştır penceresi ve Gezgin adres çubuğu geçmişi."], en: ["Run history", "Run dialog and Explorer address bar history."] },
  prefetch: { tr: ["Prefetch kayıtları", "Hangi programların çalıştığı. Sonraki açılış biraz yavaşlar."], en: ["Prefetch records", "Which programs ran. The next boot is slightly slower."] },
  "event-logs": { tr: ["Olay günlükleri", "Uygulama, Sistem ve Kurulum günlükleri."], en: ["Event logs", "Application, System and Setup logs."] },
};

export function targetName(id: string, lang: Lang): string {
  return TARGETS[id]?.[lang][0] ?? id;
}
