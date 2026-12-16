import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ConfirmProvider } from "./confirm";
import { I18nProvider } from "./i18n";
import "./styles.css";
import { applyTheme } from "./theme";

// Before the first paint, so a pinned theme never flashes the other one.
applyTheme();
if (import.meta.env.DEV) {
  const th = new URLSearchParams(location.search).get("theme");
  if (th === "light" || th === "dark" || th === "system") applyTheme(th);
}

if (import.meta.env.DEV && new URLSearchParams(location.search).has("mock")) {
  const { installMock } = await import("./mock");
  await installMock();
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <I18nProvider>
      <ConfirmProvider>
        <App />
      </ConfirmProvider>
    </I18nProvider>
  </React.StrictMode>,
);
