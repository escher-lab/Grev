// What the checks found, each thing once, with the places it was found in. A fault in a part that
// many pages share would otherwise be told a hundred times over.

import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { stripVTControlCharacters } from "node:util";
import type { Reporter, TestCase, TestResult } from "@playwright/test/reporter";
import type { Finding } from "../checks/layout";
import { made } from "./places";

export default class Summary implements Reporter {
  readonly #found = new Map<string, Set<string>>();
  readonly #failed: string[] = [];

  printsToStdio(): boolean {
    return true;
  }

  onTestEnd(test: TestCase, result: TestResult): void {
    const place = `${test.title} (${test.parent.project()?.name})`;
    const findings = result.attachments.find((one) => one.name === "findings");
    for (const one of JSON.parse(findings?.body?.toString() ?? "[]") as Finding[]) {
      const what = `${one.rule}\n    ${one.where}\n    ${one.words}`;
      this.#found.set(what, (this.#found.get(what) ?? new Set()).add(place));
    }
    if (!findings && !["passed", "skipped"].includes(result.status)) {
      const why = stripVTControlCharacters(result.error?.message ?? result.status);
      this.#failed.push(`${place}\n    ${why.slice(0, 1200).replaceAll("\n", "\n    ")}`);
    }
  }

  onEnd(): void {
    const found = [...this.#found].sort(([one], [other]) => one.localeCompare(other));
    const words = [
      ...this.#failed,
      ...found.map(([what, places]) => {
        const some = [...places].slice(0, 4).join("; ");
        return `${what}\n    in ${places.size}: ${some}`;
      }),
    ].join("\n");
    writeFileSync(join(made, "found.txt"), `${words}\n`);
    if (words) {
      console.log(`\nWhat was found, each thing once:\n${words}`);
    }
  }
}
