// Whether the checks find what they are there to find. A check that cannot fail proves nothing, so
// each kind of fault is put into a page here, and has to be reported.

import type { Page } from "@playwright/test";
import { lookAtAll } from "./checks/all";
import { lookAtWidths } from "./checks/widths";
import { everyDrawer, isShown } from "./support/shown";
import { expect, test } from "./support/test";

interface Fault {
  name: string;
  path: string;
  plant(page: Page): Promise<unknown>;
  /** The rule that has to be broken, and some of what is said of it. */
  rule: string;
  words: string | RegExp;
}

const style =
  (content: string) =>
  (page: Page): Promise<unknown> =>
    page.addStyleTag({ content });

const faults: Fault[] = [
  {
    name: "a word cut short",
    path: "/accounts",
    plant: style("h1 { inline-size: 3rem; overflow: hidden; white-space: nowrap }"),
    rule: "cut short",
    words: "All accounts",
  },
  {
    name: "a word that runs out of its box",
    path: "/accounts",
    plant: style("h1 { inline-size: 3rem; white-space: nowrap }"),
    rule: "runs out of its box",
    words: "All accounts",
  },
  {
    name: "words over words",
    path: "/accounts",
    plant: style(".page-head h1 + p { margin-block-start: -1.5rem }"),
    rule: "words over words",
    words: /All accounts .* \d+ accounts/,
  },
  {
    name: "words squeezed into a narrow column",
    path: "/history",
    plant: style("time { display: block; inline-size: 2rem }"),
    rule: "squeezed into a narrow column",
    words: /20\d\d.*: [4-9] lines$/,
  },
  {
    name: "a word broken in two",
    path: "/accounts",
    plant: style("h1 { inline-size: 3rem; overflow-wrap: anywhere }"),
    rule: "a word broken in two",
    words: "accounts",
  },
  {
    name: "a field too narrow for what is in it",
    path: "/accounts",
    plant: style(".accounts-search { inline-size: 6rem; min-inline-size: 0 }"),
    rule: "field too narrow",
    words: "Search by name or number",
  },
  {
    name: "a page that scrolls sideways",
    path: "/accounts",
    plant: style(".page > .tiles { inline-size: 120% }"),
    rule: "scrolls sideways",
    words: / in /,
  },
  {
    name: "a button that is not tall enough",
    path: "/accounts",
    plant: style(".btn { min-height: 2.5rem }"),
    rule: "less than 44 pixels tall",
    words: "40: Add account",
  },
  {
    name: "a button that is not in line with the field beside it",
    path: "/business/contacts",
    plant: style(".control-strip > .btn { margin-block-end: 1rem }"),
    rule: "out of line",
    words: "Find contacts | Add a contact: 16 higher",
  },
  {
    name: "a field that is taller than the one beside it",
    path: "/business/payments",
    plant: style(".control-strip .field select { min-height: 4rem }"),
    rule: "out of line",
    words: "Find payments | Showing: 20 taller",
  },
  {
    name: "an icon that is not in line with its words",
    path: "/reports/sales-tax",
    plant: style(".report-notes li { align-items: start }"),
    rule: "an icon out of line",
    words: /^Found from the book: .* by \d+$/,
  },
  {
    name: "an icon parted from its words",
    path: "/settings",
    plant: style(".status { display: inline-block } .status > span { display: block }"),
    rule: "an icon parted from its words",
    words: /copy/,
  },
  {
    name: "contrast that is enough at AA and not at AAA",
    path: "/accounts",
    plant: style(".page-head h1 + p { color: #6f6f6f }"),
    rule: "axe: color-contrast-enhanced",
    words: "Expected contrast ratio of 7:1",
  },
  {
    name: "too little contrast in the dark alone",
    path: "/accounts",
    plant: style("@media (prefers-color-scheme: dark) { .page-head h1 + p { color: #8a8a8a } }"),
    rule: "axe: color-contrast-enhanced, in the dark",
    words: "Expected contrast ratio of 7:1",
  },
  {
    name: "too little contrast in a chart",
    path: "/",
    plant: style(".chart-axis-text { fill: #6f6f6f }"),
    rule: "too little contrast",
    words: /: 5\.\d\d$/,
  },
  {
    name: "an example in an empty field that is too faint",
    path: "/accounts",
    plant: style("input::placeholder { color: var(--faint) }"),
    rule: "too little contrast",
    words: /^Search by name or number: 4\.\d\d$/,
  },
  {
    name: "a button without a name",
    path: "/accounts",
    plant: (page) =>
      page
        .locator(".tree-toggle")
        .first()
        .evaluate((one) => one.removeAttribute("aria-label")),
    rule: "axe: button-name",
    words: /name|text/,
  },
  {
    name: "a field without a label",
    path: "/accounts",
    plant: (page) =>
      page.getByRole("searchbox").evaluate((field) => {
        field.removeAttribute("aria-label");
        field.removeAttribute("placeholder");
      }),
    rule: "axe: label",
    words: /label/,
  },
  {
    name: "a row above a heading that stays in view",
    path: "/accounts",
    plant: style(".accounts-table thead { top: 0 }"),
    rule: "rows above a heading",
    words: /./,
  },
  {
    name: "a heading that loses its line",
    path: "/accounts",
    plant: style(".accounts-table { border-collapse: collapse }"),
    rule: "a heading without its line",
    words: "Account",
  },
  {
    name: "a link that has the keyboard and is hidden",
    path: "/accounts",
    plant: style(".page { scroll-padding-block-start: 0 !important }"),
    rule: "focus out of sight",
    words: /under t/,
  },
  {
    name: "two lines of a chart labelled alike",
    path: "/",
    plant: (page) =>
      page
        .locator('svg text.chart-axis-text[text-anchor="end"]')
        .evaluateAll(([one, next]) => next?.replaceChildren(one?.textContent ?? "")),
    rule: "two lines of a chart labelled alike",
    words: /\d/,
  },
  {
    name: "an error in the console",
    path: "/accounts",
    plant: (page) => page.evaluate(() => console.error("Something is amiss")),
    rule: "an error",
    words: "Something is amiss",
  },
  {
    name: "an error in the page",
    path: "/accounts",
    plant: (page) =>
      page.evaluate(() => {
        setTimeout(() => {
          throw new Error("Nothing caught this");
        }, 0);
      }),
    rule: "an error",
    words: "Nothing caught this",
  },
  {
    name: "a question that the engine refuses",
    path: "/account/there-is-none",
    plant: async () => {},
    rule: "an error",
    words: /^422 from \/api\/query/,
  },
  {
    name: "a file that is not there",
    path: "/accounts",
    plant: (page) => page.evaluate(() => fetch("/no-such-picture.png").then((one) => one.status)),
    rule: "an error",
    words: /^404 from \/no-such-picture\.png/,
  },
];

for (const fault of faults) {
  test(`is found: ${fault.name}`, async ({ app, desk, page }) => {
    await app.open(await desk.shared("Studio"), fault.path);
    await fault.plant(page);
    await app.settled();
    const found = await lookAtAll(app);
    const wanted = found.filter((one) => one.rule === fault.rule);
    expect(found.map((one) => one.rule)).toContain(fault.rule);
    const said = wanted.map((one) => one.words);
    expect(said).toContainEqual(
      typeof fault.words === "string"
        ? expect.stringContaining(fault.words)
        : expect.stringMatching(fault.words),
    );
  });
}

test("is found: a word cut short in windows of another width alone", async ({
  app,
  desk,
  page,
}) => {
  await app.open(await desk.shared("Studio"), "/accounts");
  const cut = "h1 { inline-size: 3rem; overflow: hidden; white-space: nowrap }";
  await page.addStyleTag({
    content: `@media (min-width: 950px) and (max-width: 970px) { ${cut} }`,
  });
  await app.settled();
  expect(await lookAtAll(app)).toEqual([]);
  expect(await lookAtWidths(app)).toEqual([
    { rule: "cut short", where: expect.any(String), words: "All accounts, 961 pixels wide" },
  ]);
});

test("is found: a drawer that is not the one it should be", () => {
  const shown = [{ components: ["MoreMenu", "Shell"], title: "" }];
  expect(isShown("app/MoreMenu", shown)).toBe(true);
  expect(isShown("app/Sections", shown)).toBe(false);
  const question = "backups/Nobody: undo.ask.title";
  expect(isShown(question, [{ components: ["Nobody"], title: "Undo: Mark it as sent?" }])).toBe(
    true,
  );
  expect(isShown(question, [{ components: ["Nobody"], title: "Something else" }])).toBe(false);
  expect(everyDrawer()).toContain("app/MoreMenu");
});
