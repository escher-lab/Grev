import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

// Where `grev serve` listens. In development the interface runs in an ordinary browser
// and reaches the engine through this proxy; in the desktop app it calls the engine
// directly and the proxy is never used.
const ENGINE = "http://127.0.0.1:4319";

export default defineConfig({
  plugins: [react()],
  // The desktop shell prints its own progress; do not wipe it.
  clearScreen: false,
  server: {
    port: 5173,
    // The desktop shell is told this exact port, so never drift to another.
    strictPort: true,
    proxy: {
      // changeOrigin rewrites the Host header to the engine's own address. The engine
      // refuses requests addressed to any name that is not local.
      "/api": { target: ENGINE, changeOrigin: true },
    },
  },
  build: {
    target: "es2023",
  },
  test: {
    // The checks in `e2e` are Playwright's, which has a browser for them.
    include: ["src/**/*.test.{ts,tsx}"],
    environment: "jsdom",
    // Wherever they run, tests are in New York, where an evening is already tomorrow in UTC: a
    // day cut from a time the book keeps, which is in UTC, shows as the wrong one.
    env: { TZ: "America/New_York" },
    setupFiles: ["./src/test/setup.ts"],
    // Tests do without the stylesheets, but for one that asks to read a sheet as text.
    css: { include: [/\.css\?raw$/] },
  },
});
