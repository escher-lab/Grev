// Checking a book as a person meets it, with a stand-in for the engine, and the words for every
// kind of problem the engine knows. The kinds, and what is said of each, are read from the engine,
// so that a new one without words fails here.

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import lots from "../../../../../../crates/grev-app/src/invest/holdings.rs?raw";
import told from "../../../../../../crates/grev-app/tests/backups.rs?raw";
import kinds from "../../../../../../crates/grev-store/src/verify.rs?raw";
import { App } from "../../app/App";
import type { BookCheckView, ProblemGroup } from "../../engine";
import { createI18n, type Translate } from "../../i18n";
import { fakeEngine } from "../../test/fakeEngine";
import { describeProblem, KINDS } from "./problems";

const i18n = createI18n();
const t: Translate = (id, values) => i18n._(id, values);

const GRAVE: BookCheckView = {
  healthy: false,
  transactions: 3,
  documents: 2,
  problems: [
    {
      code: "verify.unbalanced",
      count: 22,
      examples: [
        {
          message: "a transaction does not balance",
          details: {
            date: "2026-11-14",
            description: "Weekly shop",
            imbalance: "-1.00",
            code: "USD",
          },
        },
        {
          message: "a transaction does not balance",
          details: { date: "2026-11-15", description: "", imbalance: "2.50", code: "USD" },
        },
      ],
    },
    {
      code: "verify.original_missing",
      count: 1,
      examples: [
        {
          message: "an original is missing",
          details: { file_name: "boiler.pdf", title: "Boiler manual", at: "2026-11-15T10:00:00Z" },
        },
      ],
    },
  ],
};

async function openCheck(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  window.location.hash = "#/settings";
  render(<App engine={fake.engine} />);
  await screen.findByRole("heading", { name: "Settings", level: 1 });
  return { ...fake, user };
}

const book = () => within(screen.getByRole("region", { name: "This book" }));

describe("checking a book", () => {
  it("says what was checked when nothing is wrong", async () => {
    const { user } = await openCheck();

    await user.click(book().getByRole("button", { name: "Check this book" }));

    expect(
      await book().findByText(/^Nothing is wrong\. 3 transactions and 2 documents were checked on/),
    ).toBeVisible();
    expect(book().getByRole("button", { name: "Check it again" })).toBeVisible();
  });

  it("goes on while other pages are open, and says how far it has got", async () => {
    let finish = () => {};
    const { user, backups } = await openCheck({
      backups: {
        holds: {
          checkBook: new Promise((resolve) => {
            finish = resolve;
          }),
        },
      },
    });
    await user.click(book().getByRole("button", { name: "Check this book" }));
    // There is nothing to count until it comes to the documents.
    expect(
      await book().findByRole("progressbar", { name: "Checking the book" }),
    ).not.toHaveAttribute("value");
    // Pressed again it does nothing, but it keeps the focus.
    await user.click(book().getByRole("button", { name: "Check this book" }));
    expect(book().getByRole("button", { name: "Check this book" })).toHaveFocus();

    await user.click(screen.getByRole("link", { name: "Accounts" }));
    await screen.findByRole("heading", { name: "All accounts", level: 1 });
    await user.click(screen.getByRole("button", { name: "More" }));
    await user.click(await screen.findByRole("menuitem", { name: "Settings" }));
    await screen.findByRole("heading", { name: "Settings", level: 1 });
    act(() => backups.announceChecked({ done: 3, all: 8 }));

    const bar = book().getByRole("progressbar", { name: "Checking its documents" });
    expect(bar).toHaveAttribute("value", "3");
    expect(bar).toHaveAttribute("max", "8");
    expect(book().getByText("3 of 8")).toBeVisible();
    await act(async () => finish());
    expect(await book().findByText(/^Nothing is wrong\./)).toBeVisible();
    expect(backups.asked).toEqual([["checkBook"]]);
  });

  it("is stopped when asked to be, which is no failure", async () => {
    const { user } = await openCheck({
      backups: { holds: { checkBook: new Promise(() => {}) } },
    });
    await user.click(book().getByRole("button", { name: "Check this book" }));
    await user.click(await book().findByRole("button", { name: "Stop checking" }));

    expect(await book().findByText("The check was stopped before it was finished.")).toBeVisible();
    expect(book().queryByRole("alert")).not.toBeInTheDocument();
    expect(book().getByRole("button", { name: "Check this book" })).toBeVisible();
    // The button that was pressed has gone, and the focus stays in the section.
    await waitFor(() => expect(book().getByRole("heading", { name: "This book" })).toHaveFocus());
  });

  it("says why it could not be done", async () => {
    const { user, backups } = await openCheck();
    backups.refusals.checkBook = {
      code: "store.io",
      message: "io",
      details: { file: "C:\\Books\\Household\\book.db", reason: "denied" },
    };
    await user.click(book().getByRole("button", { name: "Check this book" }));

    expect(await book().findByRole("alert")).toHaveTextContent(
      "Grev is not allowed to use C:\\Books\\Household\\book.db.",
    );
  });

  it("names each kind of problem once, with what to do and where it is", async () => {
    const { user } = await openCheck({ backups: { check: GRAVE } });
    await user.click(book().getByRole("button", { name: "Check this book" }));

    expect(
      await book().findByText(/^Something is wrong with this book, as checked on/),
    ).toBeVisible();
    const unbalanced = book()
      .getByRole("heading", { name: "22 transactions do not balance", level: 3 })
      .closest("li");
    expect(unbalanced).toHaveTextContent("Open the transaction and correct it, or go back");
    expect(
      within(unbalanced as HTMLElement)
        .getAllByRole("listitem")
        .map((item) => item.textContent),
    ).toEqual([
      "11/14/2026, “Weekly shop”: out by minus 1.00 USD",
      "11/15/2026: out by 2.50 USD",
      "and 20 more",
    ]);
    expect(
      book().getByRole("heading", { name: "A document’s file is missing", level: 3 }),
    ).toBeVisible();
    expect(book().getByText("Boiler manual (boiler.pdf)")).toBeVisible();

    await user.click(book().getByRole("button", { name: "Go back to an earlier copy" }));
    expect(await screen.findByRole("dialog", { name: "Go back to an earlier copy" })).toBeVisible();
  });

  it("offers no going back where nothing is broken", async () => {
    const { user } = await openCheck({
      backups: { check: { ...GRAVE, problems: GRAVE.problems.slice(1) } },
    });
    await user.click(book().getByRole("button", { name: "Check this book" }));

    expect(
      await book().findByText(/^The book is whole, but something in it needs a look/),
    ).toBeVisible();
    expect(
      book().queryByRole("button", { name: "Go back to an earlier copy" }),
    ).not.toBeInTheDocument();
  });

  it("forgets what it found once the book is taken back", async () => {
    const { user } = await openCheck({ backups: { check: GRAVE } });
    await user.click(book().getByRole("button", { name: "Check this book" }));
    await user.click(await book().findByRole("button", { name: "Go back to an earlier copy" }));
    const drawer = within(await screen.findByRole("dialog"));
    await user.click(drawer.getByRole("button", { name: /^Go back to Dec 20, 2026/ }));
    const said = await screen.findByRole("dialog", {
      name: "The book is back to an earlier copy",
    });
    await user.click(within(said).getAllByRole("button", { name: "Close" })[0] as HTMLElement);

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(book().queryByText(/^Something is wrong/)).not.toBeInTheDocument();
    expect(book().getByRole("button", { name: "Check this book" })).toBeVisible();
  });
});

/** Every kind of problem there is, by its code without what comes before the dot. */
const codes = [kinds, lots].flatMap((source) =>
  Array.from(source.matchAll(/"verify\.([a-z_]+)"/g), (found) => found[1] ?? ""),
);

/** What the engine tells of each kind, by the table its own test goes by. */
const particulars = new Map(
  Array.from(told.matchAll(/"verify\.([a-z_]+)",\s*&\[([^\]]*)\]/g), (found) => [
    found[1] ?? "",
    Array.from((found[2] ?? "").matchAll(/"([a-z_]+)"/g), (name) => name[1] ?? ""),
  ]),
);
// What a change was about is told as well, where it was about something with a name.
for (const name of ["history_altered", "history_unlinked", "history_unsealed"]) {
  particulars.get(name)?.push("detail");
}
// The lots are worked out from a sound book, and have a test of their own.
particulars.set("lots_out_of_step", ["account", "kept", "actual", "code"]);

const VALUES: Record<string, string> = {
  account: "Assets:Checking",
  actual: "1234.50",
  at: "2026-12-20T17:00:00Z",
  code: "USD",
  command: "transaction.post",
  currency: "USD",
  date: "2026-12-20",
  description: "Corner Grocer",
  detail: "Corner Grocer",
  file_name: "receipt.pdf",
  imbalance: "-1.00",
  kept: "-10.00",
  month: "2026-12",
  name: "Harbor Lane Bakery (made up)",
  number: "INV-2026-0007",
  of: "ACME",
  refers_to: "txn",
  seq: "3",
  series: "Invoices",
  source: "oracle",
  table: "statement",
};

const groupOf = (name: string, count: number, names: readonly string[]): ProblemGroup => ({
  code: `verify.${name}`,
  count,
  examples: [
    {
      message: "For logs",
      details: Object.fromEntries(names.map((key) => [key, VALUES[key] ?? `no value for ${key}`])),
    },
  ],
});

describe("the kinds of problem in words", () => {
  it("are read from the engine", () => {
    expect(codes).toHaveLength(25);
    expect(new Set(codes)).toEqual(new Set(Object.keys(KINDS)));
    expect(new Set(particulars.keys())).toEqual(new Set(codes));
  });

  it.each(codes)("%s says what it is, what to do, and where", (name) => {
    const given = particulars.get(name) ?? [];
    // Nothing is needed that the engine does not tell.
    expect(given).toEqual(expect.arrayContaining([...(KINDS[name]?.needs ?? [])]));
    for (const count of [1, 2]) {
      const said = describeProblem(t, groupOf(name, count, given), "en-US");
      for (const words of [said.title, said.advice, ...said.places]) {
        expect(words).not.toBe("");
        expect(words).not.toMatch(/[{}#]|undefined|verify\.|problem\.|no value|“”|For logs/);
        // Dates and figures are written as the reader writes them.
        expect(words).not.toMatch(/2026-12|1234\.50|-10\.00/);
      }
      expect(said.places).toHaveLength(name === "open_change_set" ? 0 : 1);
      expect(said.more).toBe(count - 1);
    }
  });

  it("fall back to the engine's own where something could not be read", () => {
    const said = describeProblem(t, groupOf("unbalanced", 1, ["date"]), "en-US");
    expect(said.places).toEqual(["For logs"]);
  });

  it("make do with the engine's own for a kind they do not know", () => {
    const said = describeProblem(t, groupOf("made_up", 2, []), "en-US");
    expect(said).toEqual({
      grave: true,
      title: "2 things that this version of Grev has no words for",
      advice: "",
      places: ["For logs"],
      more: 1,
    });
  });
});
