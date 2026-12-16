import { invoke } from "@tauri-apps/api/core";

export type Depth = "safe" | "moderate" | "advanced";
export type Arch = "x64" | "x86" | "arm64" | "any";

export type Source =
  | { kind: "registry"; hive: string; view: Arch; key: string }
  | { kind: "winget"; id: string }
  | { kind: "chocolatey"; id: string }
  | { kind: "scoop"; bucket: string }
  | { kind: "msix"; package_full_name: string };

export interface InstalledApp {
  id: string;
  name: string;
  version: string | null;
  publisher: string | null;
  install_date: string | null;
  install_location: string | null;
  uninstall_command: string | null;
  quiet_uninstall_command: string | null;
  size_bytes: number | null;
  arch: Arch;
  source: Source;
  icon_path: string | null;
  system_component: boolean;
  user_scope: string | null;
  managed_by?: Source | null;
}

export type TraceKind =
  | "file" | "folder" | "registry_key" | "registry_value" | "service"
  | "scheduled_task" | "startup" | "shortcut" | "firewall";

export interface Leftover {
  kind: TraceKind;
  path: string;
  value: string | null;
  size_bytes: number;
  confidence: number;
  reasons: string[];
  selected: boolean;
}

export interface ReportItem {
  kind: TraceKind;
  path: string;
  value?: string;
  size_bytes: number;
  confidence: number;
  action: "remove" | "keep" | "skip";
  reasons: string[];
  outcome?: string;
}

export interface Report {
  schema: string;
  operation: string;
  target?: string;
  dry_run: boolean;
  depth?: string;
  totals: { items: number; to_remove: number; bytes_to_remove: number; removed: number; failed: number };
  items: ReportItem[];
  notes?: string[];
}

export interface Operation {
  id: number;
  kind: string;
  app_id: string | null;
  app_name: string | null;
  started_at: string;
  finished_at: string | null;
  status: string;
  dry_run: boolean;
  bytes_reclaimed: number;
  items_removed: number;
  backup_dir: string | null;
}

export interface SpaceStats {
  lifetime_bytes: number;
  operations: number;
  items_removed: number;
  by_app: [string, number][];
  by_month: [string, number][];
}

export interface CleanTarget {
  id: string;
  group: "junk" | "browser" | "privacy";
  label: string;
  detail: string;
  opt_in: boolean;
  needs_admin: boolean;
}

export interface TargetSummary { target: CleanTarget; items: number; bytes: number }

export type StartupLocation =
  | "run_key_machine" | "run_key_user" | "run_once" | "startup_folder"
  | "scheduled_task_logon" | "scheduled_task_boot" | "service";

export interface StartupEntry {
  name: string;
  location: StartupLocation;
  source: string;
  command: string;
  image: string | null;
  image_size: number | null;
  publisher: string | null;
  enabled: boolean;
}

export interface Autorun {
  entry: StartupEntry;
  impact: { est_ms: number; level: "none" | "low" | "medium" | "high"; factors: string[] };
}

export interface TraceSummary {
  id: number;
  app_id: string | null;
  label: string;
  command: string | null;
  started_at: string;
  finished_at: string | null;
  changes: number;
}

export interface Change {
  domain: "file" | "folder" | "registry_key" | "registry_value" | "service" | "task";
  kind: "added" | "removed" | "modified";
  path: string;
  value: string | null;
}

export interface Settings {
  default_depth: Depth;
  backup_retention_days: number;
  restore_points: boolean;
  quiet_uninstall: boolean;
  scan_all_users: boolean;
  custom_clean_folders: string[];
  custom_clean_age_days: number;
  clean_schedule: "off" | "daily" | "weekly";
  clean_schedule_targets: string[];
}

export interface BrowserExtension {
  browser: string;
  process: string;
  profile: string;
  profile_dir: string;
  id: string;
  name: string;
  version: string;
  description: string;
  permissions: number;
  path: string;
  enabled: boolean;
}

export interface InstallLog { schema: string; app_name: string; publisher?: string; version?: string; created: string; items: unknown[] }
export interface LiveBatch { total: number; events: [string, string][] }

export interface Drive { root: string; label: string; total: number; free: number }

export interface Backup { operation_id: number; label: string; entries: number; bytes: number; undone: boolean }
export interface Env { elevated: boolean; portable: boolean; data_dir: string; version: string }
export interface UninstallOutcome { command: string; exit_code: number | null; entry_removed: boolean; elapsed_ms: number }
export interface DuplicateGroup { sha256: string; size: number; keep: string; duplicates: string[] }

export type ShredMethod = "zero" | "random" | "dod3" | "dod7" | "gutmann";
export type Disposal = { kind: "backup" } | { kind: "delete" } | { kind: "shred"; method: ShredMethod };

export const api = {
  environment: () => invoke<Env>("environment"),
  relaunchElevated: () => invoke<void>("relaunch_elevated"),
  listApps: (includePackages = true, includeSystem = false) =>
    invoke<InstalledApp[]>("list_apps", { includePackages, includeSystem }),
  restorePointStart: (description: string) => invoke<void>("restore_point_start", { description }),
  reveal: (kind: string, path: string) => invoke<void>("reveal", { kind, path }),
  drives: () => invoke<Drive[]>("drives"),
  settingsGet: () => invoke<Settings>("settings_get"),
  settingsSet: (settings: Settings) => invoke<void>("settings_set", { settings }),
  purgeAllBackups: () => invoke<number>("purge_all_backups"),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  extensionsList: () => invoke<BrowserExtension[]>("extensions_list"),
  extensionRemove: (ext: BrowserExtension) => invoke<number>("extension_remove", { ext }),
  huntWindow: () => invoke<[string | null, InstalledApp | null]>("hunt_window"),
  libraryList: () => invoke<InstallLog[]>("library_list"),
  libraryImport: (path: string) => invoke<string>("library_import", { path }),
  libraryRemove: (appName: string) => invoke<void>("library_remove", { appName }),
  traceExport: (traceId: number, appName: string, path: string) => invoke<void>("trace_export", { traceId, appName, path }),
  exportApps: (path: string) => invoke<void>("export_apps", { path }),
  appIcons: () => invoke<Record<string, string>>("app_icons"),
  scanLeftovers: (id: string, depth: Depth, allUsers = false) =>
    invoke<Leftover[]>("scan_leftovers", { id, depth, allUsers }),
  /** Running programs outside the Windows folder (tray and background apps too), with their owner app. */
  runningApps: () => invoke<{ exe: string; name: string; processes: number; owner: InstalledApp | null }[]>("running_apps"),
  orphansScan: (title: string) => invoke<[InstalledApp, Leftover[]]>("orphans_scan", { title }),
  scanForced: (name: string, folder: string, publisher: string, depth: Depth) =>
    invoke<[InstalledApp, Leftover[]]>("scan_forced", { name, folder, publisher, depth }),
  uninstallPlan: (id: string) => invoke<{ command: string | null; quiet_supported: boolean }>("uninstall_plan", { id }),
  runUninstaller: (id: string, quiet: boolean) => invoke<UninstallOutcome>("run_uninstaller", { id, quiet }),
  removeLeftovers: (app: InstalledApp, items: Leftover[], depth: Depth, dryRun: boolean, disposal: Disposal, kind?: string) =>
    invoke<{ operation_id: number; report: Report; restore_point: string | null }>("remove_leftovers", {
      app, items, depth, dryRun, disposal, kind,
    }),
  hunt: (path: string) => invoke<InstalledApp | null>("hunt", { path }),
  cleanScan: () => invoke<TargetSummary[]>("clean_scan"),
  cleanTargets: () => invoke<CleanTarget[]>("clean_targets"),
  cleanMeasure: (id: string) => invoke<TargetSummary>("clean_measure", { id }),
  /** Rejects with the first folder that is not safe to empty. */
  cleanFoldersSet: (folders: string[], ageDays: number) => invoke<void>("clean_folders_set", { folders, ageDays }),
  cleanScheduleSet: (every: Settings["clean_schedule"], targets: string[]) => invoke<void>("clean_schedule_set", { every, targets }),
  cleanRun: (ids: string[]) => invoke<{ operation_id: number; removed: number; bytes: number; failed: number }>("clean_run", { ids }),
  wipeFreeSpace: (volume: string) => invoke<string>("wipe_free_space", { volume }),
  startupList: () => invoke<Autorun[]>("startup_list"),
  startupSet: (entry: StartupEntry, enabled: boolean) => invoke<void>("startup_set", { entry, enabled }),
  /** Deletes with a backup; resolves to the operation id for undo. */
  startupDelete: (entry: StartupEntry) => invoke<number>("startup_delete", { entry }),
  startupDelay: (entry: StartupEntry, seconds: number) => invoke<string>("startup_delay", { entry, seconds }),
  startupAdd: (name: string, program: string, args: string) => invoke<void>("startup_add", { name, program, args }),
  operations: (limit = 200) => invoke<Operation[]>("operations", { limit }),
  operationReport: (id: number) => invoke<Report | null>("operation_report", { id }),
  exportReport: (id: number, path: string) => invoke<void>("export_report", { id, path }),
  spaceStats: () => invoke<SpaceStats>("space_stats"),
  backups: () => invoke<Backup[]>("backups"),
  undo: (id: number) => invoke<[number, string[]]>("undo", { id }),
  purgeBackup: (id: number) => invoke<void>("purge_backup", { id }),
  traceBegin: (label: string, installer?: string) => invoke<number>("trace_begin", { label, installer }),
  traceFinish: () => invoke<[number, Change[], string | null]>("trace_finish"),
  tracePending: () => invoke<number | null>("trace_pending"),
  traces: () => invoke<TraceSummary[]>("traces"),
  rollbackItems: (traceId: number, toSeq?: number) => invoke<Leftover[]>("rollback_items", { traceId, toSeq }),
  shredPaths: (paths: string[], method: ShredMethod) => invoke<number>("shred_paths", { paths, method }),
  findDuplicates: (dirs: string[]) => invoke<DuplicateGroup[]>("find_duplicates", { dirs }),
};

export function bytes(n: number | null | undefined): string {
  if (n == null) return "";
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = n / 1024;
  let u = 0;
  while (v >= 1024 && u < units.length - 1) {
    v /= 1024;
    u++;
  }
  return `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} ${units[u]}`;
}

export function sourceLabel(s: Source): string {
  return { registry: "Win32", winget: "WinGet", chocolatey: "Chocolatey", scoop: "Scoop", msix: "Store" }[s.kind];
}

export const KIND_LABEL: Record<TraceKind, string> = {
  file: "File",
  folder: "Folder",
  registry_key: "Registry key",
  registry_value: "Registry value",
  service: "Service",
  scheduled_task: "Scheduled task",
  startup: "Startup entry",
  shortcut: "Shortcut",
  firewall: "Firewall rule",
};

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
