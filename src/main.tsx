import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { OsdToastView } from "./components/OsdToastView";
import { applyCustomColors, applyTheme, loadCustomColors, loadSavedTheme } from "./themes";
import "./index.css";

const viewParam = new URLSearchParams(window.location.search).get("view");
if (viewParam === "overlay") {
  document.documentElement.dataset.overlay = "true";
} else if (viewParam === "osd") {
  document.documentElement.dataset.osd = "true";
}

applyTheme(loadSavedTheme());
applyCustomColors(loadCustomColors());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {viewParam === "osd" ? <OsdToastView /> : <App />}
  </React.StrictMode>
);
