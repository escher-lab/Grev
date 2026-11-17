// Runs before every test file.

import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// The test browser has no window to scroll. The router scrolls to the top when the
// address changes; here that is simply nothing.
window.scrollTo = () => {};

// The test browser lays nothing out, so everything measures nothing. The register draws
// only the rows that fit on screen; give its scrolling region a screenful of height and
// each of its rows the height it has on screen.
Object.defineProperty(HTMLElement.prototype, "clientHeight", {
  configurable: true,
  get(this: HTMLElement) {
    return this.hasAttribute("data-scroll-root") ? 800 : 0;
  },
});
Object.defineProperty(HTMLElement.prototype, "offsetHeight", {
  configurable: true,
  get(this: HTMLElement) {
    return this.hasAttribute("data-index") ? 44 : 0;
  },
});

afterEach(() => {
  cleanup();
  // Each test starts at the app's first screen with no filter chosen.
  window.location.hash = "";
});
