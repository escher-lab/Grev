// A page of the app in the browser: what it is asking the engine for, everything that went wrong in
// it, and what a person does with it.

import type { Locator, Page, Request } from "@playwright/test";
import type { Served } from "./engine";

export class Screen {
  /** Every error and warning so far, and every refusal that was not to be expected. */
  readonly wrong: string[] = [];
  /** What the engine may refuse in this check: the start of a refusal's code. */
  mayRefuse: string[] = [];
  readonly page: Page;
  readonly #asking = new Set<Request>();
  readonly #held = new Set<string>();

  constructor(page: Page) {
    this.page = page;
    const done = (request: Request) => this.#asking.delete(request);
    page.on("request", (request) => {
      const asked = this.#asks(request);
      if (asked !== null && asked !== "events" && !this.#held.has(asked)) {
        this.#asking.add(request);
      }
    });
    page.on("requestfinished", done);
    page.on("requestfailed", (request) => {
      done(request);
      // A stream of events, and what a page asked before it was left, are broken off.
      if (request.failure()?.errorText !== "net::ERR_ABORTED") {
        this.wrong.push(`${request.url()}: ${request.failure()?.errorText}`);
      }
    });
    page.on("response", async (response) => {
      if (response.status() < 400) {
        return;
      }
      const said = await response.text().catch(() => "");
      if (!this.mayRefuse.some((code) => said.includes(`"code":"${code}`))) {
        const asked = response.request().postData()?.slice(0, 200) ?? "";
        const path = new URL(response.url()).pathname;
        this.wrong.push(`${response.status()} from ${path} ${asked}: ${said}`);
      }
    });
    page.on("console", (message) => {
      const isTrouble = ["error", "warning", "assert"].includes(message.type());
      // The browser notes each refusal in its console too. The response above says more of it.
      if (isTrouble && !message.text().startsWith("Failed to load resource")) {
        this.wrong.push(`${message.type()} in the console: ${message.text()}`);
      }
    });
    page.on("pageerror", (error) => this.wrong.push(`error in the page: ${error.message}`));
    page.on("crash", () => this.wrong.push("the page crashed"));
  }

  /** What a request asks the engine for, such as `query`. Null where it asks for something else. */
  #asks(request: Request): string | null {
    return new URL(request.url()).pathname.match(/^\/api\/(.+)$/)?.[1] ?? null;
  }

  /** Opens the interface at one of its addresses, and waits until it is all there. */
  async open(served: Served, path = "/"): Promise<void> {
    await this.page.goto(`${served.url}#${path}`);
    await this.page.locator("h1").first().waitFor();
    await this.settled();
  }

  /** Waits until nothing is asked of the engine any more, the page has drawn it and nothing moves. */
  async settled(): Promise<void> {
    for (let quiet = 0; quiet < 3; ) {
      await this.page.waitForTimeout(20);
      quiet = this.#asking.size === 0 ? quiet + 1 : 0;
    }
    await this.page.evaluate(async () => {
      const frame = () => new Promise((drawn) => requestAnimationFrame(drawn));
      // Looked at anew in each frame, and not waited for: what changes its colour inside a closed
      // <details> may never say that it has finished. What turns round and round has no end.
      const isMoving = () =>
        document.getAnimations().some((one) => {
          const end = one.effect?.getComputedTiming().endTime ?? 0;
          return one.playState === "running" && Number.isFinite(end);
        });
      await document.fonts.ready;
      do {
        await frame();
      } while (isMoving());
      await frame();
    });
  }

  /** The app's own name for the page it is on, such as `/account/$accountId`. */
  route(): Promise<string | undefined> {
    return this.page.evaluate(() => {
      const { __TSR_ROUTER__: router } = window as unknown as {
        __TSR_ROUTER__?: { state: { matches: { fullPath: string }[] } };
      };
      const path = router?.state.matches.at(-1)?.fullPath;
      return path === undefined || path === "/" ? path : path.replace(/\/$/, "");
    });
  }

  /** The drawer or question on top, or else the page. */
  async top(): Promise<Locator> {
    const over = this.page.locator("[role=dialog], [role=alertdialog]");
    return (await over.count()) > 0 ? over.last() : this.page.locator("body");
  }

  /** Presses a button by its words, in the drawer that is open where there is one. */
  async press(name: string | RegExp): Promise<void> {
    await (await this.top()).getByRole("button", { name, exact: true }).first().click();
    await this.settled();
  }

  /** Chooses an entry of the menu that is open. */
  async choose(name: string | RegExp): Promise<void> {
    await this.page.getByRole("menuitem", { name, exact: true }).first().click();
    await this.settled();
  }

  /** Has the page be answered this, in place of what the engine would say. */
  async answer(asked: string, json: unknown): Promise<void> {
    await this.page.route(`**/api/${asked}`, (route) => route.fulfill({ json }));
  }

  /** Has something long never come to its end, and the engine tell again and again how far it is. */
  async hold(asked: string, event: string, progress = { done: 41, all: 100 }): Promise<void> {
    this.#held.add(asked);
    await this.page.route(`**/api/${asked}`, () => {});
    const body = `retry: 100\nevent: ${event}\ndata: ${JSON.stringify(progress)}\n\n`;
    await this.page.route("**/api/events", (route) =>
      route.fulfill({ contentType: "text/event-stream", body }),
    );
  }
}
