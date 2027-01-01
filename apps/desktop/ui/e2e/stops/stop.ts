// A stop: one page, or a drawer, a question or a menu over it, and how a person gets there.

import { readFileSync } from "node:fs";
import { basename } from "node:path";
import type { Page } from "@playwright/test";
import type { BookName, Made } from "../support/books";
import type { Served, Start } from "../support/engine";
import type { Screen } from "../support/screen";

export interface Stop {
  /** What it is, in words. No two are the same. */
  name: string;
  /** The page, as the app's own list of pages has it. None where no book is open. */
  page?: string;
  /** The drawers, questions and menus it shows, as `everyDrawer` names them. */
  shows?: string[];
  /** The page that yes leads to, where it shows a question and that is another page. */
  after?: string;
  /** The book it is in: `Studio` unless said. */
  book?: BookName;
  /** What the book's server is started with. */
  start?: Start;
  /** Whether getting there changes the book, which is then a copy for this stop alone. */
  changes?: boolean;
  /** The codes of what the engine may refuse on the way, or how they begin. */
  mayRefuse?: string[];
  /** It is only there in a window narrower than this, in pixels. */
  below?: number;
  /** Goes there. The book is served already, and nothing is open. */
  go(at: At): Promise<void>;
}

/** What a stop has to get there with. */
export class At {
  readonly screen: Screen;
  readonly page: Page;
  readonly served: Served;
  readonly made: Made;

  constructor(screen: Screen, served: Served, made: Made) {
    this.screen = screen;
    this.page = screen.page;
    this.served = served;
    this.made = made;
  }

  /** Opens a page by its address. */
  readonly open = (path: string): Promise<void> => this.screen.open(this.served, path);

  /** Presses a button by its words, in the drawer that is open where there is one. */
  readonly press = (name: string | RegExp): Promise<void> => this.screen.press(name);

  /** Chooses an entry of the menu that is open. */
  readonly choose = (name: string | RegExp): Promise<void> => this.screen.choose(name);

  /** Keeps a file with the book. */
  async addDocument(file: string): Promise<void> {
    const content = readFileSync(file).toString("base64");
    const files = [{ fileName: basename(file), content }];
    await this.served.send({ type: "addDocuments", files, origin: "added" });
  }
}

/** A page that needs nothing but its address. */
export function at(name: string, page: string, path: string | ((made: Made) => string)): Stop {
  return {
    name,
    page,
    go: ({ open, made }) => open(typeof path === "string" ? path : path(made)),
  };
}
