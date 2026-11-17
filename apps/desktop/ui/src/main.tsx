// Order matters for the styles: the typeface, then the design tokens, then the design
// system's components, then this app's own layout.
import "@fontsource-variable/hanken-grotesk";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/app.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/App";
import { connectEngine } from "./engine";

const root = document.getElementById("root");
if (!root) {
  throw new Error("The page has no #root element to draw the app in.");
}

createRoot(root).render(
  <StrictMode>
    <App engine={connectEngine()} />
  </StrictMode>,
);
