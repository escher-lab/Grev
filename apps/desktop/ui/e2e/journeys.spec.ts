// Six things that people do with Grev, each from beginning to end by keyboard alone.
//
// Where the app opens one of the system's own windows, for a file or a folder, that window is stood
// in for. Making a first book begins with one, so it is tried with the installed app instead.

import { readdirSync } from "node:fs";
import { join } from "node:path";
import { month, papers } from "./support/books";
import type { Served } from "./support/engine";
import { Keys } from "./support/keys";
import { test as base, expect } from "./support/test";

const test = base.extend<{ keys: Keys }>({
  keys: async ({ app }, use) => {
    const keys = new Keys(app);
    await use(keys);
    expect(keys.wrong).toEqual([]);
    expect(app.wrong).toEqual([]);
  },
});

/** Opens a page by its name in the bar. */
const goTo = async (keys: Keys, section: string) => {
  await keys.use("link", section);
};

const openSettings = async (keys: Keys) => {
  await keys.use("button", "More");
  await keys.use("menuitem", "Settings");
  await keys.has("heading", "Settings");
  // The menu is still there on the next page, so it has the focus back.
  await keys.isAt("button", "More");
};

/** Adds an account to the list that is open. */
const addAccount = async (keys: Keys, name: string, opening = "") => {
  await keys.use("button", "Add account");
  await keys.isAt("textbox", "Name");
  await keys.type(name);
  await keys.to("textbox", "Opening balance");
  await keys.type(opening);
  await keys.use("button", "Add account");
  await keys.sees(`${name} is added.`);
};

const isHealthy = async (served: Served) => {
  expect(await served.tell("check", {})).toMatchObject({ healthy: true, problems: [] });
};

test("an account is added, renamed and looked into, and another is deleted", async ({
  keys,
  desk,
}) => {
  const served = await desk.own("Empty");
  await keys.open(served);
  await goTo(keys, "Accounts");
  await addAccount(keys, "Holiday fund", "200+50");
  await keys.isAt("button", "Add account");

  await keys.use("button", /^Edit .*Holiday fund$/);
  await keys.isAt("textbox", "Name");
  await keys.typeOver("Holidays");
  await keys.press("Enter");
  await keys.sees("Holidays is saved.");
  await keys.isAt("button", /^Edit .*Holidays$/);

  // Nothing is in this one, so it can go. The focus is then on the account after it.
  await addAccount(keys, "Mistake");
  await keys.use("button", /^Edit .*Mistake$/);
  await keys.use("button", "Delete account");
  await keys.isAt("button", "Keep it");
  await keys.use("button", "Delete account");
  await keys.sees("Mistake is deleted.");
  await keys.isAt("button", /^Edit /);

  await keys.use("link", "Holidays");
  await keys.isAt("heading", "Holidays");
  await keys.sees("250.00");
  await isHealthy(served);
});

test("a transaction is entered and changed, undone and redone", async ({ keys, desk }) => {
  const served = await desk.own("Empty");
  await keys.open(served);
  await goTo(keys, "Accounts");
  await keys.use("link", "Checking");
  await keys.isAt("heading", "Checking");

  await keys.use("button", "New transaction");
  await keys.isAt("textbox", "Date");
  await keys.to("combobox", "Description");
  await keys.type("Market on the square");
  await keys.to("combobox", "Account");
  await keys.type("groceries");
  await keys.to("textbox", "Out");
  await keys.type("20+3.45");
  await keys.press("Enter");
  await keys.sees("Saved “Market on the square”");
  // The next one can be typed at once. Escape leaves that line for the transaction above it.
  await keys.isAt("combobox", "Description");
  await keys.press("Escape");
  await keys.isAt("row", /Market on the square.*23\.45/);

  await keys.press("Enter");
  await keys.to("textbox", "Out");
  await keys.typeOver("32.45");
  await keys.press("Enter");
  await keys.isAt("row", /Market on the square.*32\.45/);

  await keys.press("Control+z");
  await keys.isAt("row", /Market on the square.*23\.45/);
  // The first undo takes back what was changed, and the second all of it. What is left then is the line
  // for a new one.
  await keys.press("Control+z");
  await keys.hasNo("row", /Market on the square/);
  await keys.isAt("textbox", "Date");
  await keys.use("button", "Redo");
  await keys.isAt("button", "Redo");
  await keys.has("row", /Market on the square.*23\.45/);
  await isHealthy(served);
});

test("a bank statement is imported, entered and reconciled", async ({ keys, desk }) => {
  const served = await desk.own("Empty");
  await keys.open(served);
  await goTo(keys, "Inbox");
  await keys.use("button", "Import a statement");
  await keys.giveFile("Choose a file", papers.month);
  await keys.isAt("button", "Choose another file");
  await keys.to("combobox", "Into account");
  await keys.choose("Assets:Checking");
  await keys.use("button", `Add ${month.length} lines to the inbox`);
  await keys.sees(`Added ${month.length} lines from`);

  // Nothing is known of any of them yet, so each is given its account.
  await keys.to("row", /./);
  for (const _ of month) {
    const line = await keys.words();
    const found = month.find((one) => line.includes(one.payee));
    await keys.press("a");
    await keys.isAt("combobox", /^Account for the line from/);
    await keys.type(found?.account ?? "");
    await keys.press("Enter");
    await keys.isAt("row", new RegExp(found?.payee ?? "none"));
    await keys.press("ArrowDown");
  }
  await keys.use("button", `Enter ${month.length} ready lines`);
  await keys.sees(`Entered ${month.length} lines`);

  await keys.use("link", "Reconcile");
  await keys.isAt("heading", "Reconcile Checking");
  await keys.use("button", "Tick all to the date");
  await keys.sees("Balanced");
  await keys.use("button", "Finish");
  await keys.sees(/^Reconciled Checking to/);
  await isHealthy(served);
});

test("an invoice is written, issued and paid", async ({ keys, desk, made }) => {
  const customer = made.customerName ?? "";
  const served = await desk.own("Studio");
  await keys.open(served);
  await goTo(keys, "Business");
  await keys.use("button", "New invoice");
  await keys.isAt("combobox", "Customer");
  await keys.choose(customer);
  await keys.use("button", "Start the draft");

  await keys.to("textbox", "Line 1: Description");
  await keys.type("Shelves, fitted");
  await keys.to("textbox", "Line 1: Quantity");
  await keys.type("3");
  await keys.to("textbox", "Line 1: Price");
  await keys.type("140");
  // Enter saves the draft and begins the next line.
  await keys.press("Enter");
  await keys.isAt("textbox", "Line 2: Description");
  await keys.sees("Saved the draft.");

  await keys.use("button", "Issue");
  await keys.sees("What it posts");
  await keys.use("button", /^Issue \S+$/);
  await keys.sees(/^Issued /);
  await keys.isAt("heading", /^Invoice /);

  await keys.use("button", "Record a payment");
  await keys.isAt("combobox", "With");
  await keys.use("button", "Record the payment");
  await keys.sees(`Recorded a payment with ${customer}.`);
  await keys.sees("Settled");
  await isHealthy(served);
});

test("a book goes back to a copy, and from there to what it was", async ({ keys, desk }) => {
  const served = await desk.own("Empty");
  await keys.open(served);
  await openSettings(keys);
  await keys.use("button", "Make a copy now");
  await keys.sees("A copy is made.");
  await goTo(keys, "Accounts");
  await addAccount(keys, "Boat");

  /** Goes back to the copy that is chosen already: the latest that is not as the book is. */
  const goBack = async () => {
    await openSettings(keys);
    await keys.use("button", "Go back to an earlier copy");
    await keys.to("radio", /./);
    await keys.use("button", /^Go back to /);
    await keys.sees("The book is back to an earlier copy");
    await keys.use("button", "Close");
    await keys.isAt("button", "Go back to an earlier copy");
    await goTo(keys, "Accounts");
    await keys.has("link", "Checking");
  };
  await goBack();
  await keys.hasNo("link", "Boat");
  await goBack();
  await keys.has("link", "Boat");
  await isHealthy(served);
});

test("everything is taken out of a book", async ({ keys, desk }) => {
  const before = readdirSync(papers.takenOut);
  const served = await desk.own("Atelier", { pick: [papers.takenOut] });
  await keys.open(served);
  await openSettings(keys);
  await keys.use("button", "Choose a folder and start");
  await keys.sees(/^Everything in the book, as it was on/);
  await keys.isAt("button", "Choose a folder and start");
  await keys.to("button", "Show the folder");

  const [made] = readdirSync(papers.takenOut).filter((name) => !before.includes(name));
  expect(readdirSync(join(papers.takenOut, made ?? "none")).join(" ")).toMatch(/Read me/);
});
