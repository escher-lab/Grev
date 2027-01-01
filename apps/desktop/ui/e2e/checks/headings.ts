// Table headings that stay in view while their rows scroll away under them: no row may show above
// one, and it keeps its line.

import type { Page } from "@playwright/test";
import type { Finding } from "./layout";

/** Scrolls each table that has such a heading by a little and by a lot, and back again. */
export function lookAtStuckHeadings(page: Page): Promise<Finding[]> {
  return page.evaluate(async () => {
    const found: Finding[] = [];
    interface Finding {
      rule: string;
      where: string;
      words: string;
    }
    const drawn = () =>
      new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    const report = (rule: string, table: Element, words: string) => {
      const where = `table${[...table.classList].map((name) => `.${name}`).join("")}`;
      if (!found.some((one) => one.rule === rule && one.where === where)) {
        found.push({ rule, where, words: words.replace(/\s+/g, " ").trim().slice(0, 80) });
      }
    };
    for (const table of document.querySelectorAll("table")) {
      const heads = [...table.querySelectorAll<HTMLElement>("thead, thead tr, thead th")];
      const stuck = heads.find((one) => getComputedStyle(one).position === "sticky");
      if (!stuck || !table.checkVisibility()) {
        continue;
      }
      let region = table.parentElement;
      while (region && getComputedStyle(region).overflowY === "visible") {
        region = region.parentElement;
      }
      if (!region || region.scrollHeight <= region.clientHeight + 1) {
        continue;
      }
      const before = region.scrollTop;
      const edge = region.getBoundingClientRect().top + region.clientTop;
      const start = region.scrollTop + table.getBoundingClientRect().top - edge;
      for (const further of [30, 100.5, 333.25]) {
        region.scrollTop = start + further;
        await drawn();
        const head = stuck.getBoundingClientRect();
        if (head.top > edge + 200 || head.bottom < edge) {
          // The end of the region came first, or the end of the table.
          continue;
        }
        const across = Math.min(head.right, innerWidth) - 20;
        for (let down = edge + 0.5; down < head.top; down += 2) {
          const there = document.elementFromPoint(across, down);
          if (there?.closest("tbody") && table.contains(there)) {
            report("rows above a heading", table, there.closest("tr")?.textContent ?? "");
          }
        }
        // The lines of cells that share them belong to the table, and scroll away with it.
        const cell = stuck.querySelector("th") ?? stuck;
        const lines = getComputedStyle(cell);
        const hasLines = Number.parseFloat(lines.borderBottomWidth) > 0;
        if (hasLines && getComputedStyle(table).borderCollapse === "collapse") {
          report("a heading without its line", table, stuck.textContent ?? "");
        }
      }
      region.scrollTop = before;
      await drawn();
    }
    return found;
  });
}
