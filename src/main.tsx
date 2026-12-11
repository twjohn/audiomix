import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { applyTheme, loadSavedTheme } from "./themes";
import "./index.css";

applyTheme(loadSavedTheme());

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
