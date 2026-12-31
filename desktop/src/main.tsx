import React from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { native } from "./bridge";
import { RunningSettings } from "./InstalledSettings";
import { App } from "./App";
import designs from "../designs.json";
import roles from "../brand.json";
import declared from "../defaults.json";

// The builder has the ROM-in-a-Box colours, from the default palette,
// whichever palette the author picks for a game.
const brand = designs.palettes.find((entry) => entry.id === declared.palette);
for (const [name, value] of Object.entries({ ...brand, ...brand?.tokens })) {
  if (typeof value === "string" && value.startsWith("#"))
    document.documentElement.style.setProperty(`--brand-${name}`, value);
}
// The native launcher uses the same roles, including the fixed paper colour.
for (const [role, source] of Object.entries(roles)) {
  const value = source.startsWith("#") ? source : `var(--brand-${source})`;
  document.documentElement.style.setProperty(`--${role}`, value);
}
createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {native && getCurrentWindow().label.startsWith("editor-") ? (
      <RunningSettings />
    ) : (
      <App />
    )}
  </React.StrictMode>,
);
