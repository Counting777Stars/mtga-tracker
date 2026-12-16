import React from "react";
import ReactDOM from "react-dom/client";
import "@/i18n";
import "@/styles/globals.css";
import { DashboardApp } from "@/windows/DashboardApp";
import { OverlayApp } from "@/windows/OverlayApp";

const params = new URLSearchParams(window.location.search);
const isOverlay = params.get("window") === "overlay";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {isOverlay ? <OverlayApp /> : <DashboardApp />}
  </React.StrictMode>
);
