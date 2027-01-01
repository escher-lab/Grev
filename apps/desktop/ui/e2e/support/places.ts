// Where the screen checks keep what they make, and the program they run.
//
// All of it goes in `scratch/screens` of the project, which git leaves alone, and is made anew each
// time: the interface as it is now, the made-up books, and the pictures and traces of what fails.

import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";

export const ui = resolve(import.meta.dirname, "../..");
export const project = resolve(ui, "../../..");
export const made = join(project, "scratch", "screens");

/** The interface as Vite built it for these checks. */
export const built = join(made, "interface");
/** The books that every check starts from. None of them is opened where it is, but a copy of it. */
export const books = join(made, "books");
/** Statements, documents and other files that a person would choose in a window. */
export const files = join(made, "files");
/** The copies being worked on, one folder for each server. */
export const desks = join(made, "desks");

/** The `grev` program: the one that `GREV_PROGRAM` names, or the last one built for the tests. */
export function program(): string {
  const name = process.platform === "win32" ? "grev.exe" : "grev";
  const found = resolve(process.env.GREV_PROGRAM ?? join(project, "target", "debug", name));
  if (!existsSync(found)) {
    throw new Error(`There is no ${found}. Build it first: cargo build -p grev-cli`);
  }
  return found;
}

/**
 * What the program is told of folders: its settings, and where new books go. Both are inside
 * `folder`, so that nothing here can touch the books or the settings of whoever runs the checks.
 */
export function environment(folder: string): NodeJS.ProcessEnv {
  const home = join(folder, "home", "Grev");
  const own = join(homedir(), "Grev");
  if (resolve(home).toLowerCase().startsWith(own.toLowerCase())) {
    throw new Error(`${home} is where a person's own books go`);
  }
  return { ...process.env, GREV_CONFIG_DIR: join(folder, "settings"), GREV_HOME: home };
}
