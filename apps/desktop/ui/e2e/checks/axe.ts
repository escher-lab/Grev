// What axe finds wrong with a page: contrast, names and labels, roles, and the order of headings.

import { AxeBuilder } from "@axe-core/playwright";
import type { Page } from "@playwright/test";
import type { Finding } from "./layout";

/** The rules of WCAG 2.2 at every level, and what axe's authors advise besides. */
const TAGS = ["wcag2a", "wcag2aa", "wcag2aaa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"];

/** axe leaves these off unless they are asked for by name. The first is contrast of 7:1. */
export const ASKED_BY_NAME = [
  "color-contrast-enhanced",
  "identical-links-same-purpose",
  "target-size",
];

const CONTRAST = ["color-contrast", "color-contrast-enhanced"];

/**
 * Every address of the app begins with `#`, by which axe takes links between its pages for ones that
 * skip to a part of this one.
 */
const OFF = ["skip-link"];

/**
 * Runs every rule, or those about contrast alone, where only the colours have changed. What axe cannot
 * decide about contrast, it leaves out: `lookAtContrast` works that out for every word.
 */
export async function lookWithAxe(
  page: Page,
  what: "everything" | "contrast" = "everything",
): Promise<Finding[]> {
  const builder = new AxeBuilder({ page }).setLegacyMode(true);
  if (what === "contrast") {
    builder.withRules(CONTRAST);
  } else {
    const rules = [
      ...ASKED_BY_NAME.map((rule) => [rule, { enabled: true }]),
      ...OFF.map((rule) => [rule, { enabled: false }]),
    ];
    builder.options({ rules: Object.fromEntries(rules) }).withTags(TAGS);
  }
  const { violations } = await builder.analyze();
  for (const one of violations.filter((one) => one.id === "label-content-name-mismatch")) {
    const isTold = await Promise.all(one.nodes.map((node) => isDescribedWithin(page, node.target)));
    one.nodes = one.nodes.filter((_, at) => !isTold[at]);
  }
  return violations.flatMap((one) =>
    one.nodes.map((node) => ({
      rule: `axe: ${one.id}`,
      where: node.target.flat().join(" "),
      words: (node.failureSummary ?? one.help)
        .replace(/\s+/g, " ")
        .replace(/^Fix (any|all) of the following: /, ""),
    })),
  );
}

/**
 * Whether some of an element's own words are its description, such as the second line of an entry in a
 * menu. A screen reader reads them out after the name, but axe misses them in the name.
 */
function isDescribedWithin(page: Page, target: unknown[]): Promise<boolean> {
  return page
    .locator(target.flat().join(" "))
    .first()
    .evaluate((element) =>
      (element.getAttribute("aria-describedby") ?? "")
        .split(/\s+/)
        .some((id) => id !== "" && element.querySelector(`#${CSS.escape(id)}`) !== null),
    );
}
