// What the app's own stylesheets do to words. The other tests do without them.

import { expect, onTestFinished } from "vitest";
import app from "../styles/app.css?raw";
import base from "../styles/base.css?raw";
import tokens from "../styles/tokens.css?raw";

/** Lays the app's own stylesheets on the page, for a test that asks what is cut off. They are
 * taken away when the test ends. */
export function loadStylesheets() {
  const sheet = document.createElement("style");
  sheet.textContent = [tokens, base, app].join("\n");
  document.head.append(sheet);
  onTestFinished(() => sheet.remove());
}

/** The headings of a table's columns that have no width of their own, and so take what the others
 * leave. More than one of them would move as rows came into view and went. */
export function columnsWithoutWidth(table: Element | null) {
  return [...(table?.querySelectorAll("thead th") ?? [])]
    .filter((heading) => getComputedStyle(heading).inlineSize === "auto")
    .map((heading) => heading.textContent);
}

/** Fails unless every one of a cell's words may wrap, rather than being kept to one line or cut
 * off at its edge. */
export function expectWraps(cell: Element | null | undefined) {
  if (!cell) {
    throw new Error("There is no such cell.");
  }
  // The elements that hold words themselves, rather than inside another.
  const holders = [cell, ...cell.querySelectorAll("*")].filter((element) =>
    [...element.childNodes].some(
      (node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim(),
    ),
  );
  expect(holders).not.toHaveLength(0);
  for (const words of holders) {
    expect(getComputedStyle(words).whiteSpace).toBe("normal");
    for (
      let around: Element | null = words;
      around && cell.contains(around);
      around = around.parentElement
    ) {
      expect(getComputedStyle(around).textOverflow).not.toBe("ellipsis");
    }
  }
}
