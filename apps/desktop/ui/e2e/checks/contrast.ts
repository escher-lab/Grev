// Whether every word stands out enough from what is behind it: 7:1, or 4.5:1 where it is large. axe
// checks this as well, but passes over the words it is not sure of: those in charts, those that stand
// in an empty field, those over a pattern, and those scrolled out of view.

import type { Page } from "@playwright/test";
import type { Finding } from "./layout";

export function lookAtContrast(page: Page): Promise<Finding[]> {
  return page.evaluate(() => {
    type Colour = [red: number, green: number, blue: number, opacity: number];
    interface Finding {
      rule: string;
      where: string;
      words: string;
    }
    const pen = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
    if (!pen) {
      throw new Error("There is nothing to read colours with.");
    }
    const read = new Map<string, Colour>();
    const colourOf = (css: string): Colour => {
      let colour = read.get(css);
      if (!colour) {
        pen.clearRect(0, 0, 1, 1);
        pen.fillStyle = css;
        pen.fillRect(0, 0, 1, 1);
        const [red = 0, green = 0, blue = 0, opacity = 0] = pen.getImageData(0, 0, 1, 1).data;
        colour = [red, green, blue, opacity / 255];
        read.set(css, colour);
      }
      return colour;
    };
    /** What is seen where `front` lies over `back`, which lets nothing through. */
    const over = (back: Colour, front: Colour, share = 1): Colour => {
      const [red, green, blue, opacity] = front;
      const part = opacity * share;
      const mix = (one: number, other: number) => one * (1 - part) + other * part;
      return [mix(back[0], red), mix(back[1], green), mix(back[2], blue), 1];
    };
    const lightness = ([red, green, blue]: Colour) => {
      const [r, g, b] = [red, green, blue].map((part) => {
        const share = part / 255;
        return share <= 0.04045 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
      }) as [number, number, number];
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const contrast = (one: Colour, other: Colour) => {
      const [light, dark] = [lightness(one), lightness(other)].sort((a, b) => b - a) as [
        number,
        number,
      ];
      return (light + 0.05) / (dark + 0.05);
    };

    /** What is behind an element's words, and the layers that are seen through, from the back. */
    interface Behind {
      colour: Colour;
      seenThrough: { opacity: number; behind: Colour }[];
    }
    const known = new Map<Element, Behind>();
    const behind = (element: Element): Behind => {
      const before = known.get(element);
      if (before) {
        return before;
      }
      const outside = element.parentElement
        ? behind(element.parentElement)
        : { colour: [255, 255, 255, 1] as Colour, seenThrough: [] };
      let { colour, seenThrough } = outside;
      if (element instanceof HTMLElement) {
        const style = getComputedStyle(element);
        const opacity = Number(style.opacity);
        if (opacity < 1) {
          seenThrough = [...seenThrough, { opacity, behind: colour }];
        }
        colour = over(colour, colourOf(style.backgroundColor));
        // The pattern of a page with nothing on it yet is drawn in lines. A word may stand on one.
        if (element.classList.contains("pattern-blocks")) {
          const lines = getComputedStyle(element, "::before");
          colour = over(colour, colourOf(lines.backgroundColor), Number(lines.opacity));
        }
      }
      const found = { colour, seenThrough };
      known.set(element, found);
      return found;
    };

    const found: Finding[] = [];
    const look = (element: Element, words: string, css: string, back: Behind) => {
      const style = getComputedStyle(element);
      let below = back.colour;
      let word = over(below, colourOf(css));
      for (const layer of [...back.seenThrough].reverse()) {
        word = over(layer.behind, word, layer.opacity);
        below = over(layer.behind, below, layer.opacity);
      }
      const size = Number.parseFloat(style.fontSize);
      const isLarge = size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700);
      const ratio = contrast(word, below);
      if (ratio < (isLarge ? 4.5 : 7)) {
        const nameOf = (one: Element | null) =>
          one ? `${one.localName}${[...one.classList].map((name) => `.${name}`).join("")}` : "";
        found.push({
          rule: "too little contrast",
          where: `${nameOf(element.parentElement)} > ${nameOf(element)}`,
          words: `${words.replace(/\s+/g, " ").trim().slice(0, 60)}: ${ratio.toFixed(2)}`,
        });
      }
    };

    /** Whether it is there to be read. What cannot be used at the moment may be faint. */
    const isRead = (element: Element) =>
      element.checkVisibility({ opacityProperty: true, visibilityProperty: true }) &&
      !element.closest(":disabled, [aria-disabled=true], option, script, style, title, desc") &&
      !element.closest("label")?.control?.matches(":disabled");
    const onlyHeard = (element: Element) => {
      for (let at: Element | null = element; at; at = at.parentElement) {
        if (getComputedStyle(at).clipPath.startsWith("inset(50%")) {
          return true;
        }
      }
      return false;
    };

    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const element = node.parentElement;
      const words = node.textContent ?? "";
      if (!element || !words.trim() || !isRead(element) || onlyHeard(element)) {
        continue;
      }
      if (!(element instanceof SVGElement)) {
        look(element, words, getComputedStyle(element).color, behind(element));
        continue;
      }
      // A word in a chart stands on the shapes that were drawn before it.
      const back = { ...behind(element) };
      const box = element.getBoundingClientRect();
      const centre = new DOMPoint((box.left + box.right) / 2, (box.top + box.bottom) / 2);
      const shapes = element
        .closest("svg")
        ?.querySelectorAll<SVGGeometryElement>("rect, path, circle, ellipse, polygon");
      for (const shape of shapes ?? []) {
        const isBefore = shape.compareDocumentPosition(element) & Node.DOCUMENT_POSITION_FOLLOWING;
        const matrix = shape.getScreenCTM()?.inverse();
        const { fill, fillOpacity } = getComputedStyle(shape);
        if (isBefore && matrix && fill !== "none") {
          if (shape.isPointInFill(centre.matrixTransform(matrix))) {
            back.colour = over(back.colour, colourOf(fill), Number(fillOpacity));
          }
        }
      }
      look(element, words, getComputedStyle(element).fill, back);
    }

    // What is in a field, and what stands in one that is empty.
    for (const field of document.querySelectorAll<
      HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement
    >("input, textarea, select")) {
      const isDrawnOtherwise = field.matches("[type=checkbox], [type=radio], [type=file]");
      if (isDrawnOtherwise || !isRead(field) || onlyHeard(field)) {
        continue;
      }
      if (field.value) {
        look(field, field.value, getComputedStyle(field).color, behind(field));
      } else if (!(field instanceof HTMLSelectElement) && field.placeholder) {
        const { color } = getComputedStyle(field, "::placeholder");
        look(field, field.placeholder, color, behind(field));
      }
    }
    return found;
  });
}
