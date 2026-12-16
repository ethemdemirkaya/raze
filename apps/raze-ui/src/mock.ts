/* Dev-only preview: `npm run dev` then open `/?mock&view=cleaner`. Installs a fake Tauri bridge
   with fixture data so every screen can be reviewed in a normal browser without touching the
   machine. Never bundled into release builds (guarded by import.meta.env.DEV). */

const day = (d: number, h = 10) => new Date(Date.UTC(2026, 11, 14 - d, h, 12)).toISOString();

const apps = [
  ["7-Zip 25.00 (x64)", "Igor Pavlov", "25.00", 5_800_000],
  ["Visual Studio Code", "Microsoft Corporation", "1.96.2", 412_000_000],
  ["Brave", "Brave Software Inc", "159.1.101.63", 591_000_000],
  ["Obsidian", "Obsidian.md", "1.7.7", 412_000_000],
  ["Adobe Illustrator 2025", "Adobe Inc.", "29.3.1", 4_700_000_000],
].map(([name, publisher, version, size], i) => ({
  id: `win32:HKLM:x64:${i}`, name, publisher, version, size_bytes: size, install_date: "2026-11-0" + (i + 1),
  install_location: `C:\\Program Files\\${name}`, uninstall_command: "x.exe", quiet_uninstall_command: null,
  arch: "x64", source: { kind: "registry", hive: "HKLM", view: "x64", key: `k${i}` }, icon_path: null,
  system_component: false, user_scope: null,
}));

const target = (id: string, group: string, label: string, detail: string, items: number, bytes: number, opt_in = false, needs_admin = false) =>
  ({ target: { id, group, label, detail, opt_in, needs_admin }, items, bytes });

const fixtures: Record<string, unknown> = {
  environment: { elevated: true, portable: false, data_dir: "C:\\Users\\u\\AppData\\Local\\Raze", version: "0.1.0" },
  list_apps: apps,
  app_icons: {},
  clean_scan: [
    target("user-temp", "junk", "Your temp folder", "", 4083, 21_900_000_000),
    target("windows-temp", "junk", "Windows temp folder", "", 212, 640_000_000, false, true),
    target("crash-dumps", "junk", "Crash dumps", "", 10, 155_000_000),
    target("error-reports", "junk", "Windows error reports", "", 28, 120_000),
    target("thumbnail-cache", "junk", "Thumbnail cache", "", 30, 228_000_000),
    target("installer-leftovers", "junk", "Installer leftovers", "", 0, 0, true),
    target("delivery-optimization", "junk", "Delivery Optimization cache", "", 41, 1_300_000_000, false, true),
    target("chromium-cache", "browser", "Chromium cache", "", 562, 6_200_000_000),
    target("firefox-cache", "browser", "Firefox cache", "", 0, 0),
    target("chromium-cookies", "browser", "Chromium cookies", "", 6, 3_100_000, true),
    target("chromium-history", "browser", "Chromium history", "", 12, 48_000_000, true),
    target("firefox-cookies", "browser", "Firefox cookies", "", 0, 0, true),
    target("firefox-history", "browser", "Firefox history", "", 0, 0, true),
    target("recent-docs", "privacy", "Recent items", "", 143, 410_000),
    target("jump-lists", "privacy", "Jump lists", "", 58, 2_400_000, true),
    target("run-history", "privacy", "Run history", "", 9, 0),
    target("prefetch", "privacy", "Prefetch", "", 311, 62_000_000, true, true),
    target("event-logs", "privacy", "Event logs", "", 3, 0, true, true),
  ],
  startup_list: [
    ["Brave Update Service (brave)", "service", 720, "high", true, "\"C:\\Program Files (x86)\\BraveSoftware\\Update\\BraveUpdate.exe\" /svc"],
    ["Microsoft Edge Update Service", "service", 720, "medium", true, "\"C:\\Program Files (x86)\\Microsoft\\EdgeUpdate\\MicrosoftEdgeUpdate.exe\" /svc"],
    ["Discord", "run_key_user", 1080, "high", true, "C:\\Users\\u\\AppData\\Local\\Discord\\Update.exe --processStart Discord.exe"],
    ["Steam", "run_key_user", 610, "medium", false, "\"C:\\Program Files (x86)\\Steam\\steam.exe\" -silent"],
    ["SecurityHealth", "run_key_machine", 200, "low", true, "%windir%\\system32\\SecurityHealthSystray.exe"],
    ["\\ZoomUpdateTaskUser", "scheduled_task_logon", 200, "low", true, "C:\\Users\\u\\AppData\\Roaming\\Zoom\\bin\\Zoom.exe --action=UpdateSched"],
    ["OneDrive", "run_key_user", 340, "low", true, "\"C:\\Program Files\\Microsoft OneDrive\\OneDrive.exe\" /background"],
  ].map(([name, location, ms, level, enabled, command]) => ({
    entry: { name, location, source: "HKCU\\...\\Run", command, image: null, image_size: null, publisher: null, enabled },
    impact: { est_ms: ms, level, factors: ["base cost of a logon process", "Squirrel updater (+600 ms)"] },
  })),
  operations: [
    { id: 9, kind: "uninstall", app_id: "a", app_name: "Slack", started_at: day(0, 4), finished_at: null, status: "ok", dry_run: false, bytes_reclaimed: 1_240_000_000, items_removed: 7, backup_dir: "x" },
    { id: 8, kind: "clean", app_id: null, app_name: "clean: user-temp, crash-dumps, thumbnail-cache", started_at: day(0, 3), finished_at: null, status: "partial", dry_run: false, bytes_reclaimed: 18_300_000_000, items_removed: 3911, backup_dir: null },
    { id: 7, kind: "uninstall", app_id: "b", app_name: "Old Java runtime", started_at: day(0, 1), finished_at: null, status: "failed", dry_run: false, bytes_reclaimed: 0, items_removed: 0, backup_dir: "x" },
    { id: 6, kind: "uninstall", app_id: "c", app_name: "Toolbar Helper", started_at: day(1, 22), finished_at: null, status: "undone", dry_run: false, bytes_reclaimed: 7_600_000, items_removed: 3, backup_dir: "x" },
    { id: 5, kind: "uninstall", app_id: "d", app_name: "Test App", started_at: day(1, 20), finished_at: null, status: "ok", dry_run: true, bytes_reclaimed: 0, items_removed: 0, backup_dir: null },
    { id: 4, kind: "rollback", app_id: "trace:2", app_name: "Node.js installer", started_at: day(5), finished_at: null, status: "ok", dry_run: false, bytes_reclaimed: 92_000_000, items_removed: 41, backup_dir: "x" },
  ],
  backups: [
    { operation_id: 9, label: "Slack", entries: 7, bytes: 1_240_000_000, undone: false },
    { operation_id: 7, label: "Old Java runtime", entries: 1, bytes: 0, undone: false },
    { operation_id: 6, label: "Toolbar Helper", entries: 3, bytes: 7_600_000, undone: true },
    { operation_id: 4, label: "Node.js installer", entries: 41, bytes: 92_000_000, undone: false },
  ],
  space_stats: { lifetime_bytes: 19_640_000_000, operations: 5, items_removed: 3962, by_app: [], by_month: [] },
  traces: [
    { id: 2, app_id: null, label: "node-v26.6.0-x64.msi", command: "node.msi", started_at: day(5), finished_at: day(5), changes: 1834 },
  ],
  trace_pending: null,
  drives: [
    { root: "C:", label: "Windows", total: 1_000_000_000_000, free: 182_000_000_000 },
    { root: "D:", label: "Oyunlar", total: 2_000_000_000_000, free: 96_000_000_000 },
  ],
  settings_get: { default_depth: "moderate", backup_retention_days: 30, restore_points: true, quiet_uninstall: false, scan_all_users: false,
    custom_clean_folders: ["D:\\Projects\\builds", "C:\\Users\\Public\\Downloads"], custom_clean_age_days: 30, clean_schedule: "weekly", clean_schedule_targets: ["user-temp", "crash-dumps", "thumbnail-cache"] },
  library_list: [{ schema: "raze.trace/1", app_name: "Node.js 26", created: "2026-12-09", items: new Array(1834) }],
  extensions_list: [
    ["Brave", "Personal", "uBlock Origin", "1.62.0", 9, true],
    ["Brave", "Personal", "React Developer Tools", "8.0.0", 5, true],
    ["Brave", "Work", "NordVPN proxy protection", "6.5.0", 17, false],
    ["Chrome", "Personal", "Volume Booster", "1.0.7", 9, true],
    ["Firefox", "default-release", "Dark Reader", "4.9.96", 6, true],
  ].map(([browser, profile, name, version, permissions, enabled], i) => ({
    browser, profile, name, version, permissions, enabled, process: "x.exe", profile_dir: "p", id: `id${i}`, description: "", path: "p",
  })),
};

/** `?mock=real` previews with this PC's real data, dumped by the CLI into the git-ignored
 *  `.fixtures/real.json` (never committed). */
export async function installMock() {
  const w = window as unknown as { __TAURI_INTERNALS__?: unknown };
  if (w.__TAURI_INTERNALS__) return;
  const mode = new URLSearchParams(location.search).get("mock");
  if (mode === "real" || mode === "sample") {
    try {
      const real = await (await fetch(`/.fixtures/${mode}.json`)).json();
      Object.assign(fixtures, real);
    } catch {
      /* fall back to the built-in sample data */
    }
  }
  w.__TAURI_INTERNALS__ = {
    invoke: async (cmd: string, args?: Record<string, unknown>) => {
      await new Promise((r) => setTimeout(r, 60));
      const scan = fixtures.clean_scan as { target: { id: string } }[];
      const custom = { target: { id: "custom-folders", group: "junk", label: "Your folders", detail: "", opt_in: true, needs_admin: false }, items: 412, bytes: 3_221_225_472 };
      if (cmd === "clean_targets") return [...scan.map((x) => x.target), custom.target];
      if (cmd === "clean_measure" && args?.id === "custom-folders") return custom;
      if (cmd === "clean_measure") {
        // The temp folder is the slow one on real machines; keep it slow here too.
        if (args?.id === "user-temp" && !["real", "sample"].includes(new URLSearchParams(location.search).get("mock") ?? "")) await new Promise((r) => setTimeout(r, 60_000));
        return scan.find((x) => x.target.id === args?.id);
      }
      if (cmd in fixtures) return fixtures[cmd];
      if (cmd === "uninstall_plan") return { command: "\"C:\\Program Files\\x\\unins000.exe\"", quiet_supported: true };
      return null;
    },
    transformCallback: () => 0,
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
  };
}
