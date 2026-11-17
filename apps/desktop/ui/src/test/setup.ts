// Runs before every test file.

import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// The test browser has no window to scroll. The router scrolls to the top when the
// address changes; here that is simply nothing.
window.scrollTo = () => {};

afterEach(() => {
  cleanup();
  // Each test starts at the app's first screen with no filter chosen.
  window.location.hash = "";
});
