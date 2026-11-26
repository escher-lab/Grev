// The register as a person meets it, with a stand-in for the engine.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { addDays, formatDate, today } from "../../format/entry";
import { fakeEngine } from "../../test/fakeEngine";

async function openRegister() {
  const fake = fakeEngine();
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
        "2 gains GnuCash posted on their own, kept and joined to their sales; Books works out each sale’s gain from its lots",
      ),
    ).toBeVisible();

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
