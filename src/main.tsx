// Copyright © 2026 Mayank Singh. All rights reserved.
import React from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import Overlay from "./windows/Overlay";
import Settings from "./windows/Settings";

const isOverlay = window.location.hash.startsWith("#/overlay");
if (isOverlay) document.documentElement.classList.add("overlay");

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>{isOverlay ? <Overlay /> : <Settings />}</React.StrictMode>
);
