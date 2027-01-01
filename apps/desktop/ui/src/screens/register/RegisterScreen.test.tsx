// The register as a person meets it, with a stand-in for the engine.

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, onTestFinished, vi } from "vitest";
import { App } from "../../app/App";
import { addDays, formatDate, today } from "../../format/entry";
import { fakeEngine } from "../../test/fakeEngine";
import { letListsScroll, letRowsGrow } from "../../test/scroll";
import { expectWraps, loadStylesheets } from "../../test/styles";

/** Opens the checking account with its three transactions, and as many more, each a stamp or
 * numbered as `number` says. */
async function openRegister(more = 0, number?: string) {
  const fake = fakeEngine();
  for (let at = 1; at <= more; at++) {
    await fake.engine.dispatch({
      type: "postTransaction",
      date: "2026-11-20",
      description: `Stamp ${at}`,
      ...(number ? { number } : {}),
      splits: [
        { account: "Assets:Checking", quantity: "-1.00" },
        { account: "Expenses:Groceries", quantity: "1.00" },
      ],
    });
  }
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Accounts" }));
  await user.click(await screen.findByRole("link", { name: "Checking" }));
  expect(await screen.findByRole("heading", { name: "Checking", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const rowFor = (description: string) => screen.findByRole("row", { name: new RegExp(description) });

/** The rows of the editor a field is in. */
function editorOf(field: HTMLElement): HTMLElement {
  const body = field.closest("tbody");
  if (!body) {
    throw new Error("The field is not in an editor.");
  }
  return body;
}

/** The line at the bottom for a new transaction. Only it offers earlier descriptions. */
async function newLine(): Promise<HTMLElement> {
  return editorOf(await screen.findByRole("combobox", { name: "Description" }));
}

describe("the register", () => {
  it("lists the account's transactions oldest first, with a running balance", async () => {
    await openRegister();

    const rows = await screen.findAllByRole("row", { name: /Opening deposit|Weekly shop|Dinner/ });
    expect(rows.map((row) => row.querySelector("[data-field='description']")?.textContent)).toEqual(
      // The weekly shop keeps its receipt, which a screen reader is told of.
      ["Opening deposit", "Weekly shop, with 1 document", "Dinner"],
    );
    // The last column is the balance once each transaction is counted.
    expect(rows.map((row) => row.lastElementChild?.textContent)).toEqual([
      "1,634.20",
      "1,580.00",
      "1,500.00",
    ]);
    expect(within(await rowFor("Weekly shop")).getByText("Expenses:Groceries")).toBeVisible();
    // A bank account's columns are money in and money out.
    expect(screen.getByRole("columnheader", { name: "In" })).toBeVisible();
    expect(screen.getByRole("columnheader", { name: "Out" })).toBeVisible();
  });

  it("leads with the balance and the parts of it that are cleared and reconciled", async () => {
    await openRegister();

    expect(screen.getByText("$1,500.00")).toBeVisible();
    expect(screen.getByText("$1,554.20")).toBeVisible();
    expect(screen.getByText("3 transactions")).toBeVisible();
  });

  it("changes a transaction in place: Enter to open it, Enter to save", async () => {
    const { user, dispatched } = await openRegister();

    await user.click(await rowFor("Weekly shop"));
    await user.keyboard("{Enter}");
    const editor = editorOf(await screen.findByDisplayValue("Weekly shop"));
    const out = within(editor).getByRole("textbox", { name: "Out" });
    expect(out).toHaveValue("54.20");

    await user.clear(out);
    await user.type(out, "60{Enter}");

    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "editTransaction",
        id: "t2",
        date: "2026-11-14",
        description: "Weekly shop",
        number: "",
        confirmReconciled: false,
        splits: [
          { id: "t2-b", account: "Assets:Checking", quantity: "-60.00" },
          { id: "t2-a", account: "Expenses:Groceries", quantity: "60.00" },
        ],
      }),
    );
    expect(await screen.findByText("Saved “Weekly shop”")).toBeInTheDocument();
    expect(within(await rowFor("Weekly shop")).getByText("60.00")).toBeVisible();
  });

  it("fills a new line from an earlier transaction with the same description", async () => {
    const { user, dispatched } = await openRegister();
    const line = await newLine();

    await user.type(within(line).getByRole("combobox", { name: "Description" }), "Week");
    expect(await screen.findByRole("option", { name: /Weekly shop/ })).toBeVisible();
    await user.keyboard("{Enter}");

    expect(within(line).getByRole("combobox", { name: "Account" })).toHaveValue(
      "Expenses:Groceries",
    );
    expect(within(line).getByRole("textbox", { name: "Out" })).toHaveValue("54.20");

    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "postTransaction",
          description: "Weekly shop",
          currency: "USD",
          splits: [
            { account: "Assets:Checking", quantity: "-54.20" },
            { account: "Expenses:Groceries", quantity: "54.20" },
          ],
        }),
      ),
    );
    expect(await screen.findByText("Saved “Weekly shop”")).toBeInTheDocument();
  });

  it("takes an account by the start of each part of its name, and works out a sum", async () => {
    const { user, dispatched } = await openRegister();
    const line = await newLine();

    await user.type(within(line).getByRole("combobox", { name: "Description" }), "Market");
    await user.type(within(line).getByRole("combobox", { name: "Account" }), "ex:gr");
    await user.keyboard("{Tab}");
    expect(within(line).getByRole("combobox", { name: "Account" })).toHaveValue(
      "Expenses:Groceries",
    );

    const out = within(line).getByRole("textbox", { name: "Out" });
    await user.type(out, "12.50+3.20");
    await user.tab();
    expect(out).toHaveValue("15.70");

    await user.click(within(line).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "postTransaction",
          description: "Market",
          splits: [
            { account: "Assets:Checking", quantity: "-15.70" },
            { account: "Expenses:Groceries", quantity: "15.70" },
          ],
        }),
      ),
    );
  });

  it("adds an account where none is found, and keeps what was typed", async () => {
    const { user, dispatched } = await openRegister();
    const line = await newLine();
    const field = within(line).getByRole("combobox", { name: "Account" });

    await user.type(within(line).getByRole("combobox", { name: "Description" }), "Vet");
    await user.type(field, "Expenses:Pets");
    expect(screen.getByRole("option", { name: "Add an account named “Pets”" })).toBeVisible();
    await user.keyboard("{Enter}");
    const drawer = within(await screen.findByRole("dialog", { name: "Add an account" }));
    expect(await drawer.findByRole("textbox", { name: "Name" })).toHaveValue("Pets");
    expect(drawer.getByRole("combobox", { name: "Inside" })).toHaveDisplayValue("Expenses");
    expect(drawer.getByRole("combobox", { name: "Type" })).toHaveDisplayValue("Expense");

    // Escape leaves the drawer, and nothing else.
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(field).toHaveFocus());
    expect(field).toHaveValue("Expenses:Pets");
    expect(within(line).getByRole("combobox", { name: "Description" })).toHaveValue("Vet");

    // Moving on with Tab makes nothing.
    await user.keyboard("{ArrowDown}{Tab}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(dispatched).toEqual([]);

    await user.click(field);
    await user.keyboard("{ArrowDown}{Enter}");
    const again = within(await screen.findByRole("dialog", { name: "Add an account" }));
    await user.click(await again.findByRole("button", { name: "Add account" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(dispatched).toEqual([
      {
        type: "createAccount",
        name: "Pets",
        parent: "Expenses",
        kind: "expense",
        commodity: "USD",
        placeholder: false,
      },
    ]);
    await waitFor(() => expect(field).toHaveFocus());

    await user.type(within(line).getByRole("textbox", { name: "Out" }), "45{Enter}");
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "postTransaction",
          description: "Vet",
          splits: [
            { account: "Assets:Checking", quantity: "-45.00" },
            { account: "Expenses:Pets", quantity: "45.00" },
          ],
        }),
      ),
    );
  });

  it("says that an account is closed, takes nothing new, and reopens it in one press", async () => {
    const fake = fakeEngine({ closed: true });
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: "Accounts" }));
    await user.click(await screen.findByRole("checkbox", { name: /^Show closed accounts/ }));
    await user.click(await screen.findByRole("link", { name: "Old savings" }));
    expect(await screen.findByRole("heading", { name: "Old savings", level: 1 })).toBeVisible();

    expect(screen.getByText("This account is closed. Nothing new goes into it.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "New transaction" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Description" })).not.toBeInTheDocument();
    // The list beside it has this one, marked, and not the other closed one.
    const list = within(screen.getByRole("navigation", { name: "Accounts" }));
    expect(list.getByRole("link", { name: /^Old savings\s?Closed/ })).toBeVisible();
    expect(list.queryByRole("link", { name: /Cinema/ })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Reopen account" }));
    expect(await screen.findByText("Old savings is open again.")).toBeVisible();
    expect(fake.dispatched).toEqual([{ type: "reopenAccount", account: "Assets:Old savings" }]);
    expect(await screen.findByRole("button", { name: "New transaction" })).toBeVisible();
    expect(screen.queryByText(/^This account is closed/)).not.toBeInTheDocument();
    // The button pressed is gone, and the keyboard goes on from the one above it.
    await waitFor(() => expect(screen.getByRole("button", { name: "Edit account" })).toHaveFocus());
  });

  it("says what is missing rather than saving", async () => {
    const { user, dispatched } = await openRegister();
    const line = await newLine();

    await user.type(within(line).getByRole("textbox", { name: "Out" }), "10{Enter}");

    expect(await within(line).findByRole("alert")).toHaveTextContent(
      "Choose an account for this amount.",
    );
    expect(within(line).getByRole("combobox", { name: "Account" })).toHaveFocus();
    expect(dispatched).toEqual([]);
  });

  it("steps a date with + and -, and makes it today with t", async () => {
    const { user } = await openRegister();
    const date = within(await newLine()).getByRole("textbox", { name: "Date" });

    await user.click(date);
    await user.keyboard("t");
    expect(date).toHaveValue(formatDate(today(), "en-US"));
    await user.keyboard("+");
    expect(date).toHaveValue(formatDate(addDays(today(), 1), "en-US"));
    await user.keyboard("--");
    expect(date).toHaveValue(formatDate(addDays(today(), -1), "en-US"));
  });

  it("opens every split of a transaction for editing, and says when they do not balance", async () => {
    const { user } = await openRegister();

    await user.click(await rowFor("Weekly shop"));
    await user.keyboard("{Enter}");
    const editor = editorOf(await screen.findByDisplayValue("Weekly shop"));
    await user.click(within(editor).getByRole("button", { name: "Show splits" }));

    expect(within(editor).getByText("Balanced")).toBeVisible();
    const accounts = within(editor).getAllByRole("combobox", { name: "Account" });
    // This account's split, the other one, and an empty one for the next.
    expect(accounts.map((field) => (field as HTMLInputElement).value)).toEqual([
      "Assets:Checking",
      "Expenses:Groceries",
      "",
    ]);
    const ins = within(editor).getAllByRole("textbox", { name: "In" });
    await user.clear(ins[1] as HTMLElement);
    await user.type(ins[1] as HTMLElement, "50");
    expect(within(editor).getByText("Out of balance by 4.20")).toBeVisible();
  });

  it("marks a transaction cleared with Space", async () => {
    const { user, dispatched } = await openRegister();

    await user.click(await rowFor("Weekly shop"));
    await user.keyboard(" ");

    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "setCleared",
        transaction: "t2",
        account: "Assets:Checking",
        cleared: true,
      }),
    );
    expect(await screen.findByText("Marked “Weekly shop” cleared")).toBeInTheDocument();
  });

  it("says so when an undo takes its account away, and leads back to the others", async () => {
    const { user, engine } = await openRegister();
    await user.click(await rowFor("Weekly shop"));
    // The account goes as it would with the undo of adding it, and the row in focus with it.
    await engine.dispatch({ type: "deleteAccount", account: "Assets:Checking" });
    await user.keyboard("{Control>}z{/Control}");

    expect(await screen.findByText(/^This account is no longer in the book/)).toBeVisible();
    const back = screen.getByRole("link", { name: "Back to accounts" });
    await waitFor(() => expect(back).toHaveFocus());
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("heading", { name: "All accounts", level: 1 })).toBeVisible();
  });

  it("asks before changing a transaction that has been reconciled", async () => {
    const { user, dispatched } = await openRegister();

    await user.click(await rowFor("Dinner"));
    await user.keyboard("{Enter}");
    const editor = editorOf(await screen.findByDisplayValue("Dinner"));
    const out = within(editor).getByRole("textbox", { name: "Out" });
    await user.clear(out);
    await user.type(out, "85{Enter}");

    const dialog = await screen.findByRole("alertdialog", {
      name: "Change a reconciled transaction?",
    });
    expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
    await user.click(within(dialog).getByRole("button", { name: "Change it anyway" }));

    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({ type: "editTransaction", id: "t3", confirmReconciled: true }),
      ),
    );
  });

  it("deletes with the Delete key", async () => {
    const { user, dispatched } = await openRegister();

    await user.click(await rowFor("Weekly shop"));
    await user.keyboard("{Delete}");

    await waitFor(() =>
      expect(dispatched).toContainEqual({
        type: "deleteTransaction",
        id: "t2",
        confirmReconciled: false,
      }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("row", { name: /Weekly shop/ })).not.toBeInTheDocument(),
    );
  });

  it("keeps the keyboard in the list when its last transaction goes", async () => {
    const { user } = await openRegister(2);
    await user.click(await rowFor("Stamp 2"));
    await user.keyboard("{Delete}");
    await waitFor(() => expect(screen.queryByRole("row", { name: /Stamp 2/ })).toBeNull());
    await waitFor(async () => expect(await rowFor("Stamp 1")).toHaveFocus());

    // With none left, it is on the line for a new one.
    await user.type(screen.getByRole("searchbox", { name: "Filter transactions" }), "stamp");
    await waitFor(() => expect(screen.queryByRole("row", { name: /Dinner/ })).toBeNull());
    await user.click(await rowFor("Stamp 1"));
    await user.keyboard("{Delete}");
    await waitFor(async () =>
      expect(within(await newLine()).getByRole("textbox", { name: "Date" })).toHaveFocus(),
    );
  });

  it("filters by words, keeping the filter in the address", async () => {
    const { user } = await openRegister();

    await user.type(screen.getByRole("searchbox", { name: "Filter transactions" }), "dinner");

    await waitFor(() =>
      expect(screen.queryByRole("row", { name: /Weekly shop/ })).not.toBeInTheDocument(),
    );
    expect(await rowFor("Dinner")).toBeVisible();
    expect(screen.getByText("Showing 1 of 3")).toBeVisible();
    expect(window.location.hash).toContain("q=dinner");
  });

  it("moves between transactions with the arrow keys", async () => {
    const { user } = await openRegister();

    await user.click(await rowFor("Weekly shop"));
    await user.keyboard("{ArrowUp}");
    expect(await rowFor("Opening deposit")).toHaveFocus();
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(await rowFor("Dinner")).toHaveFocus();
    // Past the last transaction is the line for the next one.
    await user.keyboard("{ArrowDown}");
    expect(within(await newLine()).getByRole("textbox", { name: "Date" })).toHaveFocus();
  });

  it("shows all that a transaction says, on as many lines as that takes", async () => {
    loadStylesheets();
    await openRegister();

    const row = await rowFor("Opening deposit");
    const words = [...row.querySelectorAll(".register-text")].filter((cell) => cell.textContent);
    expect(words.map((cell) => cell.textContent)).toEqual([
      "101",
      expect.stringMatching(/^Opening deposit/),
      "Assets:Cash",
    ]);
    for (const cell of words) {
      expectWraps(cell);
    }
    // So are the accounts in the list beside it, and those to choose from.
    const accounts = document.querySelectorAll(".account-link-name");
    expect(accounts).not.toHaveLength(0);
    for (const name of accounts) {
      expectWraps(name);
    }
    const line = await newLine();
    await userEvent.type(within(line).getByRole("combobox", { name: "Account" }), "groc");
    expectWraps(await screen.findByRole("option", { name: "Expenses:Groceries" }));
  });

  it("gives documents' numbers a column that holds one whole", async () => {
    await openRegister(1, "INV-2026-0012");
    expect(await rowFor("INV-2026-0012")).toBeVisible();
    expect(screen.getByRole("grid")).toHaveClass("register-numbers");
  });

  it("opens at its latest transaction, and stays there as words make rows taller", async () => {
    const grow = letRowsGrow();
    // Sixty-three transactions, and the line for the next.
    let height = 64 * 44;
    letListsScroll(() => height);
    await openRegister(60);
    const list = screen.getByRole("grid").parentElement as HTMLElement;
    const latest = await rowFor("Stamp 60");
    await waitFor(() => expect(list.scrollTop).toBe(64 * 44 - 800));
    // Long after it came to rest there, too.
    await act(() => new Promise<void>((done) => setTimeout(done, 120)));

    height += 66;
    grow(latest.closest("tbody") as HTMLElement, 110);
    await waitFor(() => expect(list.scrollTop).toBe(64 * 44 + 66 - 800));
  });

  it("moves a screenful with Page Down and Page Up, however tall its rows", async () => {
    // The list is 800 pixels tall. From the 28th transaction on, each is 200.
    const height = vi.spyOn(HTMLElement.prototype, "offsetHeight", "get");
    onTestFinished(() => height.mockRestore());
    height.mockImplementation(function (this: HTMLElement) {
      const index = this.dataset.index;
      return index === undefined ? 0 : Number(index) < 27 ? 44 : 200;
    });
    const { user } = await openRegister(29);
    await user.click(await rowFor("Opening deposit"));
    const row = () => Number(document.activeElement?.getAttribute("aria-rowindex")) - 1;
    expect(row()).toBe(1);
    // Eighteen short ones fit, then ten with one tall one, then four tall ones.
    for (const stop of [18, 28, 31]) {
      await user.keyboard("{PageDown}");
      await waitFor(() => expect(row()).toBe(stop));
    }
    // Four tall ones, then one with thirteen short ones above it.
    for (const stop of [28, 15, 1]) {
      await user.keyboard("{PageUp}");
      await waitFor(() => expect(row()).toBe(stop));
    }
  });

  it("keeps who a transaction is with, chosen in its details", async () => {
    const { user, dispatched } = await openRegister();
    // A bank account's register has no column for it.
    expect(screen.queryByRole("columnheader", { name: "With" })).toBeNull();

    await user.click(await rowFor("Weekly shop"));
    await user.keyboard("h");
    const drawer = within(await screen.findByRole("dialog", { name: "Details of “Weekly shop”" }));
    const field = await drawer.findByLabelText("With");
    expect(field).toHaveDisplayValue("No one");
    await waitFor(() =>
      expect(
        within(field).getByRole("option", { name: "Harbor Lane Bakery (made up)" }),
      ).toBeInTheDocument(),
    );
    await user.selectOptions(field, "Harbor Lane Bakery (made up)");
    expect(await drawer.findByText("Saved who it is with.")).toBeVisible();
    expect(
      [...dispatched].reverse().find((command) => command.type === "editTransaction"),
    ).toMatchObject({
      id: "t2",
      date: "2026-11-14",
      description: "Weekly shop",
      contact: "contact-bakery",
      confirmReconciled: false,
      splits: [
        { id: "t2-a", account: "Expenses:Groceries", quantity: "54.20" },
        { id: "t2-b", account: "Assets:Checking", quantity: "-54.20" },
      ],
    });
    await waitFor(() => expect(field).toHaveDisplayValue("Harbor Lane Bakery (made up)"));
  });

  it("shows a transaction's history with H", async () => {
    const { user } = await openRegister();

    await user.click(await rowFor("Weekly shop"));
    await user.keyboard("h");

    const drawer = await screen.findByRole("dialog", { name: "Details of “Weekly shop”" });
    expect(await within(drawer).findByText("Entered")).toBeVisible();
    expect(within(drawer).getByText("Expenses:Groceries: 54.20 USD")).toBeVisible();
    expect(within(drawer).getByText("by Sam on DESK")).toBeVisible();
  });
});

describe("a receivable account's register", () => {
  it("says who each row is with, and what is still open on it", async () => {
    const user = userEvent.setup();
    render(<App engine={fakeEngine({ receivable: true }).engine} />);
    await user.click(await screen.findByRole("link", { name: "Accounts" }));
    await user.click(await screen.findByRole("link", { name: "Accounts receivable" }));
    expect(
      await screen.findByRole("heading", { name: "Accounts receivable", level: 1 }),
    ).toBeVisible();
    expect(screen.getByRole("columnheader", { name: "With" })).toBeVisible();
    expect(screen.getByRole("columnheader", { name: "Still open" })).toBeVisible();

    // The invoice: 850.00 of which 350.00 is still open.
    const invoice = within(await rowFor("Design work"));
    expect(invoice.getByRole("link", { name: "Harbor Lane Bakery (made up)" })).toHaveAttribute(
      "href",
      "/#/business/contact/contact-bakery",
    );
    expect(invoice.getByText("350.00")).toBeVisible();
    // The payment towards it is set against it in full: nothing open is shown.
    const payment = within(await rowFor("01/14/2027"));
    expect(payment.getByRole("link", { name: "Harbor Lane Bakery (made up)" })).toBeVisible();
    expect(payment.queryByText("0.00")).toBeNull();
  });
});

describe("the book's history", () => {
  it("lists everything done to the book, newest first", async () => {
    const fake = fakeEngine();
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);

    await user.click(await screen.findByRole("link", { name: "History" }));

    expect(await screen.findByRole("heading", { name: "History", level: 1 })).toBeVisible();
    const rows = within(screen.getByRole("table", { name: "Changes to this book" })).getAllByRole(
      "row",
    );
    expect(rows[1]).toHaveTextContent("Post transaction “Weekly shop”");
    expect(rows[2]).toHaveTextContent("Create book “Household”");
  });
});

describe("importing from GnuCash", () => {
  it("opens the imported book and reports what came across", async () => {
    const fake = fakeEngine({ open: false });
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);

    await user.click(await screen.findByRole("button", { name: "Import from GnuCash" }));
    const form = within(await screen.findByRole("dialog", { name: "Import from GnuCash" }));
    await form.findByText("C:\\Users\\Sam\\Grev");
    await user.click(form.getByRole("button", { name: "Import it" }));

    const report = await screen.findByRole("dialog", { name: "Imported household.gnucash" });
    expect(within(report).getByText("9 accounts and 3 transactions came across.")).toBeVisible();
    expect(
      within(report).getByText(
        "Every account’s balance was checked against the file, and all 9 match exactly.",
      ),
    ).toBeVisible();
    expect(within(report).getByText("12 prices and exchange rates came across.")).toBeVisible();
    expect(
      within(report).getByText(
        "3 lots came across: each sale takes the shares it took in GnuCash.",
      ),
    ).toBeVisible();
    expect(
      within(report).getByText(
        "2 gains GnuCash posted on their own, kept and joined to their sales; Grev works out each sale’s gain from its lots",
      ),
    ).toBeVisible();
    // Its business records: how many came across, and what Grev keeps in its own way.
    expect(
      within(report).getByText("6 contacts came across, for the Business screen."),
    ).toBeVisible();
    expect(
      within(report).getByText(
        "10 invoices, bills and other business documents came across, with what is still open on each.",
      ),
    ).toBeVisible();
    expect(
      within(report).getByText(
        "1 tax kept for past documents only: Grev cannot charge a fixed amount, or take a percentage off, on new ones",
      ),
    ).toBeVisible();
    expect(within(report).getByText("Recycling fees")).toBeVisible();

    const [close] = within(report).getAllByRole("button", { name: "Close" });
    await user.click(close as HTMLElement);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("heading", { name: "Overview", level: 1 })).toBeVisible();
  });

  it("saves every row the filter keeps as a CSV file, in the register's own columns", async () => {
    const { user, saved } = await openRegister();

    await user.click(screen.getByRole("button", { name: "Export" }));
    await user.click(await screen.findByRole("menuitem", { name: "CSV file" }));
    expect(
      await screen.findByText(`Saved C:\\Users\\Sam\\Documents\\Checking ${today()}.csv`),
    ).toBeVisible();

    const report = saved[0]?.query.report;
    expect(saved[0]?.query.format).toBe("csv");
    expect(report?.title).toBe("Checking");
    expect(report?.columns.map((column) => column.head)).toEqual([
      "Date",
      "No.",
      "Description",
      "Account",
      "Status",
      "In",
      "Out",
      "Balance",
    ]);
    expect(report?.rows.map((row) => row.cells[2]?.text)).toEqual([
      "Opening deposit",
      "Weekly shop",
      "Dinner",
    ]);
    const shop = report?.rows[1];
    const day = shop?.cells[0]?.date ?? "";
    expect(shop?.cells[0]?.text).toBe(formatDate(day, "en-US"));
    expect(shop?.cells[4]?.text).toBe("");
    expect(shop?.cells[5]?.text).toBe("");
    // Money out of a bank account is in the negative colour, as on screen, and unsigned.
    expect(shop?.cells[6]).toMatchObject({
      text: "54.20",
      negative: true,
      amount: { value: "54.20" },
    });
    expect(shop?.cells[7]).toMatchObject({ text: "1,580.00", amount: { value: "1580.00" } });
  });
});
