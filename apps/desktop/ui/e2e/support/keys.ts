// The app worked by keyboard alone, as by somebody who uses no mouse. Nothing here points at anything:
// Tab goes from one thing to the next, as a person would, until the one that is wanted has the focus.
// All that is reached on the way has to be in sight, and to show that it has the focus.

import { expect, type Locator, type Page } from "@playwright/test";
import type { Served } from "./engine";
import type { Screen } from "./screen";

type Role = Parameters<Page["getByRole"]>[0];

/** More steps than from one end of the longest page to the other. */
const MOST = 200;
/** How long nothing may have the focus after a key is pressed, in milliseconds. */
const LONG_ENOUGH = 1000;

export class Keys {
  /** What the keyboard could not do as it should. */
  readonly wrong: string[] = [];
  readonly #app: Screen;
  readonly #page: Page;

  constructor(app: Screen) {
    this.#app = app;
    this.#page = app.page;
  }

  /** Opens the app on a book, and has any use of a mouse noted from then on. */
  async open(served: Served): Promise<void> {
    await this.#page.addInitScript(() => {
      for (const kind of ["pointerdown", "mousedown", "touchstart"]) {
        addEventListener(kind, () => console.error("A mouse was used"), true);
      }
    });
    await this.#app.open(served);
  }

  /** Presses a key, and waits for all that comes of it. Something has the focus then. */
  async press(key: string): Promise<void> {
    const from = await this.words();
    await this.#page.keyboard.press(key);
    await this.#app.settled();
    // A drawer has it only once it has come all the way in.
    await this.#page
      .waitForFunction(() => (document.activeElement ?? document.body) !== document.body, null, {
        timeout: LONG_ENOUGH,
      })
      .catch(() => {});
    if (!(await this.#look())) {
      this.wrong.push(`nothing has the focus after ${key} on ${from}`);
    }
  }

  /** Types, wherever the focus is. */
  async type(words: string): Promise<void> {
    await this.#page.keyboard.type(words);
    await this.#app.settled();
  }

  /** Types over what a field holds. */
  async typeOver(words: string): Promise<void> {
    await this.#page.keyboard.press("ControlOrMeta+a");
    await this.type(words);
  }

  /** Goes on with Tab, or another key that moves the focus, until this has it. */
  async to(role: Role, name: string | RegExp, key = "Tab"): Promise<void> {
    const passed: string[] = [];
    while (!(await this.#isAt(role, name))) {
      if (passed.length === MOST) {
        throw new Error(
          `${key} does not lead to the ${role} ${name}, but to ${passed.join(" | ")}`,
        );
      }
      await this.#page.keyboard.press(key);
      // Beyond the last thing on a page is the browser's own window, and then the first again.
      await this.#look();
      passed.push(await this.words());
    }
  }

  /** Goes to a button, a link or a choice of a menu and presses it. */
  async use(role: "button" | "link" | "menuitem", name: string | RegExp): Promise<void> {
    await this.to(role, name, role === "menuitem" ? "ArrowDown" : "Tab");
    await this.press("Enter");
  }

  /** Chooses in the list that has the focus, by typing the first letters of what is wanted. */
  async choose(words: string): Promise<void> {
    await this.type(words);
    const chosen = await this.#focused().evaluate(
      (list) => (list as HTMLSelectElement).selectedOptions[0]?.label ?? "",
    );
    expect(chosen).toContain(words);
  }

  /** Presses a button that opens the system's own window for a file, and has that give this one. */
  async giveFile(name: string, file: string): Promise<void> {
    await this.to("button", name);
    const asked = this.#page.waitForEvent("filechooser");
    await this.#page.keyboard.press("Enter");
    await (await asked).setFiles(file);
    await this.#app.settled();
  }

  /** Has to have the focus now. */
  async isAt(role: Role, name: string | RegExp): Promise<void> {
    await expect(this.#wanted(role, name)).toBeVisible();
  }

  /** Has to be there to be read. */
  async sees(words: string | RegExp): Promise<void> {
    await expect(this.#page.getByText(words).filter({ visible: true }).first()).toBeVisible();
  }

  /** Has to be on the page, wherever the focus is. */
  async has(role: Role, name: string | RegExp): Promise<void> {
    await expect(this.#page.getByRole(role, { name, exact: true }).first()).toBeVisible();
  }

  async hasNo(role: Role, name: string | RegExp): Promise<void> {
    await expect(this.#page.getByRole(role, { name, exact: true })).toHaveCount(0);
  }

  /** What has the focus, in its own words. */
  words(): Promise<string> {
    return this.#page.evaluate(() => {
      const one = document.activeElement;
      if (one === null || one === document.body) {
        return "nothing";
      }
      const label = (one as HTMLInputElement).labels?.[0];
      const said = one.getAttribute("aria-label") ?? (label ?? one).textContent ?? "";
      return `${one.localName} ${said.replace(/\s+/g, " ").trim().slice(0, 80)}`;
    });
  }

  #focused(): Locator {
    return this.#page.locator("*:focus");
  }

  #wanted(role: Role, name: string | RegExp): Locator {
    return this.#page.getByRole(role, { name, exact: true }).and(this.#focused());
  }

  async #isAt(role: Role, name: string | RegExp): Promise<boolean> {
    return (await this.#wanted(role, name).count()) > 0;
  }

  /** Looks at what has the focus, and says whether anything has. */
  async #look(): Promise<boolean> {
    const seen = await this.#page.evaluate(async () => {
      const one = document.activeElement;
      if (one === null || one === document.body) {
        return null;
      }
      const isInSight = () => {
        const [box] = one.getClientRects();
        if (!box) {
          return false;
        }
        // The middle of what the window shows of it.
        const x = (Math.max(box.left, 0) + Math.min(box.right, innerWidth)) / 2;
        const y = (Math.max(box.top, 0) + Math.min(box.bottom, innerHeight)) / 2;
        const top = document.elementFromPoint(x, y);
        return top !== null && (one.contains(top) || top.contains(one));
      };
      if (!isInSight()) {
        // A page may move once more by itself.
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      }
      // The ring of a row is drawn by its cells, and that of the calendar in a date's field, which then
      // does not count as having the focus itself, by the browser.
      const isMarked =
        !one.matches(":focus") ||
        [one, ...one.children].some((part) => {
          const { boxShadow, outlineStyle } = getComputedStyle(part);
          return boxShadow !== "none" || outlineStyle !== "none";
        });
      return { isInSight: isInSight(), isMarked };
    });
    if (seen && !seen.isInSight) {
      this.wrong.push(`out of sight with the focus: ${await this.words()}`);
    }
    if (seen && !seen.isMarked) {
      this.wrong.push(`does not show that it has the focus: ${await this.words()}`);
    }
    return seen !== null;
  }
}
