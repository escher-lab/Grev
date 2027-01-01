// What every check is given: a page in a hidden Edge with a profile of its own, and books to open in
// it.

import { test as base, expect } from "@playwright/test";
import { type BookName, type Made, whatWasMade } from "./books";
import { type Served, type Start, serve } from "./engine";
import { Screen } from "./screen";

/** The books that one worker has open. */
export class Desk {
  readonly #shared = new Map<string, Promise<Served>>();
  readonly #own: Served[] = [];

  /** A copy of the book that other checks read as well. Nothing may be changed in it. */
  shared(name: BookName, start: Start = {}): Promise<Served> {
    const key = `${name} ${JSON.stringify(start)}`;
    const served = this.#shared.get(key) ?? serve(name, start);
    this.#shared.set(key, served);
    return served;
  }

  /** A copy of the book for one check alone. */
  async own(name: BookName, start: Start = {}): Promise<Served> {
    const served = await serve(name, start);
    this.#own.push(served);
    return served;
  }

  async clearOwn(): Promise<void> {
    await Promise.all(this.#own.splice(0).map((served) => served.stop()));
  }

  async clear(): Promise<void> {
    const shared = [...this.#shared.values()];
    this.#shared.clear();
    await Promise.all(shared.map(async (served) => (await served).stop()));
  }
}

interface Fixtures {
  /** The page, as this app's. Playwright has a `screen` of its own, which is another thing. */
  app: Screen;
  made: Made;
}

export const test = base.extend<Fixtures, { desk: Desk }>({
  desk: [
    // biome-ignore lint/correctness/noEmptyPattern: Playwright reads what a fixture needs from here.
    async ({}, use) => {
      const desk = new Desk();
      await use(desk);
      await desk.clear();
    },
    { scope: "worker" },
  ],
  // biome-ignore lint/correctness/noEmptyPattern: as above.
  made: async ({}, use) => use(whatWasMade()),
  app: async ({ page, desk }, use) => {
    await use(new Screen(page));
    await page.goto("about:blank");
    await desk.clearOwn();
  },
});

export { expect };
