// Whether what has the keyboard can be seen. A heading that stays in place while its table scrolls,
// say, may lie over a link in one of the rows.

import type { Page } from "@playwright/test";
import type { Finding } from "./layout";

/** Moves the focus through the page backwards and looks each time. It leaves the focus elsewhere. */
export async function lookForHiddenFocus(page: Page, most: number): Promise<Finding[]> {
  // The app shows whole what is reached by key. This one does nothing else.
  await page.keyboard.press("Shift");
  return page.evaluate(async (most) => {
    const found: Finding[] = [];
    interface Finding {
      rule: string;
      where: string;
      words: string;
    }
    const within =
      [...document.querySelectorAll("[role=alertdialog], [role=dialog]")].at(-1) ?? document;
    const able = "a[href], button, input, select, textarea, summary, [tabindex]";
    const all = [...within.querySelectorAll<HTMLElement>(able)].filter(
      (element) =>
        element.tabIndex >= 0 &&
        !element.matches(":disabled") &&
        element.checkVisibility({ visibilityProperty: true, opacityProperty: true }) &&
        element.getBoundingClientRect().width > 1,
    );
    // The first and the last of a long list, and some between.
    const step = Math.max(1, Math.ceil(all.length / most));
    const chosen = all.filter((_, at) => at % step === 0 || at < 12 || at > all.length - 12);

    /** Some points of it, each with whether it shows there and what else does. */
    const look = (element: HTMLElement) => {
      const boxes = [...element.getClientRects()].filter((box) => box.width > 1 && box.height > 1);
      const middle = (box: { left: number; right: number; top: number; bottom: number }) => [
        (box.left + box.right) / 2,
        (box.top + box.bottom) / 2,
      ];
      const inset = 3;
      const [box] = boxes;
      // The words of a link may go on in the next line, each part in a box of its own.
      const points =
        box && boxes.length === 1
          ? [
              middle(box),
              [box.left + inset, box.top + inset],
              [box.right - inset, box.top + inset],
              [box.left + inset, box.bottom - inset],
              [box.right - inset, box.bottom - inset],
            ]
          : boxes.map(middle);
      // One taller or wider than what it scrolls in cannot be seen whole: some of it has to be.
      const isLarge =
        box !== undefined && (box.height > innerHeight / 3 || box.width > innerWidth / 2);
      if (isLarge) {
        points.push(
          middle({
            left: Math.max(box.left, 0),
            right: Math.min(box.right, innerWidth),
            top: Math.max(box.top, 0),
            bottom: Math.min(box.bottom, innerHeight),
          }),
        );
      }
      const seen = points.map(([x = 0, y = 0]) => {
        const top = document.elementFromPoint(x, y);
        return { top, isSeen: top !== null && (element.contains(top) || top.contains(element)) };
      });
      const isHidden = isLarge ? !seen.some((one) => one.isSeen) : !seen.every((one) => one.isSeen);
      return { isHidden, covering: seen.find((one) => !one.isSeen)?.top ?? null };
    };
    const drawn = () =>
      new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));

    for (const element of [...chosen].reverse()) {
      element.focus();
      if (document.activeElement !== element) {
        continue;
      }
      let seen = look(element);
      if (seen.isHidden) {
        // A page may move once more by itself.
        await drawn();
        seen = look(element);
      }
      if (seen.isHidden && document.activeElement === element) {
        const nameOf = (one: Element) =>
          `${one.localName}${[...one.classList].map((name) => `.${name}`).join("")}`;
        const words = element.getAttribute("aria-label") ?? element.textContent ?? "";
        found.push({
          rule: "focus out of sight",
          where: nameOf(element),
          words: `${words.replace(/\s+/g, " ").trim().slice(0, 60)}, under ${seen.covering ? nameOf(seen.covering) : "the edge"}`,
        });
      }
    }
    return found;
  }, most);
}
