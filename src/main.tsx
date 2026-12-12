import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyCustomColors, applyTheme, loadCustomColors, loadSavedTheme } from "./themes";
import "./index.css";

applyTheme(loadSavedTheme());
applyCustomColors(loadCustomColors());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
