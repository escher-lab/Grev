// The checks of the interface in a browser: every page and drawer, and six journeys by keyboard
// alone. They drive the Edge that Windows has, without a window and with a profile of its own.
// CONTRIBUTING.md says how to run them.

import { join } from "node:path";
import { defineConfig } from "@playwright/test";
import { made } from "./e2e/support/places";

/**
 * A window of this size, with everything in it at `size`. The app's own text size enlarges the page
 * as a browser's zoom does, which leaves it fewer pixels, each of them larger.
 */
const look = (width: number, height: number, size = 1) => ({
  viewport: { width: Math.round(width / size), height: Math.round(height / size) },
  deviceScaleFactor: size,
});
const SCREENS = "screens.spec.ts";
/** The largest text there is, which is looked at only where it is asked for. */
const LARGEST = [
  { name: "1280 at 175%", testMatch: SCREENS, use: look(1280, 800, 1.75) },
  { name: "900 at 175%", testMatch: SCREENS, use: look(900, 600, 1.75) },
];

export default defineConfig({
  testDir: "./e2e",
  outputDir: join(made, "results"),
  globalSetup: "./e2e/support/prepare.ts",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  // Each takes seconds. But a disk may stand still for a whole minute, which is no fault of the app's.
  timeout: 120_000,
  expect: { timeout: 10_000 },
  reporter: [["dot"], ["./e2e/support/summary.ts"]],
  use: {
    channel: "msedge",
    // Scroll bars take their room, as they do in the app.
    launchOptions: { ignoreDefaultArgs: ["--hide-scrollbars"] },
    locale: "en-US",
    reducedMotion: "reduce",
    actionTimeout: 10_000,
    screenshot: "only-on-failure",
    // A trace shows each step of a check that failed, but keeping them makes every check slower.
    trace: process.env.TRACES ? "retain-on-failure" : "off",
  },
  projects: [
    { name: "1280", testMatch: SCREENS, use: look(1280, 800) },
    { name: "1280 at 150%", testMatch: SCREENS, use: look(1280, 800, 1.5) },
    { name: "900", testMatch: SCREENS, use: look(900, 600) },
    { name: "900 at 150%", testMatch: SCREENS, use: look(900, 600, 1.5) },
    ...(process.env.LARGEST ? LARGEST : []),
    { name: "others", testIgnore: SCREENS, use: look(1280, 800) },
  ],
});
