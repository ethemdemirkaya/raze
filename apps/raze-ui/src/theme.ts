export type Theme = "system" | "light" | "dark";

/** Apply the saved theme to <html>. "system" removes the pin so the OS setting decides. */
export function applyTheme(theme: Theme = (localStorage.getItem("raze.theme") as Theme) || "system") {
  if (theme === "system") document.documentElement.removeAttribute("data-theme");
  else document.documentElement.setAttribute("data-theme", theme);
}

export function setTheme(theme: Theme) {
  localStorage.setItem("raze.theme", theme);
  applyTheme(theme);
}

export function currentTheme(): Theme {
  return (localStorage.getItem("raze.theme") as Theme) || "system";
}
