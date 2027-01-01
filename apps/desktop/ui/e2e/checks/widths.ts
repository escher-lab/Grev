// The layout in windows of other widths than those that every stop is opened in. It has the least room
// just before the stylesheets make it another one, so that is where it is looked at: at each width they
// name, and in the narrowest window there is.

import type { Screen } from "../support/screen";
import { type Finding, LAYOUT, lookAtLayout } from "./layout";

/** A window is 900 pixels wide at least. That leaves a page this many of its own at 175%. */
const NARROWEST = 514;

/** What is wrong with the layout at those widths, each thing once, and where it was seen. */
export async function lookAtWidths(screen: Screen): Promise<Finding[]> {
  const { page } = screen;
  const usual = page.viewportSize();
  const widths = await page.evaluate(widthsNamed);
  if (!usual || widths.length === 0) {
    throw new Error("The stylesheets name no width at which the layout changes.");
  }
  const seen = new Map<string, { one: Finding; at: number[] }>();
  for (const width of [...widths, NARROWEST]) {
    await page.setViewportSize({ width, height: usual.height });
    await screen.settled();
    let found = await page.evaluate(lookAtLayout, LAYOUT);
    if (found.length > 0) {
      // A chart draws itself anew a moment after its window has changed.
      await page.waitForTimeout(500);
      found = await page.evaluate(lookAtLayout, LAYOUT);
    }
    for (const one of found) {
      const key = JSON.stringify(one);
      const before = seen.get(key) ?? { one, at: [] };
      seen.set(key, { one, at: [...before.at, width] });
    }
  }
  await page.setViewportSize(usual);
  return [...seen.values()].map(({ one, at }) => ({
    ...one,
    words: `${one.words}, ${at.join(", ")} pixels wide`,
  }));
}

/**
 * The widths at which the stylesheets change the layout, widest first: the last one before they do.
 * Runs in the page, so it can use nothing from outside itself.
 */
function widthsNamed(): number[] {
  const widths = new Set<number>();
  const look = (rules: CSSRuleList) => {
    for (const rule of rules) {
      if (rule instanceof CSSMediaRule) {
        const named = rule.conditionText.matchAll(
          /(max-width:|width <=|min-width:|width >=) ?([\d.]+)rem/g,
        );
        for (const [, side, rem] of named) {
          const width = Number(rem) * 16;
          widths.add(side === "max-width:" || side === "width <=" ? width + 1 : width);
        }
      }
      if ("cssRules" in rule) {
        look(rule.cssRules as CSSRuleList);
      }
    }
  };
  for (const sheet of document.styleSheets) {
    look(sheet.cssRules);
  }
  return [...widths].sort((one, other) => other - one);
}
