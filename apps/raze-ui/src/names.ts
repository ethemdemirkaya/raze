/** Human-readable names for startup entries and tasks.
 *  `\BraveSoftwareUpdateTaskMachineCore{34013F4C-...}` -> `Brave Software Update Task Machine Core` */
export function displayName(raw: string): string {
  let s = raw.replace(/^\\+/, "");
  // Keep only the last segment of a task path: `\Vendor\Updater` -> `Updater`.
  s = s.split("\\").filter(Boolean).pop() ?? s;
  // Drop GUIDs and SIDs that tasks append for uniqueness.
  s = s.replace(/\{?[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\}?/gi, "");
  s = s.replace(/-?S-1-5-21-[\d-]+/g, "");
  // Split CamelCase only for single unbroken words.
  if (!s.includes(" ")) s = s.replace(/([a-z])([A-Z])/g, "$1 $2").replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2");
  s = s.replace(/[_]+/g, " ").replace(/\s{2,}/g, " ").trim();
  return s || raw;
}
