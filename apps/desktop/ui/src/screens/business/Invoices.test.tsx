// Business documents as a person meets them, with a stand-in for the engine: the Sales and
// Purchases lists, a draft written line by line from the keyboard and issued, a new invoice
// started, and Undo asking before it takes back a document that went out. Every name and
// figure is made up.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";
import { letScroll } from "../../test/scroll";
import { columnsWithoutWidth, loadStylesheets } from "../../test/styles";

async function openSales(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Business" }));
  expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const lastOf = (dispatched: { type: string }[], type: string) =>
  [...dispatched].reverse().find((command) => command.type === type);

/** A tile's value, by its label. */
function tile(label: string): HTMLElement {
  const found = screen.getByText(label, { selector: ".label" }).closest(".tile");
  if (!(found instanceof HTMLElement)) {
    throw new Error(`no tile ${label}`);
  }
  return found;
}

describe("sales", () => {
  it("lead with what is owed and overdue, and list each document with its status", async () => {
    await openSales();
    const table = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    expect(within(tile("Owed to you")).getByText("$950.00")).toBeVisible();
    // Every document is in dollars, so no amount leaves any out.
    expect(within(tile("Owed to you")).queryByText(/^Not counting/)).toBeNull();
    expect(within(tile("Overdue")).getByText("$100.00")).toBeVisible();
    expect(within(tile("Overdue")).getByText("On 1 invoice")).toBeVisible();
    expect(within(tile("Drafts")).getByText("1")).toBeVisible();

    // Each status is an icon and a word, never colour alone.
    const late = within(table.getByRole("row", { name: /INV-2026-0007/ }));
    expect(late.getByText("Overdue")).toBeVisible();
    // Its total, and all of it still open.
    expect(late.getAllByText("100.00")).toHaveLength(2);
    const current = within(table.getByRole("row", { name: /INV-2027-0001/ }));
    expect(current.getByText("Issued")).toBeVisible();
    const draft = within(table.getByRole("row", { name: /not yet numbered/ }));
    expect(draft.getByText("Draft")).toBeVisible();
    // A draft is owed nothing until it is issued: its total, and nothing still open.
    expect(draft.getAllByText("59.97")).toHaveLength(1);
  });

  it("show only what is overdue, under the same figures", async () => {
    const { user, queried } = await openSales();
    const table = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    await user.selectOptions(screen.getByLabelText("Showing"), "Overdue");
    await waitFor(() => expect(table.queryByRole("row", { name: /INV-2027-0001/ })).toBeNull());
    const late = within(table.getByRole("row", { name: /INV-2026-0007/ }));
    expect(late.getByText("Overdue")).toBeVisible();
    // A draft is not yet owed.
    expect(table.queryByRole("row", { name: /not yet numbered/ })).toBeNull();
    const asked = queried.flatMap((one) => (one.type === "invoices" ? [one] : []));
    expect(asked.at(-1)).toMatchObject({ side: "sales", overdue: true, offset: 0 });
    expect(asked.at(-1)?.state).toBeUndefined();
    // The figures are of every document, however the list is narrowed.
    expect(within(tile("Owed to you")).getByText("$950.00")).toBeVisible();
    expect(within(tile("Overdue")).getByText("On 1 invoice")).toBeVisible();

    // A quote is never owed, so never overdue: quotes are listed in every state.
    await user.click(screen.getByRole("button", { name: "Quotes" }));
    await waitFor(() => expect(screen.getByLabelText("Showing")).toHaveValue(""));
    const showing = within(screen.getByLabelText("Showing"));
    expect(showing.queryByRole("option", { name: "Overdue" })).toBeNull();
    // Going back to every kind does not bring it back unasked.
    await user.click(screen.getByRole("button", { name: "All" }));
    const every = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    expect(await every.findByRole("row", { name: /INV-2027-0001/ })).toBeVisible();
    expect(screen.getByLabelText("Showing")).toHaveValue("");
  });

  it("open on just what is overdue from the Overview", async () => {
    const fake = fakeEngine();
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: "1 invoice is overdue" }));
    expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
    const table = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    expect(screen.getByLabelText("Showing")).toHaveValue("overdue");
    expect(table.getByRole("row", { name: /INV-2026-0007/ })).toBeVisible();
    expect(table.queryByRole("row", { name: /INV-2027-0001/ })).toBeNull();
  });

  it("say how many more are overdue in other currencies, as the Overview counts them", async () => {
    const { user } = await openSales({ lateInEuros: true });
    // The amount is in the book's currency, so it leaves out the invoice in euros and says so.
    const overdue = within(tile("Overdue"));
    expect(overdue.getByText("$100.00")).toBeVisible();
    expect(overdue.getByText("On 1 invoice, not counting 1 in another currency")).toBeVisible();
    // What is owed leaves it out too, and says so on a line of its own.
    const left = "Not counting 1 document in another currency";
    expect(within(tile("Owed to you")).getByText(left)).toBeVisible();

    await user.click(screen.getByRole("link", { name: "Overview" }));
    expect(await screen.findByRole("link", { name: "2 invoices are overdue" })).toBeVisible();
    // So does the Overview's amount, under what of it is overdue.
    const owed = within(tile("Owed to you"));
    expect(owed.getByText("100.00 of it overdue")).toBeVisible();
    expect(owed.getByText(left)).toBeVisible();
  });

  it("say how many documents in other currencies each amount leaves out, on either side", async () => {
    // An invoice and a bill in euros, each dated this month, beside the documents in dollars.
    const { user } = await openSales({ jobs: true, jobsInEuros: true });
    await screen.findByRole("table", { name: "Invoices, credit notes and quotes" });
    const left = "Not counting 1 document in another currency";
    expect(within(tile("Owed to you")).getByText(left)).toBeVisible();
    expect(within(tile("Issued this month")).getByText(left)).toBeVisible();

    await user.click(screen.getByRole("link", { name: "Purchases" }));
    await screen.findByRole("table", { name: "Bills, supplier credits and expense vouchers" });
    expect(within(tile("You owe")).getByText(left)).toBeVisible();
    expect(within(tile("Entered this month")).getByText(left)).toBeVisible();
    // The bill in euros falls due next month, so the week's amount leaves nothing out.
    expect(within(tile("Due within seven days")).queryByText(/^Not counting/)).toBeNull();
  });

  it("never say nothing is past due while an invoice in another currency is", async () => {
    // The invoice in dollars is paid; the one in euros is not.
    await openSales({ payments: true, lateInEuros: true });
    const overdue = within(tile("Overdue"));
    expect(overdue.getByText("$0.00")).toBeVisible();
    expect(overdue.getByText("1 invoice in another currency is overdue")).toBeVisible();
    expect(overdue.queryByText("Nothing past due")).not.toBeInTheDocument();
  });

  it("say which currency an amount is in, where it is not the book's", async () => {
    const { user } = await openSales({ lateInEuros: true, quotesInEuros: true });
    const sales = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    const abroad = within(sales.getByRole("row", { name: /INV-2026-0008/ }));
    // Its total, and all of it still open.
    expect(abroad.getAllByText("500.00 EUR")).toHaveLength(2);
    const quoted = within(sales.getByRole("row", { name: /Q-2027-0003/ }));
    expect(quoted.getByText("200.00 EUR")).toBeVisible();
    // One in the book's own currency needs no more than its figures.
    const home = within(sales.getByRole("row", { name: /INV-2026-0007/ }));
    expect(home.getAllByText("100.00")).toHaveLength(2);

    // The customer's own page lists the same documents, under figures in dollars.
    await user.click(abroad.getByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    const theirs = within(await screen.findByRole("table", { name: "Documents" }));
    // What they owe leaves out the invoice in euros, and says so.
    expect(
      within(tile("Owes you")).getByText("Not counting 1 item in another currency"),
    ).toBeVisible();
    expect(
      within(theirs.getByRole("row", { name: /INV-2026-0008/ })).getAllByText("500.00 EUR"),
    ).toHaveLength(2);
    expect(
      within(theirs.getByRole("row", { name: /INV-2026-0007/ })).getAllByText("100.00"),
    ).toHaveLength(2);
  });

  it("write a draft line by line from the keyboard, and issue it with its number", async () => {
    const { user, dispatched } = await openSales();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();

    // No due date was typed, so the field is empty and says what the terms make it.
    expect(screen.getByLabelText("Due")).toHaveValue("");
    expect(screen.getByText("Left empty, the terms make it 01/15/2027.")).toBeVisible();

    // The first line as saved, then a second written from the keyboard.
    expect(screen.getByLabelText("Line 1: Description")).toHaveValue("Printing");
    await user.click(screen.getByRole("button", { name: "Add a line" }));
    const description = screen.getByLabelText("Line 2: Description");
    await waitFor(() => expect(description).toHaveFocus());
    await user.type(description, "Binding");
    await user.tab();
    expect(screen.getByLabelText("Line 2: Quantity")).toHaveFocus();
    await user.keyboard("2");
    await user.tab();
    await user.tab();
    expect(screen.getByLabelText("Line 2: Price")).toHaveFocus();
    await user.keyboard("12.50{Enter}");

    // Enter saved the draft, with both lines, and left its terms to say when it is due.
    await waitFor(() =>
      expect(lastOf(dispatched, "saveInvoice")).toMatchObject({
        id: "doc-draft",
        kind: "invoice",
        lines: [
          { description: "Printing", quantity: "3", price: "19.99" },
          { description: "Binding", quantity: "2", price: "12.5" },
        ],
      }),
    );
    expect(lastOf(dispatched, "saveInvoice")).not.toHaveProperty("dueDate", expect.any(String));
    expect(await screen.findByText("Saved the draft.")).toBeVisible();
    // Enter on the last line started the next, with the cursor in it.
    await waitFor(() => expect(screen.getByLabelText("Line 3: Description")).toHaveFocus());

    // Issuing says first what it will do.
    await user.click(screen.getByRole("button", { name: "Issue" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Issue this document" }));
    expect(await drawer.findByText("It will be INV-2027-0002.")).toBeVisible();
    expect(drawer.getByText("Assets:Accounts receivable")).toBeVisible();
    await user.click(drawer.getByRole("button", { name: "Issue INV-2027-0002" }));
    expect(lastOf(dispatched, "issueInvoice")).toMatchObject({ id: "doc-draft" });
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2027-0002", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("Issued INV-2027-0002.")).toBeVisible();
  });

  it("issue a draft as it was last typed, saving it on the way", async () => {
    const { user, dispatched } = await openSales();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    const quantity = await screen.findByLabelText("Line 1: Quantity");
    await user.clear(quantity);
    await user.type(quantity, "4");
    await user.click(screen.getByRole("button", { name: "Issue" }));
    // Saving starts the page's editor again, and what was asked for still comes.
    const drawer = within(await screen.findByRole("dialog", { name: "Issue this document" }));
    expect(lastOf(dispatched, "saveInvoice")).toMatchObject({ lines: [{ quantity: "4" }] });
    expect(await drawer.findByText("It will be INV-2027-0002.")).toBeVisible();

    // Closed, it stays closed: the draft can be looked over again.
    await user.click(drawer.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByLabelText("Line 1: Quantity")).toHaveValue("4");
    expect(lastOf(dispatched, "issueInvoice")).toBeUndefined();
  });

  it("issue the first in another currency at a rate typed, where the price list has none", async () => {
    const { user, dispatched } = await openSales({ draftsInEuros: true });
    const row = await screen.findByRole("row", { name: /12\/30\/2025/ });
    await user.click(within(row).getByRole("link", { name: "Invoice, not yet numbered" }));
    // The draft says what it lacks, and that this need not stop it.
    expect(
      await screen.findByText(
        "The price list has no rate from EUR to USD on 12/30/2025. You can type one when you issue it.",
      ),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Issue" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Issue this document" }));
    const wanted = "The price list has no rate from EUR to USD on 12/30/2025, so type one below.";
    expect(await drawer.findByText(wanted)).toBeVisible();
    expect(drawer.getByRole("button", { name: "Issue" })).toBeDisabled();
    const rate = drawer.getByLabelText("Rate");
    expect(rate).toHaveValue("");
    expect(rate).toHaveAccessibleDescription(
      "What one EUR is worth in USD. Left empty, the price list’s rate on the day.",
    );

    // Nought is how many a rate begins, so it is no mistake until the field is left.
    await user.type(rate, "0");
    expect(rate).toBeValid();
    await user.tab();
    expect(rate).toBeInvalid();
    expect(rate).toHaveAccessibleDescription("Type a rate above nought, such as 0.92.");
    await user.clear(rate);
    await user.type(rate, "1.1");
    // What it will do is worked out under the field, which keeps the cursor all the while.
    expect(await drawer.findByText(/^It will be INV-/)).toBeVisible();
    expect(rate).toHaveFocus();
    expect(drawer.queryByText(wanted)).toBeNull();
    // Each figure is in the invoice's currency, and under that in its account's own.
    const income = within(drawer.getByRole("row", { name: /^Income:Design/ }));
    expect(income.getByText("€100.00")).toBeVisible();
    expect(await income.findByText("$110.00")).toBeVisible();
    const owed = within(drawer.getByRole("row", { name: /^sales:EUR/ }));
    expect(owed.getByText("€100.00")).toBeVisible();
    expect(
      drawer.getByText(
        "Nothing has been owed in EUR before, so this makes an account for it: sales:EUR.",
      ),
    ).toBeVisible();

    await user.click(drawer.getByRole("button", { name: /^Issue INV-/ }));
    expect(lastOf(dispatched, "issueInvoice")).toEqual({
      type: "issueInvoice",
      id: "doc-draft-early",
      rate: "1.1",
    });
    expect(await screen.findByRole("heading", { name: /^Invoice INV-/, level: 1 })).toBeVisible();
  });

  it("issue one in another currency at the price list's rate, unless another is typed", async () => {
    const { user, dispatched } = await openSales({ draftsInEuros: true });
    const row = await screen.findByRole("row", { name: /01\/14\/2027/ });
    await user.click(within(row).getByRole("link", { name: "Invoice, not yet numbered" }));
    expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();
    expect(screen.queryByText(/The price list has no rate/)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Issue" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Issue this document" }));
    const rate = await drawer.findByLabelText("Rate");
    expect(rate).toHaveValue("1.25");
    const income = within(drawer.getByRole("row", { name: /^Income:Design/ }));
    expect(income.getByText("$50.00")).toBeVisible();

    await user.clear(rate);
    await user.type(rate, "1.5");
    expect(await income.findByText("$60.00")).toBeVisible();
    // Emptied, it is the price list's again, and nothing is said of a rate.
    await user.clear(rate);
    expect(await income.findByText("$50.00")).toBeVisible();
    await user.click(drawer.getByRole("button", { name: /^Issue INV-/ }));
    expect(lastOf(dispatched, "issueInvoice")).toEqual({
      type: "issueInvoice",
      id: "doc-draft-abroad",
    });
  });

  it("credit an invoice as it was: its lines, and whether its prices include tax", async () => {
    const { user, dispatched } = await openSales();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    // The customer's prices do not usually include tax; this invoice's do.
    const included = await screen.findByLabelText("Prices include tax");
    expect(included).not.toBeChecked();
    expect(screen.getByLabelText("Date of supply")).toHaveAccessibleDescription(
      "The tax point, where it is not the document’s own date.",
    );
    await user.click(included);
    await user.click(screen.getByRole("button", { name: "Save the draft" }));
    expect(await screen.findByText("Saved the draft.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Issue" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Issue this document" }));
    await user.click(await drawer.findByRole("button", { name: "Issue INV-2027-0002" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2027-0002", level: 1 }),
    ).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Credit" }));
    expect(
      await screen.findByRole("heading", { name: "Draft credit note", level: 1 }),
    ).toBeVisible();
    // The engine is told what is credited, and nothing it would have to agree with.
    const asked = lastOf(dispatched, "saveInvoice");
    expect(asked).toMatchObject({ kind: "credit_note", credits: "doc-draft", lines: [] });
    for (const own of ["currency", "pricesIncludeTax", "supplyDate"]) {
      expect(asked).not.toHaveProperty(own);
    }
    expect(screen.getByLabelText("Line 1: Description")).toHaveValue("Printing");
    expect(screen.getByLabelText("Prices include tax")).toBeChecked();
    expect(screen.getByLabelText("Date of supply")).toHaveValue("");
    expect(screen.getByLabelText("Date of supply")).toHaveAccessibleDescription(
      "The tax point, where it is not the document’s own date. Its tax rates stay those of INV-2027-0002.",
    );
  });

  it("credit an invoice in the currency it is in", async () => {
    const { user } = await openSales({ lateInEuros: true });
    await user.click(await screen.findByRole("link", { name: "INV-2026-0008" }));
    await user.click(await screen.findByRole("button", { name: "Credit" }));
    expect(
      await screen.findByRole("heading", { name: "Draft credit note", level: 1 }),
    ).toBeVisible();
    await user.click(screen.getByRole("link", { name: "Business" }));
    const sales = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    const drafted = within(sales.getByRole("row", { name: /Credit note, not yet numbered/ }));
    expect(drafted.getByText("500.00 EUR")).toBeVisible();
  });

  it("show the days a line was for, and keep them when its draft is saved", async () => {
    const { user, dispatched } = await openSales({ fromGnucash: true });
    const table = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    const draft = table.getByRole("row", { name: /01\/08\/2027/ });
    await user.click(within(draft).getByRole("link", { name: "Invoice, not yet numbered" }));
    expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();

    // The days are said under the line's fields, folded away until they are to be changed.
    expect(
      screen.getByRole("button", {
        name: "Line 1: Days it was for: 01/04/2027 to 01/08/2027",
        expanded: false,
      }),
    ).toBeVisible();
    expect(screen.queryByText("For 01/04/2027 to 01/08/2027")).toBeNull();
    // A fixed amount from GnuCash is not worked out on a new document, and says so; the line
    // keeps its code until another is chosen, and no other line is offered it.
    expect(
      screen.getByText("RECYCLING-0.50, which is not worked out on new documents"),
    ).toBeVisible();
    expect(screen.getByLabelText("Line 1: Tax code")).toHaveValue("RECYCLING");
    await user.click(screen.getByRole("button", { name: "Add a line" }));
    const second = within(screen.getByLabelText("Line 2: Tax code"));
    expect(second.getByRole("option", { name: "SALES-TAX" })).toBeInTheDocument();
    expect(second.queryByRole("option", { name: "RECYCLING" })).toBeNull();

    const description = screen.getByLabelText("Line 1: Description");
    await user.clear(description);
    await user.type(description, "Deliveries, first week{Enter}");
    await waitFor(() =>
      expect(lastOf(dispatched, "saveInvoice")).toMatchObject({
        id: "doc-gnucash-draft",
        lines: [
          {
            description: "Deliveries, first week",
            periodFrom: "2027-01-04",
            periodTo: "2027-01-08",
          },
        ],
      }),
    );
  });

  it("write the days a line was for from the keyboard, after the line's own fields", async () => {
    const { user, dispatched } = await openSales();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();

    // Tab goes through the line's own fields as before, and comes to its days on the way out.
    await user.click(screen.getByLabelText("Line 1: Description"));
    await user.tab();
    expect(screen.getByLabelText("Line 1: Quantity")).toHaveFocus();
    await user.click(screen.getByLabelText("Line 1: Tax code"));
    await user.tab();
    expect(screen.getByRole("button", { name: "Remove line 1" })).toHaveFocus();
    await user.tab();
    const days = screen.getByRole("button", { name: "Line 1: Days it was for", expanded: false });
    expect(days).toHaveFocus();

    // Opened, it gives a From and a To date, the next stops for Tab.
    await user.keyboard("{Enter}");
    expect(days).toHaveAttribute("aria-expanded", "true");
    const group = within(screen.getByRole("group", { name: "Line 1: Days it was for" }));
    await user.tab();
    const from = group.getByLabelText("From");
    expect(from).toHaveFocus();
    expect(from).toHaveAccessibleDescription("For one day, give the same day in both.");
    await user.type(from, "2027-01-04");
    await user.tab();
    const to = group.getByLabelText("To");
    expect(to).toHaveFocus();
    await user.type(to, "2027-01-08");
    // The words say the days as they are typed.
    expect(days).toHaveAccessibleName("Line 1: Days it was for: 01/04/2027 to 01/08/2027");
    expect(days).toHaveTextContent("Days it was for: 01/04/2027 to 01/08/2027");

    // Enter saves the draft with them, as in any of the line's fields.
    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(lastOf(dispatched, "saveInvoice")).toMatchObject({
        id: "doc-draft",
        lines: [{ description: "Printing", periodFrom: "2027-01-04", periodTo: "2027-01-08" }],
      }),
    );
    expect(await screen.findByText("Saved the draft.")).toBeVisible();
    await waitFor(() => expect(screen.getByLabelText("Line 2: Description")).toHaveFocus());
    expect(
      screen.getByRole("button", {
        name: "Line 1: Days it was for: 01/04/2027 to 01/08/2027",
        expanded: false,
      }),
    ).toBeVisible();
    // A new line has none until they are given.
    expect(screen.getByRole("button", { name: "Line 2: Days it was for" })).toBeVisible();
  });

  it("change the days a line was for, refuse days that end first, and clear them", async () => {
    const { user, dispatched } = await openSales({ fromGnucash: true });
    const table = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    const draft = table.getByRole("row", { name: /01\/08\/2027/ });
    await user.click(within(draft).getByRole("link", { name: "Invoice, not yet numbered" }));
    await user.click(
      await screen.findByRole("button", {
        name: "Line 1: Days it was for: 01/04/2027 to 01/08/2027",
      }),
    );
    const group = within(screen.getByRole("group", { name: "Line 1: Days it was for" }));
    expect(group.getByLabelText("From")).toHaveValue("2027-01-04");
    const to = group.getByLabelText("To");
    expect(to).toHaveValue("2027-01-08");

    // Days that end before they begin are refused, saying which line.
    await user.clear(to);
    await user.type(to, "2027-01-02{Enter}");
    expect(
      await screen.findByText("Line 1: its period of service must end after it starts."),
    ).toBeVisible();

    // One day is the same day in both.
    await user.clear(to);
    await user.type(to, "2027-01-04");
    expect(
      screen.getByRole("button", { name: "Line 1: Days it was for: 01/04/2027" }),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Save the draft" }));
    await waitFor(() =>
      expect(lastOf(dispatched, "saveInvoice")).toMatchObject({
        id: "doc-gnucash-draft",
        lines: [{ periodFrom: "2027-01-04", periodTo: "2027-01-04" }],
      }),
    );
    expect(await screen.findByText("Saved the draft.")).toBeVisible();

    // Cleared, both go at once, and the cursor waits in the first.
    await user.click(screen.getByRole("button", { name: "Line 1: Days it was for: 01/04/2027" }));
    const again = within(screen.getByRole("group", { name: "Line 1: Days it was for" }));
    await user.click(again.getByRole("button", { name: "Clear the days" }));
    expect(again.getByLabelText("From")).toHaveValue("");
    expect(again.getByLabelText("From")).toHaveFocus();
    expect(again.getByLabelText("To")).toHaveValue("");
    expect(again.queryByRole("button", { name: "Clear the days" })).toBeNull();
    expect(screen.getByRole("button", { name: "Line 1: Days it was for" })).toBeVisible();
    const saves = () => dispatched.filter((command) => command.type === "saveInvoice").length;
    const before = saves();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(saves()).toBe(before + 1));
    const saved = lastOf(dispatched, "saveInvoice");
    expect(saved).toMatchObject({ lines: [{ description: "Deliveries" }] });
    expect(saved).not.toHaveProperty("lines.0.periodFrom");
    expect(saved).not.toHaveProperty("lines.0.periodTo");
  });

  it("only say the days a repeating invoice's line was for, which each invoice copies", async () => {
    const { user } = await openSales({ fromGnucash: true });
    await user.click(await screen.findByRole("link", { name: "000012" }));
    await user.click(await screen.findByRole("button", { name: "Repeat" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Repeat this invoice" }));
    await user.click(drawer.getByRole("button", { name: "Repeat it" }));
    expect(
      await screen.findByRole("heading", { name: "Repeating invoice", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("From 12/18/2026")).toBeVisible();
    expect(screen.queryByRole("button", { name: /Days it was for/ })).toBeNull();
  });

  it("show what GnuCash posted as a fixed amount as just that", async () => {
    const { user } = await openSales({ fromGnucash: true });
    await user.click(await screen.findByRole("link", { name: "000012" }));
    expect(await screen.findByRole("heading", { name: "Invoice 000012", level: 1 })).toBeVisible();
    const totals = within(screen.getByRole("table", { name: "Totals" }));
    const fee = within(totals.getByRole("row", { name: /^RECYCLING-0.50/ }));
    expect(fee.getByText("RECYCLING-0.50, as GnuCash posted it")).toBeVisible();
    expect(fee.getByText("0.50")).toBeVisible();
    // A line with the one day it began says from when.
    expect(screen.getByText("From 12/18/2026")).toBeVisible();
  });

  it("show what is kept beside an issued document, never printed", async () => {
    const { user } = await openSales();
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2027-0001", level: 1 }),
    ).toBeVisible();
    const kept = screen.getByText("Kept beside it");
    expect(kept.tagName).toBe("DT");
    expect(kept.nextElementSibling).toHaveTextContent("Agreed by phone: ten hours at most.");
  });

  it("count an invoice below nothing against what is owed, and offer it cancelled or refunded", async () => {
    const { user, dispatched } = await openSales({ belowNothing: true });
    const table = within(
      await screen.findByRole("table", { name: "Invoices, credit notes and quotes" }),
    );
    // The bakery is owed 30.00 of what it owes. Past its day, it is still not overdue.
    expect(within(tile("Owed to you")).getByText("$920.00")).toBeVisible();
    expect(within(tile("Overdue")).getByText("$100.00")).toBeVisible();
    expect(within(tile("Overdue")).getByText("On 1 invoice")).toBeVisible();
    const row = within(table.getByRole("row", { name: /INV-2026-0009/ }));
    expect(row.getByText("Issued")).toBeVisible();
    // Its total, and all of it still open: in brackets, and read aloud as minus.
    expect(row.getAllByText("(30.00)")).toHaveLength(2);
    expect(row.getAllByText("minus 30.00")).toHaveLength(2);

    await user.click(row.getByRole("link", { name: "INV-2026-0009" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2026-0009", level: 1 }),
    ).toBeVisible();
    const totals = within(screen.getByRole("table", { name: "Totals" }));
    const open = within(totals.getByRole("row", { name: /^Still open/ }));
    expect(open.getByText("($30.00)")).toBeVisible();
    // Nothing has been set against it, so it can be cancelled as any other can.
    expect(screen.getByRole("button", { name: "Cancel the invoice" })).toBeVisible();

    // What is left is the bakery's: it is paid back, not paid.
    expect(screen.queryByRole("button", { name: "Record a payment" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Record a refund" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    expect(await drawer.findByLabelText("Amount")).toHaveValue("30.00");
    expect(drawer.getByLabelText("What it is")).toHaveDisplayValue("A refund to them");
    await user.click(drawer.getByRole("button", { name: "Record the payment" }));
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      kind: "refund_to_them",
      amount: "30.00",
      shares: [{ item: "txn-doc-deposit", amount: "30.00" }],
    });
    expect(await screen.findByRole("table", { name: "What settled it" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Record a refund" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Cancel the invoice" })).toBeNull();
  });

  it("start a new invoice from its customer and date, and open it to write its lines", async () => {
    const { user, dispatched } = await openSales();
    await user.click(await screen.findByRole("button", { name: "New invoice" }));
    const drawer = within(await screen.findByRole("dialog", { name: "New invoice" }));
    // Only customers are offered.
    expect(drawer.getByLabelText("Customer")).toHaveDisplayValue("Harbor Lane Bakery (made up)");
    expect(
      within(drawer.getByLabelText("Customer")).queryByRole("option", { name: /Northmill/ }),
    ).toBeNull();
    await user.click(drawer.getByRole("button", { name: "Start the draft" }));
    expect(lastOf(dispatched, "saveInvoice")).toMatchObject({
      kind: "invoice",
      contact: "contact-bakery",
      lines: [],
    });
    expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();
    expect(screen.getByLabelText("Line 1: Description")).toHaveValue("");
  });

  it("delete a draft, and say so once, on the list it goes back to", async () => {
    const { user, dispatched } = await openSales();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    await user.click(await screen.findByRole("button", { name: "Delete the draft" }));
    const question = within(await screen.findByRole("alertdialog", { name: "Delete this draft?" }));
    await user.click(question.getByRole("button", { name: "Delete the draft" }));

    const said = "Deleted the draft.";
    expect(await screen.findByText(said)).toBeVisible();
    expect(screen.getByRole("heading", { name: "Business", level: 1 })).toBeVisible();
    expect(lastOf(dispatched, "deleteInvoice")).toMatchObject({ id: "doc-draft" });
    expect(screen.queryByRole("link", { name: "Invoice, not yet numbered" })).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();

    // Coming back to the list does not say it again.
    await user.click(screen.getByRole("link", { name: "Overview" }));
    await user.click(await screen.findByRole("link", { name: "Business" }));
    await screen.findByRole("table", { name: "Invoices, credit notes and quotes" });
    expect(screen.queryByText(said)).toBeNull();
  });

  it("cancel an invoice only when told, and say so on its page alone", async () => {
    const { user, dispatched } = await openSales();
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    const cancel = await screen.findByRole("button", { name: "Cancel the invoice" });
    await user.click(cancel);
    // Its two buttons say which is which: a bare "Cancel" could be either.
    const question = within(
      await screen.findByRole("alertdialog", { name: "Cancel INV-2027-0001?" }),
    );
    expect(question.getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Cancel the invoice",
      "Keep the invoice",
    ]);
    await user.click(question.getByRole("button", { name: "Keep the invoice" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(lastOf(dispatched, "cancelInvoice")).toBeUndefined();

    await user.click(cancel);
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", {
        name: "Cancel the invoice",
      }),
    );
    expect(lastOf(dispatched, "cancelInvoice")).toMatchObject({ id: "doc-january" });
    const said = "Cancelled INV-2027-0001 with a credit note.";
    expect(await screen.findByText(said)).toBeVisible();

    // The credit note's page is another: what was said of the invoice does not follow to it, and
    // is not said again on the way back.
    await user.click(screen.getByRole("link", { name: /^CN-2027-/ }));
    expect(await screen.findByRole("heading", { name: /^Credit note CN-2027-/ })).toBeVisible();
    expect(screen.queryByText(said)).toBeNull();
    await user.click(screen.getByRole("link", { name: "INV-2027-0001" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2027-0001", level: 1 }),
    ).toBeVisible();
    expect(screen.queryByText(said)).toBeNull();
  });

  it("ask before Undo takes back a document marked as sent", async () => {
    const { user, dispatched } = await openSales();
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2027-0001", level: 1 }),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Mark as sent" }));
    const ask = within(await screen.findByRole("alertdialog", { name: /Mark INV-2027-0001/ }));
    await user.click(ask.getByRole("button", { name: "Mark as sent" }));
    expect(await screen.findByText("Marked INV-2027-0001 as sent.")).toBeVisible();
    expect(lastOf(dispatched, "markSent")).toMatchObject({ id: "doc-january" });

    // Undo asks first, and goes ahead only when told.
    await user.click(screen.getByRole("button", { name: "Undo" }));
    const question = within(await screen.findByRole("alertdialog", { name: /Undo: Mark/ }));
    expect(question.getByText(/whoever has it may already rely on it/)).toBeVisible();
    await user.click(question.getByRole("button", { name: "Undo it" }));
    await waitFor(() => expect(lastOf(dispatched, "undoConfirmed")).toBeDefined());
    expect(dispatched.filter((command) => command.type === "undo")).toHaveLength(0);
    // It is no longer so, and the page no longer says it is.
    await waitFor(() => expect(screen.queryByText("Marked INV-2027-0001 as sent.")).toBeNull());
  });
});

describe("a long list of sales", () => {
  it("comes a page at a time, each counted, and words find a document on any page", async () => {
    // Four hundred older invoices, each paid in full.
    const { user, queried } = await openSales({ older: 400 });
    const table = await screen.findByRole("table", { name: "Invoices, credit notes and quotes" });
    const count = Number(table.getAttribute("aria-rowcount")) - 1;
    expect(count).toBeGreaterThan(400);
    // The figures are of every document, though only the first page came with them.
    expect(within(tile("Owed to you")).getByText("$950.00")).toBeVisible();
    const asked = () => queried.flatMap((one) => (one.type === "invoices" ? [one] : []));
    expect(asked()[0]).toMatchObject({ side: "sales", offset: 0, limit: 200 });
    // The page after the first is asked for before a scroll or the keyboard reaches it.
    await waitFor(() => expect(asked().map((one) => one.offset)).toContain(200));
    expect(within(table).queryByText("INV-2025-0400")).toBeNull();

    // The oldest is on the last page, asked for as it is scrolled to.
    const region = table.parentElement as HTMLElement;
    letScroll(region)(count - 5);
    const oldest = await within(table).findByRole("row", { name: /^INV-2025-0400/ });
    expect(oldest).toHaveAttribute("aria-rowindex", String(count + 1));
    expect(within(oldest).getByText("Settled")).toBeVisible();
    expect(asked().map((one) => one.offset)).toContain(400);

    // Words are looked for in every document, not only in those sent so far, and what they find
    // is shown from its top.
    await user.type(screen.getByLabelText("Find documents"), "INV-2025-0399");
    await waitFor(() => expect(table).toHaveAttribute("aria-rowcount", "2"));
    expect(within(table).getByRole("row", { name: /^INV-2025-0399/ })).toBeVisible();
    expect(region.scrollTop).toBe(0);
    expect(asked().at(-1)).toMatchObject({ search: "INV-2025-0399", offset: 0, limit: 200 });
  });

  it.each([
    ["All", "Due"],
    ["Quotes", "Valid until"],
  ])("keeps the columns of %s in place as rows come into view", async (kind, date) => {
    const { user } = await openSales({ quotesInEuros: true });
    await user.click(await screen.findByRole("button", { name: kind }));
    const heading = await screen.findByRole("columnheader", { name: date });
    loadStylesheets();
    // Names take what the others leave.
    expect(columnsWithoutWidth(heading.closest("table"))).toEqual(["With"]);
  });
});

describe("purchases", () => {
  it("lead with what is owed and falls due within seven days, and list bills", async () => {
    const { user } = await openSales();
    await user.click(screen.getByRole("link", { name: "Purchases" }));
    const table = within(
      await screen.findByRole("table", { name: "Bills, supplier credits and expense vouchers" }),
    );
    expect(within(tile("You owe")).getByText("$200.00")).toBeVisible();
    expect(within(tile("Due within seven days")).getByText("$200.00")).toBeVisible();
    const bill = within(table.getByRole("row", { name: /BILL-2027-0001/ }));
    expect(bill.getByText("Entered")).toBeVisible();
    expect(bill.getByText("Northmill Paper (made up)")).toBeVisible();
    expect(screen.getByRole("button", { name: "New bill" })).toBeVisible();
    expect(screen.getByRole("button", { name: "New expense voucher" })).toBeVisible();
  });

  it("say when nothing is overdue, and never offer it for a supplier's credit", async () => {
    const { user } = await openSales();
    await user.click(screen.getByRole("link", { name: "Purchases" }));
    await screen.findByRole("table", { name: "Bills, supplier credits and expense vouchers" });
    // The bill falls due within the week, so it is not yet overdue.
    await user.selectOptions(screen.getByLabelText("Showing"), "Overdue");
    expect(await screen.findByText("Nothing is overdue.")).toBeVisible();
    expect(within(tile("You owe")).getByText("$200.00")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Supplier credits" }));
    await waitFor(() => expect(screen.getByLabelText("Showing")).toHaveValue(""));
    const showing = within(screen.getByLabelText("Showing"));
    expect(showing.queryByRole("option", { name: "Overdue" })).toBeNull();
    expect(showing.getByRole("option", { name: "Entered" })).toBeInTheDocument();
  });

  it("open from the Overview on just the bills it counts as due or overdue", async () => {
    // A bill due within the week, and one due next month.
    const fake = fakeEngine({ jobs: true });
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(
      await screen.findByRole("link", { name: "1 bill is due within seven days, or overdue" }),
    );
    expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
    const table = within(
      await screen.findByRole("table", { name: "Bills, supplier credits and expense vouchers" }),
    );
    expect(screen.getByRole("button", { name: "Bills" })).toHaveAttribute("aria-pressed", "true");
    const showing = screen.getByLabelText("Showing");
    expect(showing).toHaveDisplayValue("Due within seven days, or overdue");
    // As many as the link said, and no more.
    expect(table.getAllByRole("row", { name: /BILL-2027-/ })).toHaveLength(1);
    expect(table.getByRole("row", { name: /BILL-2027-0001/ })).toBeVisible();
    const asked = fake.queried.flatMap((one) => (one.type === "invoices" ? [one] : []));
    expect(asked.at(-1)).toMatchObject({
      side: "purchases",
      kind: "bill",
      due: true,
      overdue: false,
    });
    expect(asked.at(-1)?.state).toBeUndefined();

    await user.selectOptions(showing, "Every state");
    expect(await table.findByRole("row", { name: /BILL-2027-0002/ })).toBeVisible();
    // No voucher is, and the list says so rather than that nothing matches.
    await user.selectOptions(showing, "Due within seven days, or overdue");
    await user.click(screen.getByRole("button", { name: "Vouchers" }));
    expect(await screen.findByText("Nothing is overdue, or due within seven days.")).toBeVisible();
  });

  it("offer what is soon due of what the business has to pay, and of nothing else", async () => {
    const { user } = await openSales();
    const offered = () =>
      within(screen.getByLabelText("Showing")).queryByRole("option", {
        name: "Due within seven days, or overdue",
      });
    await screen.findByRole("table", { name: "Invoices, credit notes and quotes" });
    expect(offered()).toBeNull();
    await user.click(screen.getByRole("link", { name: "Purchases" }));
    await screen.findByRole("table", { name: "Bills, supplier credits and expense vouchers" });
    expect(offered()).toBeVisible();
    // A credit is the supplier's to pay back, so it never falls due.
    await user.click(screen.getByRole("button", { name: "Supplier credits" }));
    await waitFor(() => expect(offered()).toBeNull());
  });

  it("offer a bill below nothing back to a draft, or paid back by its supplier", async () => {
    const { user } = await openSales({ belowNothing: true });
    await user.click(screen.getByRole("link", { name: "Purchases" }));
    await screen.findByRole("table", { name: "Bills, supplier credits and expense vouchers" });
    // Northmill owes it, so it never falls due.
    const bill = await screen.findByRole("link", { name: "BILL-2026-0009" });
    const row = bill.closest("tr");
    expect(row).toHaveTextContent("Entered");
    expect(row).not.toHaveTextContent("Overdue");
    await user.click(bill);
    expect(await screen.findByRole("button", { name: "Back to a draft" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Record a refund" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    expect(await drawer.findByLabelText("Amount")).toHaveValue("20.00");
    expect(drawer.getByLabelText("What it is")).toHaveDisplayValue("A refund from them");
  });

  it("take a bill back to a draft that keeps its number, and so cannot be deleted", async () => {
    const { user, dispatched } = await openSales();
    await user.click(screen.getByRole("link", { name: "Purchases" }));
    await user.click(await screen.findByRole("link", { name: "BILL-2027-0001" }));
    await user.click(await screen.findByRole("button", { name: "Back to a draft" }));
    const ask = within(
      await screen.findByRole("alertdialog", { name: "Take BILL-2027-0001 back to a draft?" }),
    );
    await user.click(ask.getByRole("button", { name: "Back to a draft" }));
    expect(
      await screen.findByRole("heading", { name: "Draft bill BILL-2027-0001", level: 1 }),
    ).toBeVisible();
    expect(lastOf(dispatched, "reopenBill")).toMatchObject({ id: expect.any(String) });
    expect(screen.getByText("It keeps BILL-2027-0001, so it cannot be deleted.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Delete the draft" })).toBeNull();
    expect(screen.getByRole("button", { name: "Enter" })).toBeVisible();
  });
});
