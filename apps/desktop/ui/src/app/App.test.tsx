// The interface as a person meets it, with a stand-in for the engine.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import LICENCE from "../../../../../LICENSE?raw";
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

  it("leaves closed accounts out, says how many there are, and shows them when asked", async () => {
    const { user } = await openAccounts({ closed: true });
    const count = () => screen.getByRole("heading", { level: 1 }).nextElementSibling;

    expect(await waitFor(() => rowFor("Checking"))).toBeVisible();
    expect(screen.queryByText("Old savings")).not.toBeInTheDocument();
    expect(count()).toHaveTextContent("6 accounts");
    // Money was spent through one of them, so the groups come to more than what is shown.
    expect(
      screen.getByText(/^2 closed accounts are not shown\. What went through them/),
    ).toBeVisible();

    await user.click(screen.getByRole("checkbox", { name: "Show closed accounts (2)" }));
    expect(within(await waitFor(() => rowFor("Old savings"))).getByText("Closed")).toBeVisible();
    expect(within(rowFor("Cinema")).getByText("36.00")).toBeVisible();
    expect(within(rowFor("Checking")).queryByText("Closed")).not.toBeInTheDocument();
    expect(count()).toHaveTextContent("8 accounts");
    expect(screen.queryByText(/not shown/)).not.toBeInTheDocument();
    expect(window.location.hash).toContain("closed=1");

    // Of one kind, only those of that kind are counted.
    await user.click(screen.getByRole("button", { name: /^Expenses/ }));
    expect(await screen.findByRole("checkbox", { name: "Show closed accounts (1)" })).toBeChecked();
    await user.click(screen.getByRole("button", { name: /^Liabilities/ }));
    await waitFor(() => expect(screen.queryByRole("checkbox")).not.toBeInTheDocument());
  });

  it("says when a search finds only closed accounts, and shows them", async () => {
    const { user } = await openAccounts({ closed: true });

    await user.type(await screen.findByRole("searchbox", { name: "Search accounts" }), "cinema");
    expect(await screen.findByRole("heading", { name: "No accounts match" })).toBeVisible();
    expect(screen.getByText("A closed account matches.")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Show closed accounts (2)" }));
    expect(await waitFor(() => rowFor("Cinema"))).toBeVisible();
  });

  it("offers to add an account where there are none of a kind", async () => {
    const { user } = await openAccounts();

    await user.click(await screen.findByRole("button", { name: /^Equity/ }));
    const none = await screen.findByRole("heading", { name: "No accounts yet" });
    const card = within(none.parentElement as HTMLElement);
    expect(card.getByText("There are none of this kind.")).toBeVisible();

    await user.click(card.getByRole("button", { name: "Add account" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Add an account" }));
    expect(await drawer.findByRole("combobox", { name: "Type" })).toHaveDisplayValue("Equity");
  });
});

describe("undo and redo", () => {
  it("says what Undo would reverse, sends the command, and announces the result", async () => {
    const { user, dispatched } = await openApp();
    const undo = await screen.findByRole("button", { name: "Undo" });
    const redo = screen.getByRole("button", { name: "Redo" });
    await waitFor(() => expect(undo).not.toHaveAttribute("aria-disabled"));

    expect(undo).toHaveAccessibleDescription("Undo: Post transaction “Weekly shop”");
    expect(redo).toHaveAttribute("aria-disabled", "true");
    await user.click(redo);
    expect(dispatched).toEqual([]);

    await user.click(undo);

    expect(await screen.findByText("Undone: Post transaction “Weekly shop”")).toBeInTheDocument();
    expect(dispatched).toEqual([{ type: "undo" }]);
    await waitFor(() => expect(redo).not.toHaveAttribute("aria-disabled"));
    // Nothing is left to undo, and the keyboard is still where it was.
    expect(undo).toHaveAttribute("aria-disabled", "true");
    expect(undo).toHaveAccessibleDescription("Nothing to undo");
    expect(undo).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(dispatched).toEqual([{ type: "undo" }]);
  });

  it("answers Ctrl+Z and Ctrl+Y, but leaves them alone inside a text field", async () => {
    const { user, dispatched } = await openAccounts();
    const canPress = (name: string) =>
      waitFor(() =>
        expect(screen.getByRole("button", { name })).not.toHaveAttribute("aria-disabled"),
      );
    await canPress("Undo");

    await user.click(screen.getByRole("searchbox", { name: "Search accounts" }));
    await user.keyboard("{Control>}z{/Control}");
    expect(dispatched).toEqual([]);

    await user.click(screen.getByRole("heading", { name: "All accounts" }));
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(dispatched).toEqual([{ type: "undo" }]));

    await canPress("Redo");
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

  it("starts a new book from a name, a currency and the accounts to begin with", async () => {
    const { user, places } = await openApp({ open: false });

    await user.click(await screen.findByRole("button", { name: "Start a new book" }));
    const dialog = await screen.findByRole("dialog", { name: "Start a new book" });

    await user.type(within(dialog).getByRole("textbox", { name: "Name" }), "Workshop");
    await user.selectOptions(within(dialog).getByRole("combobox", { name: "Currency" }), "GBP");
    // A household's, unless another is chosen; what each has can be seen first.
    expect(within(dialog).getByRole("radio", { name: /^For a household/ })).toBeChecked();
    expect(await within(dialog).findByText("See the 2 accounts for a household")).toBeVisible();
    await user.click(within(dialog).getByRole("radio", { name: /^For a small business/ }));
    await user.click(await within(dialog).findByText("See the 2 accounts for a small business"));
    expect(within(dialog).getByText("Accounts receivable")).toBeVisible();
    // It goes where books are kept, unless another place is chosen for it.
    expect(await within(dialog).findByText("C:\\Users\\Sam\\Grev")).toBeVisible();
    await user.click(within(dialog).getByRole("button", { name: "Create the book" }));

    await waitFor(() =>
      expect(places.asked).toEqual([
        [
          "createBook",
          { name: "Workshop", currency: "GBP", chart: "business" },
          "C:\\Users\\Sam\\Grev",
        ],
      ]),
    );
    expect(await screen.findByRole("heading", { name: "Overview", level: 1 })).toBeVisible();
    await user.click(screen.getByRole("link", { name: "Accounts" }));
    expect(await screen.findByText("Workshop, kept in USD")).toBeVisible();
  });

  it("starts a new book with no accounts where none are wanted", async () => {
    const { user, places } = await openApp({ open: false });

    await user.click(await screen.findByRole("button", { name: "Start a new book" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Start a new book" }));
    await user.type(dialog.getByRole("textbox", { name: "Name" }), "Workshop");
    await user.click(dialog.getByRole("radio", { name: /^No accounts yet/ }));
    expect(dialog.queryByText(/^See the/)).not.toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Create the book" }));

    await waitFor(() =>
      expect(places.asked).toEqual([
        ["createBook", { name: "Workshop", currency: "USD" }, "C:\\Users\\Sam\\Grev"],
      ]),
    );
  });

  it("says which version it is and under which licence, with the licence in full", async () => {
    const { user } = await openApp({ open: false });

    await user.click(await screen.findByRole("button", { name: "About Grev" }));
    const about = within(await screen.findByRole("dialog", { name: "About Grev" }));

    expect(about.getByText(/^Version \d+\.\d+\.\d+$/)).toBeVisible();
    expect(about.getByText(/Copyright © 2026 Escher Labs/)).toBeVisible();
    expect(about.getByText(/GNU General Public License, version 3 or/)).toBeVisible();
    expect(about.getByText(/^It comes with no warranty/)).toBeVisible();
    expect(about.getByText("Its source code is at github.com/escher-lab/Grev.")).toBeVisible();
    // Set in paragraphs, but with every letter of the file that goes with the code.
    const licence = about.getByRole("region", { name: "The licence in full" });
    const letters = (text: string | null) => text?.replace(/\s+/g, "");
    expect(letters(licence.textContent)).toBe(letters(`The licence in full${LICENCE}`));
    const title = { name: "15. Disclaimer of Warranty.", level: 4 };
    expect(within(licence).getByRole("heading", title)).toBeVisible();

    // Long, so it can be reached and scrolled by keyboard alone, after the parts folded away above it.
    for (let stops = 0; stops < 20 && document.activeElement !== licence; stops += 1) {
      await user.tab();
    }
    expect(licence).toHaveFocus();

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});

describe("the keyboard's place", () => {
  const isAt = (name: string) =>
    waitFor(() => expect(screen.getByRole("heading", { name, level: 1 })).toHaveFocus());

  it("is the top of the next page once a link has been followed", async () => {
    const { user } = await openAccounts();

    (await screen.findByRole("link", { name: "Checking" })).focus();
    await user.keyboard("{Enter}");

    await isAt("Checking");
  });

  it("is the top of what comes next once a book is closed, and once one is opened", async () => {
    const { user } = await openApp();

    (await screen.findByRole("button", { name: "More" })).focus();
    await user.keyboard("{Enter}");
    (await screen.findByRole("menuitem", { name: "Close book" })).focus();
    await user.keyboard("{Enter}");
    await isAt("Open a book or start a new one");

    screen.getByRole("button", { name: "Open a book" }).focus();
    await user.keyboard("{Enter}");
    await isAt("Overview");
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
