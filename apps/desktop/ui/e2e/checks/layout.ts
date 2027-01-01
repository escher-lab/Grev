// What is wrong with how a page is laid out, as its reader would see it: words cut short or running
// out of their box, words over words, words squeezed into a narrow column, a word broken in two, fields
// too narrow for what is in them, controls out of line with each other, icons out of line with their
// words or parted from them, and pages that scroll sideways. It looks at what the browser drew, and
// knows of the app only the names of a few classes.

/** One thing that is wrong, where it is, and the words it is about. */
export interface Finding {
  rule: string;
  where: string;
  words: string;
}

/**
 * Tables wider than the window scroll sideways in a region of their own, which the keyboard reaches.
 * Nothing else may: not a page, nor a drawer, nor a list.
 */
export const MAY_SCROLL_SIDEWAYS = [
  ".table-scroll",
  ".table-scroll-narrow",
  ".register-scroll",
  ".rows-in-view",
  ".report-scroll",
];

/** Nothing that is pressed is less tall than this, in pixels. */
const LEAST_TO_PRESS = 44;

/**
 * A field that words are typed in may hold more of them than it shows, but always shows about ten
 * letters: this many times the height of its type. Figures, dates and choices show whole.
 */
const LEAST_FOR_WORDS = 5.5;

/** Controls no further apart than this, in pixels, stand side by side. Those of one strip always do. */
const BESIDE = 48;

/** The words an icon belongs to begin no further from it than this, in pixels. */
const BY_AN_ICON = 24;

/** An icon this much higher or lower than its words, in pixels, is out of line with them. */
const ICON_OFF = 6;

/** Words on this many lines or more, with fewer letters to a line than this, are squeezed. */
const SQUEEZED = { lines: 4, letters: 8 };

/** A word of no more letters than this has room on a line of its own. */
const LONGEST_WORD = 16;

/** What `lookAtLayout` goes by. */
export const LAYOUT = {
  mayScrollSideways: MAY_SCROLL_SIDEWAYS,
  leastToPress: LEAST_TO_PRESS,
  leastForWords: LEAST_FOR_WORDS,
  beside: BESIDE,
  byAnIcon: BY_AN_ICON,
  iconOff: ICON_OFF,
  squeezed: SQUEEZED,
  longestWord: LONGEST_WORD,
};

/** Runs in the page, so it can use nothing from outside itself. */
export function lookAtLayout(by: typeof LAYOUT): Finding[] {
  const {
    mayScrollSideways,
    leastToPress,
    leastForWords,
    beside,
    byAnIcon,
    iconOff,
    squeezed,
    longestWord,
  } = by;
  const found: Finding[] = [];
  const styles = new Map<Element, CSSStyleDeclaration>();
  const styleOf = (element: Element) => {
    let style = styles.get(element);
    if (!style) {
      style = getComputedStyle(element);
      styles.set(element, style);
    }
    return style;
  };
  const nameOf = (element: Element) => {
    const names: string[] = [];
    for (let at: Element | null = element; at && names.length < 4; at = at.parentElement) {
      const classes = [...at.classList].slice(0, 3).map((name) => `.${name}`);
      names.unshift(
        `${at.localName}${at.id && !/[:«_]/.test(at.id) ? `#${at.id}` : ""}${classes.join("")}`,
      );
      if (at.localName === "main" || at.getAttribute("role") === "dialog") {
        break;
      }
    }
    return names.join(" > ");
  };
  const short = (words: string) => {
    const one = words.replace(/\s+/g, " ").trim();
    return one.length > 90 ? `${one.slice(0, 90)}…` : one;
  };
  const report = (rule: string, element: Element, words: string) => {
    const where = nameOf(element);
    if (
      !found.some((one) => one.rule === rule && one.where === where && one.words === short(words))
    ) {
      found.push({ rule, where, words: short(words) });
    }
  };

  /** Words that are there only for those who listen to a page. */
  const onlyHeard = (element: Element) => {
    for (let at: Element | null = element; at; at = at.parentElement) {
      if (styleOf(at).clipPath.startsWith("inset(50%")) {
        return true;
      }
    }
    return false;
  };
  const drawn = (element: Element) =>
    element.checkVisibility({ opacityProperty: true, visibilityProperty: true });

  interface Box {
    left: number;
    right: number;
    top: number;
    bottom: number;
  }

  /** What holds an element, from the nearest outwards, and whether it stands over it rather than in it. */
  interface Around {
    at: Element;
    style: CSSStyleDeclaration;
    outer: DOMRect;
    inner: Box;
    /** Whether what it holds has a place of its own, and so is not to be kept within it. */
    isUnder: boolean;
    across: string;
    down: string;
  }
  const isPlaced = (position: string) => ["absolute", "fixed", "sticky"].includes(position);
  const scrolls = (overflow: string) => overflow === "auto" || overflow === "scroll";
  const around = function* (from: Element, itsOwn: string): Generator<Around> {
    let position = itsOwn;
    let isUnder = isPlaced(position);
    for (let at: Element | null = from; at; at = at.parentElement) {
      const style = styleOf(at);
      if (style.display === "contents") {
        continue;
      }
      const holdsAll = style.transform !== "none" || style.contain !== "none";
      if (position === "fixed" && !holdsAll) {
        continue;
      }
      if (position === "absolute" && style.position === "static" && !holdsAll) {
        continue;
      }
      const isInline = style.display === "inline" && !(at instanceof SVGSVGElement);
      if (!isInline && !(at instanceof SVGElement && !(at instanceof SVGSVGElement))) {
        const outer = at.getBoundingClientRect();
        const isRoot = at === document.documentElement || at === document.body;
        const across = isRoot ? "visible" : style.overflowX;
        const down = isRoot ? "visible" : style.overflowY;
        const left = outer.left + at.clientLeft;
        const top = outer.top + at.clientTop;
        const inner = {
          left,
          top,
          right: left + (at.clientWidth || outer.width),
          bottom: top + (at.clientHeight || outer.height),
        };
        yield { at, style, outer, inner, isUnder, across, down };
        // From here on it is the region that has a place on the page, not what scrolls within it.
        if (across !== "visible" && down !== "visible") {
          isUnder = false;
        }
      }
      position = style.position;
      isUnder ||= isPlaced(position);
    }
  };

  /**
   * Whether all of `box`, which `from` holds, can be read: no element around it cuts it off, it does
   * not run out of the one it is in, and what lies outside a region that scrolls can be scrolled to.
   */
  const follow = (box: Box, from: Element, own: Element, words: string, upright: number) => {
    let { left, right, top, bottom } = box;
    const itsOwn = own === from ? "static" : styleOf(own).position;
    for (const { at, outer, inner, isUnder, across, down } of around(from, itsOwn)) {
      if (scrolls(across)) {
        if (left < inner.left - at.scrollLeft - 1) {
          report("cut short", own, words);
          return;
        }
        left = outer.left;
        right = outer.right;
      } else if (across !== "visible") {
        if (left < inner.left - 1 || right > inner.right + 1) {
          report("cut short", own, words);
          return;
        }
      } else if (!isUnder && (left < outer.left - 1 || right > outer.right + 1)) {
        report("runs out of its box", own, words);
        return;
      }
      if (scrolls(down)) {
        if (top < inner.top - at.scrollTop - upright) {
          report("cut short", own, words);
          return;
        }
        top = outer.top;
        bottom = outer.bottom;
      } else if (down !== "visible") {
        if (top < inner.top - upright || bottom > inner.bottom + upright) {
          report("cut short", own, words);
          return;
        }
      } else if (
        !isUnder &&
        at !== document.documentElement &&
        at !== document.body &&
        (top < outer.top - upright || bottom > outer.bottom + upright)
      ) {
        report("runs out of its box", own, words);
        return;
      }
    }
    if (left < -1 || right > innerWidth + 1 || top < -upright || bottom > innerHeight + upright) {
      report("outside the window", own, words);
    }
  };

  /** The part of the window that an element can show in, inside the regions that scroll around it. */
  const windows = new Map<Element, Box>();
  const windowOf = (element: Element): Box => {
    let box = windows.get(element);
    if (!box) {
      box = { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
      for (const { inner, across, down } of around(element, "static")) {
        if (across !== "visible") {
          box.left = Math.max(box.left, inner.left);
          box.right = Math.min(box.right, inner.right);
        }
        if (down !== "visible") {
          box.top = Math.max(box.top, inner.top);
          box.bottom = Math.min(box.bottom, inner.bottom);
        }
      }
      windows.set(element, box);
    }
    return box;
  };

  // Every line of words that is drawn.
  interface Line extends Box {
    words: string;
    element: Element;
    layer: Element | null;
  }
  const lines: Line[] = [];
  /** The same lines, each of them whole, though some of it may be scrolled out of sight. */
  const whole: { box: DOMRect; text: Node }[] = [];
  const layerOf = (element: Element) => {
    for (let at: Element | null = element; at; at = at.parentElement) {
      if (isPlaced(styleOf(at).position)) {
        return at;
      }
    }
    return null;
  };
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const element = node.parentElement;
    if (
      !element ||
      !node.textContent?.trim() ||
      !drawn(element) ||
      element.closest("option, script, style, title, desc")
    ) {
      continue;
    }
    if (onlyHeard(element)) {
      continue;
    }
    const words = document.createRange();
    words.selectNodeContents(node);
    const ranges = [words];
    if (styleOf(element).whiteSpace.startsWith("pre")) {
      // Where spaces are kept, those at the end of a line hang over its edge, which nobody sees.
      ranges.length = 0;
      for (const { 0: word, index } of node.textContent.matchAll(/\S+/g)) {
        const range = document.createRange();
        range.setStart(node, index);
        range.setEnd(node, index + word.length);
        ranges.push(range);
      }
    }
    // The box of a line of words is taller than its letters, by how much depends on the typeface.
    const upright = Number.parseFloat(styleOf(element).fontSize) * 0.2 + 1;
    const tops = new Set<number>();
    for (const box of ranges.flatMap((range) => [...range.getClientRects()])) {
      if (box.width < 1 || box.height < 1) {
        continue;
      }
      follow(box, element, element, node.textContent, upright);
      whole.push({ box, text: node });
      tops.add(Math.round(box.top));
      const seen = windowOf(element);
      const line = {
        left: Math.max(box.left, seen.left),
        right: Math.min(box.right, seen.right),
        top: Math.max(box.top + upright, seen.top),
        bottom: Math.min(box.bottom - upright, seen.bottom),
      };
      if (line.right > line.left && line.bottom > line.top) {
        lines.push({ ...line, words: node.textContent, element, layer: layerOf(element) });
      }
    }
    const letters = node.textContent.replace(/\s+/g, " ").trim().length / tops.size;
    if (tops.size >= squeezed.lines && letters < squeezed.letters) {
      report("squeezed into a narrow column", element, `${node.textContent}: ${tops.size} lines`);
    }
    for (const { 0: word, index } of tops.size > 1
      ? node.textContent.matchAll(/[\p{L}\p{N}]+/gu)
      : []) {
      const range = document.createRange();
      range.setStart(node, index);
      range.setEnd(node, index + word.length);
      const rows = [...range.getClientRects()].filter((box) => box.width >= 1);
      if (word.length <= longestWord && new Set(rows.map((box) => Math.round(box.top))).size > 1) {
        report("a word broken in two", element, `${word}, in ${node.textContent}`);
      }
    }
  }

  // Words over words. Lines in one layer: what lies in another may well cover them.
  lines.sort((one, other) => one.top - other.top);
  for (const [at, one] of lines.entries()) {
    for (let next = at + 1; next < lines.length; next += 1) {
      const other = lines[next] as Line;
      if (other.top >= one.bottom - 1) {
        break;
      }
      if (
        other.layer === one.layer &&
        Math.min(one.right, other.right) - Math.max(one.left, other.left) > 2 &&
        Math.min(one.bottom, other.bottom) - other.top > 2
      ) {
        report("words over words", one.element, `${short(one.words)} | ${short(other.words)}`);
      }
    }
  }

  // Controls, pictures and icons, which have no words of their own.
  for (const thing of document.querySelectorAll(
    "button, input, select, textarea, svg, img, a.btn",
  )) {
    if (
      !drawn(thing) ||
      onlyHeard(thing) ||
      !thing.parentElement ||
      thing.parentElement.closest("svg")
    ) {
      continue;
    }
    const box = thing.getBoundingClientRect();
    if (box.width > 1 && box.height > 1) {
      const words = thing.getAttribute("aria-label") ?? thing.textContent ?? "";
      follow(box, thing.parentElement, thing, words || thing.localName, 1);
    }
  }

  // An icon that stands before some words, level neither with their first line nor with the middle of
  // them all.
  for (const icon of document.querySelectorAll("svg.icon")) {
    if (!drawn(icon)) {
      continue;
    }
    const { top, right, bottom, left, height } = icon.getBoundingClientRect();
    const beside = whole.filter(({ box, text }) => {
      const apart = box.left - right;
      return apart >= -1 && apart <= byAnIcon && icon.parentElement?.contains(text);
    });
    // Words that keep to the middle or to the right have lines which begin further from it.
    const [first, ...others] = whole
      .filter(({ text }) => beside.some((one) => one.text === text))
      .sort((one, other) => one.box.top - other.box.top);
    if (first) {
      const last = Math.max(first.box.bottom, ...others.map(({ box }) => box.bottom));
      const middles = [(first.box.top + first.box.bottom) / 2, (first.box.top + last) / 2];
      const off = Math.min(...middles.map((middle) => Math.abs(top + height / 2 - middle)));
      if (off > iconOff) {
        const words = short(first.text.textContent ?? "").slice(0, 40);
        report("an icon out of line", icon, `${words}: by ${Math.round(off)}`);
      }
      continue;
    }
    // With no words beside it, they may have gone below it. In a column they are there on purpose.
    const mark = icon.parentElement as Element;
    const isAlone = mark.childElementCount === 1 && !mark.textContent?.trim();
    if (isAlone && mark.matches("button, a, summary")) {
      continue;
    }
    const holder = (isAlone && mark.parentElement) || mark;
    const { display, flexDirection, gridTemplateColumns } = styleOf(holder);
    const isColumn =
      (display.endsWith("flex") && flexDirection.startsWith("column")) ||
      (display.endsWith("grid") && gridTemplateColumns.split(" ").length === 1);
    const own = whole.filter(({ text }) => holder.contains(text));
    const isAfterWords = own.some(
      ({ box }) => box.left < left && box.top < bottom && box.bottom > top,
    );
    const [next] = own
      .filter(({ text }) => icon.compareDocumentPosition(text) & Node.DOCUMENT_POSITION_FOLLOWING)
      .sort((one, other) => one.box.top - other.box.top);
    if (!isColumn && !isAfterWords && next && next.box.top >= bottom - 1) {
      const words = short(next.text.textContent ?? "").slice(0, 40);
      report("an icon parted from its words", icon, words);
    }
  }

  // Buttons, fields and ticks that are hard to hit. The words beside a tick are pressed as it is, and
  // the choices of a switch share its edge.
  for (const thing of document.querySelectorAll<HTMLElement>(
    "button, a.btn, summary, input, select, textarea",
  )) {
    if (!drawn(thing) || onlyHeard(thing) || styleOf(thing).pointerEvents === "none") {
      continue;
    }
    const isTick = thing.matches("[type=checkbox], [type=radio]");
    const labels = isTick ? [...((thing as HTMLInputElement).labels ?? [])] : [];
    const parts = [thing.closest(".segmented") ?? thing, ...labels];
    const tall = Math.max(...parts.map((part) => part.getBoundingClientRect().height));
    if (tall < leastToPress - 0.5) {
      const words = thing.getAttribute("aria-label") ?? labels[0]?.textContent ?? thing.textContent;
      report(`less than ${leastToPress} pixels tall`, thing, `${Math.round(tall)}: ${words}`);
    }
  }

  // Buttons, fields, switches and ticks that stand side by side, one of them higher than the other. One
  // whose words take two lines is taller, but has its middle where the others have theirs; two fields
  // are as tall as each other. What scrolls is not beside what stays, such as a drawer's fields and the
  // buttons at its foot.
  const regionOf = (element: Element) => {
    for (let at = element.parentElement; at; at = at.parentElement) {
      if (styleOf(at).overflowY !== "visible") {
        return at;
      }
    }
    return null;
  };
  const standing = [
    ...document.querySelectorAll<HTMLElement>(".btn, .check, .segmented, input, select"),
  ]
    .filter(
      (one) =>
        !one.matches("[type=checkbox], [type=radio], .check *, .segmented *") &&
        drawn(one) &&
        !onlyHeard(one),
    )
    .map((control) => ({
      control,
      box: control.getBoundingClientRect(),
      region: regionOf(control),
      layer: layerOf(control),
      strip: control.closest(".control-strip"),
      cell: control.closest("td"),
      isField: control.matches("input, select"),
      called: short(
        control.getAttribute("aria-label") ??
          (control as HTMLInputElement).labels?.[0]?.textContent ??
          control.textContent ??
          "",
      ).slice(0, 40),
    }));
  const isInLine = (one: DOMRect, other: DOMRect) =>
    Math.abs(one.top - other.top) <= 1.5 ||
    Math.abs(one.bottom - other.bottom) <= 1.5 ||
    Math.abs(one.top + one.bottom - other.top - other.bottom) <= 3;
  // Where a cell of a table holds two rows of them, neither row is level with the next cell's.
  const isStacked = ({ box, cell }: (typeof standing)[number]) =>
    cell !== null && standing.some((other) => other.cell === cell && !isInLine(box, other.box));
  for (const [at, one] of standing.entries()) {
    for (const other of standing.slice(at + 1)) {
      const [box, next] = [one.box, other.box];
      const shared = Math.min(box.bottom, next.bottom) - Math.max(box.top, next.top);
      const apart = Math.max(next.left - box.right, box.left - next.right);
      const isBeside = apart <= beside || (one.strip !== null && one.strip === other.strip);
      if (
        shared <= 8 ||
        apart < 0 ||
        !isBeside ||
        one.region !== other.region ||
        one.layer !== other.layer ||
        (one.cell !== other.cell && (isStacked(one) || isStacked(other)))
      ) {
        continue;
      }
      const both = `${one.called} | ${other.called}`;
      const lower = Math.round(next.top - box.top);
      const taller = Math.round(next.height - box.height);
      if (!isInLine(box, next)) {
        const by = lower > 0 ? `${lower} lower` : `${-lower} higher`;
        report("out of line", one.control, `${both}: ${by}`);
      } else if (one.isField && other.isField && Math.abs(taller) > 1) {
        const by = taller > 0 ? `${taller} taller` : `${-taller} less tall`;
        report("out of line", one.control, `${both}: ${by}`);
      }
    }
  }

  /** How wide words are in an element's own type. */
  const widthOf = (words: string, element: Element) => {
    const copy = document.createElement("span");
    copy.textContent = words;
    copy.style.cssText = "position: absolute; visibility: hidden; white-space: pre";
    for (const property of [
      "font-family",
      "font-size",
      "font-style",
      "font-variant-numeric",
      "font-weight",
      "letter-spacing",
    ]) {
      copy.style.setProperty(property, styleOf(element).getPropertyValue(property));
    }
    document.body.append(copy);
    const { width } = copy.getBoundingClientRect();
    copy.remove();
    return width;
  };

  // Fields too narrow for what is in them. A copy that may be as wide as it likes says what it needs.
  for (const field of document.querySelectorAll<HTMLInputElement | HTMLSelectElement>(
    "input, select",
  )) {
    if (!drawn(field) || onlyHeard(field)) {
      continue;
    }
    const label = field.getAttribute("aria-label") ?? field.labels?.[0]?.textContent ?? "";
    if (field instanceof HTMLSelectElement || ["date", "month", "time"].includes(field.type)) {
      const copy = field.cloneNode(true) as typeof field;
      copy.removeAttribute("id");
      if (field instanceof HTMLSelectElement && copy instanceof HTMLSelectElement) {
        const chosen = field.selectedOptions[0];
        copy.replaceChildren(...(chosen ? [chosen.cloneNode(true)] : []));
      }
      copy.style.cssText +=
        "; position: absolute; visibility: hidden; inline-size: max-content; min-inline-size: 0; max-inline-size: none; flex: none";
      field.after(copy);
      const needed = copy.getBoundingClientRect().width;
      copy.remove();
      if (needed > field.getBoundingClientRect().width + 1) {
        const words =
          field instanceof HTMLSelectElement
            ? (field.selectedOptions[0]?.textContent ?? "")
            : field.value || "a date";
        report("field too narrow", field, `${label}: ${words}`);
      }
      continue;
    }
    const style = styleOf(field);
    const room =
      field.clientWidth -
      Number.parseFloat(style.paddingLeft) -
      Number.parseFloat(style.paddingRight);
    const isFigure = field.type === "number" || ["decimal", "numeric"].includes(field.inputMode);
    const isEnough = !isFigure && room >= leastForWords * Number.parseFloat(style.fontSize);
    if (field.scrollWidth > field.clientWidth + 1 && !isEnough) {
      report("field too narrow", field, `${label}: ${field.value}`);
    }
    if (!field.value && field.placeholder) {
      const needed = widthOf(field.placeholder, field);
      if (needed > room + 1) {
        const by = `${Math.ceil(needed)} in ${Math.floor(room)}`;
        report("field too narrow", field, `${label}: ${field.placeholder}, ${by}`);
      }
    }
  }

  // A chart whose value axis gives two of its lines the same figure.
  for (const chart of document.querySelectorAll("svg")) {
    const labels = [...chart.querySelectorAll('text.chart-axis-text[text-anchor="end"]')].map(
      (one) => one.textContent ?? "",
    );
    const twice = labels.find((one, at) => labels.indexOf(one) !== at);
    if (twice !== undefined) {
      report("two lines of a chart labelled alike", chart, labels.join(", "));
    }
  }

  // What scrolls sideways, though it is not a table's own region.
  const page = document.documentElement;
  if (page.scrollWidth > innerWidth + 1 || page.scrollHeight > innerHeight + 1) {
    report(
      "the window scrolls",
      page,
      `${page.scrollWidth} by ${page.scrollHeight} in ${innerWidth} by ${innerHeight}`,
    );
  }
  for (const element of document.querySelectorAll("body *")) {
    if (
      element.scrollWidth <= element.clientWidth + 1 ||
      !drawn(element) ||
      element.matches("input, textarea, select")
    ) {
      continue;
    }
    const { overflowX } = styleOf(element);
    if (
      (overflowX === "auto" || overflowX === "scroll") &&
      !mayScrollSideways.some((one) => element.matches(one))
    ) {
      report("scrolls sideways", element, `${element.scrollWidth} in ${element.clientWidth}`);
    }
  }
  return found;
}
