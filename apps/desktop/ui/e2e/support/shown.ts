// Which drawers, questions and menus there are, by the source, and which of them a page shows, by
// what React drew. A list written by hand could forget one; the source cannot.

import { readdirSync, readFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import type { Page } from "@playwright/test";
import { english, type MessageId } from "../../src/i18n/en";
import { ui } from "./places";

/** What draws something over a page. `Drawer` is the reports' own. */
const FRAMES = ["ModalOverlay", "Popover", "SideDrawer", "ConfirmDialog", "Drawer"];

/**
 * Every drawer, question and menu of the app, as `folder/Component`. A question is told apart by its
 * title as well, since one component may ask several: `business/IssuedDocument: invoice.cancel.title`.
 */
export function everyDrawer(): string[] {
  const found = new Set<string>();
  const files = readdirSync(join(ui, "src"), { recursive: true, encoding: "utf8" });
  for (const file of files.filter((one) => one.endsWith(".tsx") && !one.endsWith(".test.tsx"))) {
    const source = readFileSync(join(ui, "src", file), "utf8");
    for (const drawn of source.matchAll(new RegExp(`<(${FRAMES.join("|")})\\b`, "g"))) {
      const before = source.slice(0, drawn.index);
      const component = [...before.matchAll(/\bfunction ([A-Z]\w*)/g)].at(-1)?.[1] ?? "";
      if (FRAMES.includes(component)) {
        continue;
      }
      const name = `${basename(dirname(file))}/${component}`;
      if (drawn[1] !== "ConfirmDialog") {
        found.add(name);
        continue;
      }
      const title = source.slice(drawn.index).match(/title=\{([\s\S]*?)\}\s*\n\s*body=/)?.[1] ?? "";
      const ids = [...title.matchAll(/"([a-zA-Z]+(?:\.[a-zA-Z]+)+)"/g)].map((one) => one[1]);
      for (const id of ids.length > 0 ? ids : ["a title that is not in the source"]) {
        found.add(`${name}: ${id}`);
      }
    }
  }
  return [...found].sort();
}

/** The components around each drawer, question and menu that the page shows, and their titles. */
export function drawersShown(page: Page): Promise<{ components: string[]; title: string }[]> {
  return page.evaluate(() => {
    interface Fiber {
      type: { name?: string; displayName?: string } | string | null;
      return: Fiber | null;
    }
    const roles = ["dialog", "alertdialog", "menu"].map((role) => `[role=${role}]`).join();
    return [...document.querySelectorAll(roles)].map((element) => {
      const key = Object.keys(element).find((name) => name.startsWith("__reactFiber$")) ?? "";
      const components: string[] = [];
      let fiber = (element as unknown as Record<string, Fiber | undefined>)[key] ?? null;
      for (; fiber; fiber = fiber.return) {
        if (typeof fiber.type === "function") {
          components.push((fiber.type as { name: string }).name);
        }
      }
      return { components, title: element.querySelector("h1, h2")?.textContent ?? "" };
    });
  });
}

/** Whether the page shows the drawer, question or menu that `name` names, as `everyDrawer` does. */
export function isShown(name: string, shown: { components: string[]; title: string }[]): boolean {
  const [where = "", id] = name.split(": ");
  const component = where.split("/").at(-1) ?? "";
  return shown.some(
    (one) =>
      // React names a component that shares its name with another in the same file by a number.
      one.components.some((drawn) => drawn.replace(/\$\d+$/, "") === component) &&
      (id === undefined || asWritten(english[id as MessageId]).test(one.title)),
  );
}

/** Whether a sentence is this message, whatever was filled into it. */
function asWritten(message: string): RegExp {
  const parts = message.split(/\{[^{}]*(?:\{[^{}]*\}[^{}]*)*\}/);
  const plain = parts.map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return new RegExp(`^${plain.join(".*")}$`);
}
