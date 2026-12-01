import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyPref, readPref } from "./ui/motion";
import { isWeb } from "./transport";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/shell.css";
import "./styles/components.css";
import "./styles/pages.css";
import "./styles/assets.css";
import "./styles/mobile.css";

async function boot() {
  if ("__TAURI_INTERNALS__" in window) document.documentElement.dataset.tauri = "";
  if (isWeb()) document.documentElement.dataset.web = ""; // served by the local web server: flat, no window frame
  applyPref(readPref());
  // In a plain browser (vite dev without Tauri) install a clearly-labelled sample backend so the UI can be previewed.
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    const { installDevMock } = await import("./dev/mockBackend");
    installDevMock();
  }
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}
void boot();
