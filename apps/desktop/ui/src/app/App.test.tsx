// The interface as a person meets it, with a stand-in for the engine.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { fakeEngine } from "../test/fakeEngine";
import { App } from "./App";

async function openApp(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  render(<App engine={fake.engine} />);
  return { ...fake, user: userEvent.setup() };
}

/** The book opened at its accounts, one step on from the Overview it opens on. */
async function openAccounts(options: Parameters<typeof fakeEngine>[0] = {}) {
  const opened = await openApp(options);
  await opened.user.click(await screen.findByRole("link", { name: "Accounts" }));
  await screen.findByRole("heading", { name: "All accounts", level: 1 });
  return opened;
}

function rowFor(name: string): HTMLElement {
  const row = screen.getByText(name, { selector: ".account-name" }).closest("tr");
  if (!row) {
    throw new Error(`There is no row for ${name}.`);
  }
  return row;
}

describe("an open book", () => {
  it("leads with the headline figures, then lists every account", async () => {
    await openAccounts();

    expect(await screen.findByRole("heading", { name: "All accounts", level: 1 })).toBeVisible();
    expect(screen.getByText("$1,370.00")).toBeVisible();
    expect(screen.getByText("$1,450.00")).toBeVisible();
    expect(screen.getByText("$80.00")).toBeVisible();

    const table = screen.getByRole("table", { name: "Chart of accounts" });
    expect(within(table).getAllByRole("row")).toHaveLength(10);
    expect(within(rowFor("Checking")).getByText("1,500.00")).toBeVisible();
    expect(within(rowFor("Checking")).getByText("1010")).toBeVisible();
  });

  it("brackets a negative balance and reads it aloud as minus", async () => {
    await openAccounts();
    const cash = await waitFor(() => rowFor("Cash"));

    expect(within(cash).getByText("(50.00)")).toHaveAttribute("aria-hidden", "true");
    expect(within(cash).getByText("minus 50.00")).toBeInTheDocument();
  });

  it("names the currency of an account held in another one, and says when figures are left out", async () => {
    await openAccounts();

    expect(
      within(await waitFor(() => rowFor("Euro account"))).getByText("100.00 EUR"),
    ).toBeVisible();
    // Dollars and euros cannot be added, so the group above them shows no total.
    expect(within(rowFor("Assets")).getByText("Mixed currencies")).toBeVisible();
    expect(
      screen.getByText(
        "1 account is left out of these figures, with no price or rate to convert by.",
      ),
    ).toBeVisible();
  });

  it("filters by kind from the sidebar and keeps the choice in the address", async () => {
    const { user } = await openAccounts();

    await user.click(await screen.findByRole("button", { name: /^Expenses/ }));

    expect(await screen.findByRole("heading", { name: "Expenses", level: 1 })).toBeVisible();
    expect(screen.queryByText("Checking")).not.toBeInTheDocument();
    expect(rowFor("Groceries")).toBeVisible();
    expect(window.location.hash).toContain("kind=expense");
    expect(screen.getByRole("button", { name: /^Expenses/ })).toHaveAttribute(
      "aria-current",
      "true",
    );
  });

  it("searches by name, showing each match under its group", async () => {
    const { user } = await openAccounts();

    await user.type(await screen.findByRole("searchbox", { name: "Search accounts" }), "dining");

    await waitFor(() => expect(screen.queryByText("Groceries")).not.toBeInTheDocument());
    expect(rowFor("Dining out")).toBeVisible();
    expect(rowFor("Expenses")).toBeVisible();
    expect(window.location.hash).toContain("q=dining");
  });

  it("offers to clear a search that matches nothing", async () => {
    const { user } = await openAccounts();

    await user.type(await screen.findByRole("searchbox", { name: "Search accounts" }), "zzz");
    expect(await screen.findByRole("heading", { name: "No accounts match" })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Clear search" }));
    expect(await waitFor(() => rowFor("Checking"))).toBeVisible();
  });

  it("folds and unfolds a group", async () => {
    const { user } = await openAccounts();

    await user.click(await screen.findByRole("button", { name: "Hide the accounts in Assets" }));
    expect(screen.queryByText("Checking")).not.toBeInTheDocument();
    expect(rowFor("Groceries")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Show the accounts in Assets" }));
    expect(rowFor("Checking")).toBeVisible();
  });
});

describe("undo and redo", () => {
  it("says what Undo would reverse, sends the command, and announces the result", async () => {
    const { user, dispatched } = await openApp();
    const undo = await screen.findByRole("button", { name: "Undo" });
    await waitFor(() => expect(undo).toBeEnabled());

    expect(undo).toHaveAccessibleDescription("Undo: Post transaction “Weekly shop”");
    expect(screen.getByRole("button", { name: "Redo" })).toBeDisabled();

    await user.click(undo);

    expect(await screen.findByText("Undone: Post transaction “Weekly shop”")).toBeInTheDocument();
    expect(dispatched).toEqual([{ type: "undo" }]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Redo" })).toBeEnabled());
    expect(screen.getByRole("button", { name: "Undo" })).toBeDisabled();
  });

  it("answers Ctrl+Z and Ctrl+Y, but leaves them alone inside a text field", async () => {
    const { user, dispatched } = await openAccounts();
    await waitFor(() => expect(screen.getByRole("button", { name: "Undo" })).toBeEnabled());

    await user.click(screen.getByRole("searchbox", { name: "Search accounts" }));
    await user.keyboard("{Control>}z{/Control}");
    expect(dispatched).toEqual([]);

    await user.click(screen.getByRole("heading", { name: "All accounts" }));
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(dispatched).toEqual([{ type: "undo" }]));

    await waitFor(() => expect(screen.getByRole("button", { name: "Redo" })).toBeEnabled());
    await user.keyboard("{Control>}y{/Control}");
    await waitFor(() => expect(dispatched).toEqual([{ type: "undo" }, { type: "redo" }]));
  });
});

describe("with no book open", () => {
  it("offers to open a book or start one", async () => {
    await openApp({ open: false });

    expect(
      await screen.findByRole("heading", { name: "Open a book or start a new one" }),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Start a new book" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Open a book" })).toBeVisible();
  });

  it("opens the book the reader picks", async () => {
    const { user } = await openApp({ open: false });

    await user.click(await screen.findByRole("button", { name: "Open a book" }));

    // A book opens on the Overview.
    expect(await screen.findByRole("heading", { name: "Overview", level: 1 })).toBeVisible();
  });

  it("starts a new book from a name, a currency and a choice of chart", async () => {
    const { user, created } = await openApp({ open: false });

    await user.click(await screen.findByRole("button", { name: "Start a new book" }));
    const dialog = await screen.findByRole("dialog", { name: "Start a new book" });

    await user.type(within(dialog).getByRole("textbox", { name: "Name" }), "Workshop");
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Currency" }), "GBP");
    await user.click(
      within(dialog).getByRole("checkbox", { name: "Start with a household chart of accounts" }),
    );
    await user.click(within(dialog).getByRole("button", { name: "Choose a folder and create" }));

    await waitFor(() =>
      expect(created).toEqual([{ name: "Workshop", currency: "GBP", starterAccounts: false }]),
    );
    expect(await screen.findByRole("heading", { name: "Overview", level: 1 })).toBeVisible();
    await user.click(screen.getByRole("link", { name: "Accounts" }));
    expect(await screen.findByText("Workshop, kept in USD")).toBeVisible();
  });
});

describe("a change made elsewhere", () => {
  it("makes the screen ask the engine again", async () => {
    const { engine, announceChange } = await openAccounts();

    let asked = 0;
    const accounts = engine.accounts.bind(engine);
    engine.accounts = () => {
      asked += 1;
      return accounts();
    };
    announceChange();

    await waitFor(() => expect(asked).toBe(1));
  });
});
