// Everything a page is checked for, in the light and in the dark.

import type { Screen } from "../support/screen";
import { lookWithAxe } from "./axe";
import { lookAtContrast } from "./contrast";
import { lookAtStuckHeadings } from "./headings";
import { lookForHiddenFocus } from "./hidden";
import { type Finding, LAYOUT, lookAtLayout } from "./layout";

/** How many of a page's links, buttons and fields are given the focus, to see whether they show. */
const FOCUSED = 60;

/** Everything that is wrong with what the page shows now, and with what it did to get there. */
export async function lookAtAll(screen: Screen): Promise<Finding[]> {
  const { page } = screen;
  const light = [
    ...(await page.evaluate(lookAtLayout, LAYOUT)),
    ...(await lookWithAxe(page)),
    ...(await lookAtContrast(page)),
  ];
  await page.emulateMedia({ colorScheme: "dark" });
  await screen.settled();
  const dark = [
    ...(await page.evaluate(lookAtLayout, LAYOUT)),
    ...(await lookWithAxe(page, "contrast")),
    ...(await lookAtContrast(page)),
  ].filter((one) => !light.some((other) => isSame(one, other)));
  await page.emulateMedia({ colorScheme: "light" });
  const moved = [
    ...(await lookAtStuckHeadings(page)),
    ...(await lookForHiddenFocus(page, FOCUSED)),
  ];
  await screen.settled();
  const wrong = screen.wrong.map((words) => ({ rule: "an error", where: "the page", words }));
  return [
    ...light,
    ...dark.map((one) => ({ ...one, rule: `${one.rule}, in the dark` })),
    ...moved,
    ...wrong,
  ];
}

function isSame(one: Finding, other: Finding): boolean {
  return one.rule === other.rule && one.where === other.where && one.words === other.words;
}
