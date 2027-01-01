// Before the checks: the interface as it is now, built as the app has it, and the made-up books.

import { rmSync } from "node:fs";
import { build } from "vite";
import { makeBooks } from "./books";
import { books, built, desks, files, made, ui } from "./places";

export default async function prepare(): Promise<void> {
  for (const folder of [books, built, desks, files, `${made}/making`]) {
    rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
  }
  await Promise.all([
    build({
      root: ui,
      logLevel: "error",
      // The same but for its names, which are kept: by them the checks know one drawer from another.
      build: { outDir: built, emptyOutDir: true, minify: false, cssMinify: true },
    }),
    makeBooks(),
  ]);
}
