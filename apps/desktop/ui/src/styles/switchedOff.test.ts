// What is switched off is still there to be read. It clears 7:1, as all text here does: in light
// and in dark, wherever it stands, and whether or not the pointer is over it.

import { afterEach, beforeEach, describe, expect, it } from "vitest";
import app from "./app.css?raw";
import base from "./base.css?raw";
import tokens from "./tokens.css?raw";

/** What a browser gives a list that is switched off, and an entry switched off in an open list,
 * before any stylesheet of the page's. */
const BROWSER = "select:disabled { opacity: 0.7; } option:disabled { color: rgb(109, 109, 109); }";

const sheet = document.createElement("style");
// The test browser has no pointer, so a class stands for having one over the control.
sheet.textContent = [BROWSER, tokens, base, app].join("\n").replaceAll(":hover", ".pointed-at");

beforeEach(() => document.head.append(sheet));
afterEach(() => {
  sheet.remove();
  document.body.replaceChildren();
  delete document.documentElement.dataset.theme;
});

/** Each control that can be switched off, the part of the page it stands on, and what says that it is
 * off, where that is not `disabled`. */
const CONTROLS: [
  name: string,
  tag: "button" | "select",
  classes: string,
  on: string,
  by?: string,
][] = [
  ["a list", "select", "", "page"],
  ["a list in a strip", "select", "", "control-strip"],
  ["a button", "button", "btn", "page"],
  ["a button in a strip", "button", "btn", "control-strip"],
  ["the main button", "button", "btn btn-primary", "page"],
  ["the main button in a strip", "button", "btn btn-primary", "control-strip"],
  ["a button that deletes", "button", "btn btn-danger", "page"],
  ["a button with no edge", "button", "btn btn-ghost", "page"],
  ["a button with no edge in a strip", "button", "btn btn-ghost", "control-strip"],
  ["a button in the bar", "button", "bar-button", "topbar"],
  ["a button at the end", "button", "btn", "page", "data-end"],
  ["a button at the end in a strip", "button", "btn", "control-strip", "data-end"],
];

function shown(tag: string, classes: string, on: string, by = "disabled"): HTMLElement {
  const place = document.createElement("div");
  place.className = on;
  const control = document.createElement(tag);
  control.className = classes;
  control.setAttribute(by, "");
  place.append(control);
  document.body.append(place);
  return control;
}

/** How much there is of each, from nought to one. */
type Colour = [red: number, green: number, blue: number];

/** A colour as the browser gives it: out of 255, or for a mixture of two, out of one. */
function colour(css: string): Colour {
  const whole = css.startsWith("color(") ? 1 : 255;
  const [red = 0, green = 0, blue = 0] = css.match(/[\d.]+/g)?.map((part) => +part / whole) ?? [];
  return [red, green, blue];
}

/** The colour behind an element's words: its own, or that of what it stands on. */
function behind(element: Element): Colour {
  const { backgroundColor } = getComputedStyle(element);
  return backgroundColor === "rgba(0, 0, 0, 0)" && element.parentElement
    ? behind(element.parentElement)
    : colour(backgroundColor);
}

function luminance(of: Colour): number {
  const [red, green, blue] = of.map((part) =>
    part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4,
  ) as Colour;
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

/** How far an element's words stand out from what is behind them, as the tokens are measured. */
function contrast(element: HTMLElement): number {
  const { color, opacity } = getComputedStyle(element);
  const under = behind(element.parentElement ?? document.body);
  // What is faded lets some of the page through, words and all.
  const seen = (of: Colour) =>
    luminance(of.map((part, at) => part * +opacity + (under[at] ?? 0) * (1 - +opacity)) as Colour);
  const [dark = 0, light = 0] = [seen(colour(color)), seen(behind(element))].sort((a, b) => a - b);
  return (light + 0.05) / (dark + 0.05);
}

describe.each(["light", "dark"])("what is switched off, in %s", (theme) => {
  beforeEach(() => {
    document.documentElement.dataset.theme = theme;
  });

  it.each(CONTROLS)("can be read: %s", (_, tag, classes, on, by) => {
    const control = shown(tag, classes, on, by);
    expect(contrast(control)).toBeGreaterThanOrEqual(7);
    control.classList.add("pointed-at");
    expect(contrast(control)).toBeGreaterThanOrEqual(7);
  });

  it("can be read: a prompt switched off in an open list", () => {
    // The open list is drawn in the list's own colours, whatever it stands on.
    const list = shown("select", "", "page");
    list.removeAttribute("disabled");
    list.innerHTML =
      '<option value="" disabled>Choose an account</option><option>Checking</option>';
    const prompt = list.querySelector("option");
    expect(prompt).not.toBeNull();
    expect(contrast(prompt as HTMLOptionElement)).toBeGreaterThanOrEqual(7);
  });

  it.each(CONTROLS)("does not light up under the pointer: %s", (_, tag, classes, on, by) => {
    const control = shown(tag, classes, on, by);
    const look = () => {
      const { color, backgroundColor, borderTopColor } = getComputedStyle(control);
      return { color, backgroundColor, borderTopColor };
    };
    const before = look();
    control.classList.add("pointed-at");
    expect(look()).toEqual(before);
  });
});
