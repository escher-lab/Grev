// Jobs, costs charged on, quotes and repeating invoices as a person meets them, with a
// stand-in for the engine: the Jobs tab and a job's page, a new job, a bill's cost added to a
// draft invoice with a markup, a quote accepted and made into an invoice, one declined, and an
// invoice made to repeat. Every name and figure is made up.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openBusiness(options: Parameters<typeof fakeEngine>[0] = { jobs: true }) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Business" }));
  expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const lastOf = (dispatched: { type: string }[], type: string) =>
  [...dispatched].reverse().find((command) => command.type === type);

/** A tile, by its label. */
function tile(label: string): HTMLElement {
  const found = screen.getByText(label, { selector: ".label" }).closest(".tile");
  if (!(found instanceof HTMLElement)) {
    throw new Error(`no tile ${label}`);
  }
  return found;
}

describe("jobs", () => {
  it("lead with open jobs and costs waiting, and open a job on its own page", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Jobs" }));
    const table = within(await screen.findByRole("table", { name: "Jobs, by number" }));
    expect(within(tile("Open jobs")).getByText("1")).toBeVisible();
    expect(within(tile("Costs to charge on")).getByText("1")).toBeVisible();

    const row = within(table.getByRole("row", { name: /J-0001/ }));
    expect(row.getByText("Shop fit-out")).toBeVisible();
    expect(row.getByText("BK-77")).toBeVisible();
    // Every status is an icon and a word.
    expect(row.getByText("Open")).toBeVisible();

    await user.click(table.getByRole("link", { name: "J-0001" }));
    expect(await screen.findByRole("heading", { name: "Shop fit-out", level: 1 })).toBeVisible();
    // The bill's cost waits to be charged on to the bakery; its documents are listed.
    const costs = within(screen.getByRole("table", { name: "Costs waiting to be charged on" }));
    expect(costs.getByRole("link", { name: "BILL-2027-0002" })).toBeVisible();
    expect(costs.getByText("Shelving")).toBeVisible();
    const documents = within(screen.getByRole("table", { name: "Documents" }));
    expect(documents.getByRole("link", { name: /Q-2027-0001/ })).toBeVisible();
    // The bill is entered, so its cost counts against the job.
    expect(within(tile("Costs")).getByText("$120.00")).toBeVisible();
  });

  it("keep the figures of every job while the list is narrowed", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Jobs" }));
    await screen.findByRole("table", { name: "Jobs, by number" });
    await user.type(screen.getByLabelText("Find jobs"), "nothing of that name");
    expect(await screen.findByText("No open job matches.")).toBeVisible();
    expect(within(tile("Open jobs")).getByText("1")).toBeVisible();
    expect(within(tile("Costs to charge on")).getByText("1")).toBeVisible();
  });

  it("say that every job is closed, not that there are none", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Jobs" }));
    await user.click(await screen.findByRole("link", { name: "J-0001" }));
    await user.click(await screen.findByRole("button", { name: "Close the job" }));
    expect(await screen.findByText("Closed “Shop fit-out”.")).toBeVisible();
    await user.click(screen.getByRole("link", { name: "Back to jobs" }));
    expect(
      await screen.findByText("Every job is closed. Tick “Show closed jobs” to list them."),
    ).toBeVisible();
    expect(screen.queryByRole("heading", { name: "No jobs yet" })).toBeNull();
    // Its cost still waits to be charged on.
    expect(within(tile("Open jobs")).getByText("0")).toBeVisible();
    expect(within(tile("Costs to charge on")).getByText("1")).toBeVisible();

    await user.click(screen.getByLabelText("Show closed jobs"));
    expect(await screen.findByRole("link", { name: "J-0001" })).toBeVisible();
    await user.type(screen.getByLabelText("Find jobs"), "nothing of that name");
    expect(await screen.findByText("No job matches.")).toBeVisible();
  });

  it("say how many documents in other currencies a job's figures leave out", async () => {
    const { user } = await openBusiness({ jobs: true, jobsInEuros: true });
    await user.click(screen.getByRole("link", { name: "Jobs" }));
    const table = within(await screen.findByRole("table", { name: "Jobs, by number" }));
    const row = within(table.getByRole("row", { name: /J-0001/ }));
    // An invoice and a bill, each in euros; the bill in dollars is in its costs.
    expect(
      row.getByText("2 documents in other currencies are not in these figures."),
    ).toBeVisible();
    expect(row.getByText("120.00")).toBeVisible();
    // A cost waits to be charged on whatever its currency, and whether or not it is for a job.
    const waiting = within(tile("Costs to charge on"));
    expect(waiting.getByText("3")).toBeVisible();
    expect(
      waiting.getByText("On bills and vouchers, not yet invoiced; 1 for no job"),
    ).toBeVisible();

    await user.click(row.getByRole("link", { name: "J-0001" }));
    const costs = within(
      await screen.findByRole("table", { name: "Costs waiting to be charged on" }),
    );
    expect(
      within(costs.getByRole("row", { name: /Postage abroad/ })).getByText("30.00 EUR"),
    ).toBeVisible();
    expect(within(costs.getByRole("row", { name: /Shelving/ })).getByText("120.00")).toBeVisible();
  });

  it("make a new job for a contact, and open it", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Jobs" }));
    await user.click(await screen.findByRole("button", { name: "New job" }));
    const drawer = within(await screen.findByRole("dialog", { name: "New job" }));
    expect(drawer.getByLabelText("For")).toHaveDisplayValue("Harbor Lane Bakery (made up)");
    await user.type(drawer.getByLabelText("Name"), "Kitchen refit");
    await user.type(drawer.getByLabelText("Rate"), "90");
    await user.click(drawer.getByRole("button", { name: "Save the job" }));
    expect(lastOf(dispatched, "saveJob")).toMatchObject({
      contact: "contact-bakery",
      name: "Kitchen refit",
      rate: "90",
      open: true,
    });
    expect(await screen.findByRole("heading", { name: "Kitchen refit", level: 1 })).toBeVisible();
  });

  it("say on their list that one was deleted from its own page", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Jobs" }));
    await user.click(await screen.findByRole("button", { name: "New job" }));
    let drawer = within(await screen.findByRole("dialog", { name: "New job" }));
    await user.type(drawer.getByLabelText("Name"), "Kitchen refit");
    await user.click(drawer.getByRole("button", { name: "Save the job" }));
    expect(await screen.findByRole("heading", { name: "Kitchen refit", level: 1 })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Change" }));
    drawer = within(await screen.findByRole("dialog", { name: "Change the job" }));
    await user.click(drawer.getByRole("button", { name: "Delete the job" }));
    const question = within(await screen.findByRole("alertdialog", { name: "Delete this job?" }));
    await user.click(question.getByRole("button", { name: "Delete the job" }));

    expect(await screen.findByText("Deleted the job “Kitchen refit”.")).toBeVisible();
    expect(screen.getByRole("heading", { name: "Business", level: 1 })).toBeVisible();
    expect(lastOf(dispatched, "deleteJob")).toBeDefined();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("refuse a rate that cannot be read, saying how to write it", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Jobs" }));
    await user.click(await screen.findByRole("button", { name: "New job" }));
    const drawer = within(await screen.findByRole("dialog", { name: "New job" }));
    await user.type(drawer.getByLabelText("Name"), "Window boxes");
    await user.type(drawer.getByLabelText("Rate"), "about ninety");
    await user.click(drawer.getByRole("button", { name: "Save the job" }));
    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "Write the rate as a figure, such as 85.",
    );
    expect(lastOf(dispatched, "saveJob")).toBeUndefined();
  });
});

describe("costs charged on", () => {
  it("add a bill's cost to a draft invoice, with a markup, and say where it came from", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Add the cost to charge on (1)" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Costs to charge on" }));
    const choice = await drawer.findByRole("checkbox", {
      name: "Add “Shelving” from BILL-2027-0002",
    });
    // Each cost is chosen to begin with.
    expect(choice).toBeChecked();
    await user.type(drawer.getByLabelText("Markup (%)"), "10");
    await user.click(drawer.getByRole("button", { name: "Add 1 cost" }));

    await waitFor(() =>
      expect(lastOf(dispatched, "saveInvoice")).toMatchObject({
        id: "doc-draft",
        costs: [{ markup: "10" }],
      }),
    );
    expect(await screen.findByText("Added 1 cost to charge on.")).toBeVisible();
    // The line names the bill it charges, so the cost is not offered again.
    expect(await screen.findByRole("link", { name: "BILL-2027-0002" })).toBeVisible();
    expect(screen.getByText("Cost from Northmill Paper (made up) on")).toBeVisible();
    expect(screen.queryByRole("button", { name: /costs? to charge on/ })).toBeNull();

    // The bill says where its cost went, and stays as it was entered.
    await user.click(screen.getByRole("link", { name: "BILL-2027-0002" }));
    expect(
      await screen.findByRole("heading", { name: "Bill BILL-2027-0002", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText(/Charged on to Harbor Lane Bakery \(made up\) by/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Back to a draft" })).toBeNull();
  });

  it("say how many costs wait in other currencies, which the invoice cannot take", async () => {
    const { user } = await openBusiness({ jobs: true, jobsInEuros: true });
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    const said =
      "2 costs waiting to be charged on are in other currencies. Each can go only on an invoice in its own currency.";
    expect(await screen.findByText(said)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Add the cost to charge on (1)" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Costs to charge on" }));
    expect(await drawer.findAllByRole("checkbox")).toHaveLength(1);
    expect(drawer.getByText(said)).toBeVisible();
  });

  it("say nothing of other currencies when no cost is in one", async () => {
    const { user } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    await screen.findByRole("button", { name: "Add the cost to charge on (1)" });
    expect(screen.queryByText(/in (an)?other currenc/)).toBeNull();
  });

  it("keep a cost when the markup cannot be read", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
    await user.click(await screen.findByRole("button", { name: "Add the cost to charge on (1)" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Costs to charge on" }));
    await drawer.findByRole("checkbox", { name: "Add “Shelving” from BILL-2027-0002" });
    await user.type(drawer.getByLabelText("Markup (%)"), "-5");
    await user.click(drawer.getByRole("button", { name: "Add 1 cost" }));
    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "Write the markup as a percentage, such as 10.",
    );
    expect(lastOf(dispatched, "saveInvoice")).toBeUndefined();
  });
});

describe("quotes", () => {
  it("lead the quotes alone with where they stand, not with what is owed", async () => {
    const { user } = await openBusiness();
    await user.click(await screen.findByRole("button", { name: "Quotes" }));
    expect(await screen.findByText("Waiting for an answer")).toBeVisible();
    expect(within(tile("Waiting for an answer")).getByText("$500.00")).toBeVisible();
    expect(within(tile("Waiting for an answer")).getByText("On 1 quote, still good")).toBeVisible();
    expect(
      within(tile("Accepted, to invoice")).getByText("Every accepted quote is invoiced"),
    ).toBeVisible();
    expect(within(tile("Expired")).getByText("0")).toBeVisible();
    expect(screen.queryByText("Owed to you")).toBeNull();
    const table = within(screen.getByRole("table", { name: "Invoices, credit notes and quotes" }));
    expect(table.getByRole("columnheader", { name: "Valid until" })).toBeVisible();
    expect(table.queryByRole("columnheader", { name: "Still open" })).toBeNull();
    expect(table.getByRole("link", { name: "Q-2027-0001" })).toBeVisible();
  });

  it("say how many more are in other currencies, which the amounts leave out", async () => {
    const { user } = await openBusiness({ jobs: true, quotesInEuros: true });
    await user.click(await screen.findByRole("button", { name: "Quotes" }));
    expect(await screen.findByText("Waiting for an answer")).toBeVisible();
    const waiting = within(tile("Waiting for an answer"));
    expect(waiting.getByText("$500.00")).toBeVisible();
    expect(
      waiting.getByText("On 1 quote still good, not counting 1 in another currency"),
    ).toBeVisible();

    // Once the one in dollars is accepted, it is to be invoiced, as one in euros already is.
    await user.click(screen.getByRole("link", { name: "Q-2027-0001" }));
    await user.click(await screen.findByRole("button", { name: "Mark as accepted" }));
    expect(await screen.findByText("Marked Q-2027-0001 as accepted.")).toBeVisible();
    await user.click(screen.getByRole("link", { name: "Back to sales" }));
    await user.click(await screen.findByRole("button", { name: "Quotes" }));
    expect(await screen.findByText("Accepted, to invoice")).toBeVisible();
    const toInvoice = within(tile("Accepted, to invoice"));
    expect(toInvoice.getByText("$500.00")).toBeVisible();
    expect(toInvoice.getByText("On 1 quote, not counting 1 in another currency")).toBeVisible();
  });

  it("never say none is out or left to invoice while one in another currency is", async () => {
    // Both quotes are in euros: one waits for an answer, and the other is accepted.
    const { user } = await openBusiness({ quotesInEuros: true });
    await user.click(await screen.findByRole("button", { name: "Quotes" }));
    expect(await screen.findByText("Waiting for an answer")).toBeVisible();
    const waiting = within(tile("Waiting for an answer"));
    expect(waiting.getByText("$0.00")).toBeVisible();
    expect(waiting.getByText("1 quote in another currency is out")).toBeVisible();
    expect(waiting.queryByText("No quote is out")).toBeNull();
    const toInvoice = within(tile("Accepted, to invoice"));
    expect(toInvoice.getByText("$0.00")).toBeVisible();
    expect(toInvoice.getByText("1 quote in another currency is not yet invoiced")).toBeVisible();
    expect(toInvoice.queryByText("Every accepted quote is invoiced")).toBeNull();
  });

  it("accept a quote and make an invoice of it, which names the quote", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "Q-2027-0001" }));
    expect(
      await screen.findByRole("heading", { name: "Quote Q-2027-0001", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("Valid until")).toBeVisible();
    // A quote asks for nothing to be paid.
    expect(screen.queryByText("Still open")).toBeNull();
    expect(screen.queryByRole("button", { name: /Record a payment/ })).toBeNull();

    await user.click(screen.getByRole("button", { name: "Mark as accepted" }));
    expect(lastOf(dispatched, "acceptQuote")).toMatchObject({ id: "doc-quote" });
    expect(await screen.findByText("Marked Q-2027-0001 as accepted.")).toBeVisible();
    expect(screen.getByText("Accepted", { selector: ".status" })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Make an invoice" }));
    expect(lastOf(dispatched, "quoteToInvoice")).toMatchObject({ id: "doc-quote" });
    expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();
    expect(screen.getByLabelText("Line 1: Description")).toHaveValue("Shop sign");
    // The draft it opens is what was made, so it says so, and its quote's page does not.
    const said = "Made a draft invoice from Q-2027-0001.";
    expect(screen.getByText(said)).toBeVisible();
    await user.click(screen.getByRole("link", { name: "Q-2027-0001" }));
    expect(
      await screen.findByRole("heading", { name: "Quote Q-2027-0001", level: 1 }),
    ).toBeVisible();
    expect(screen.queryByText(said)).toBeNull();
  });

  it("decline a quote, which then cannot be accepted", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "Q-2027-0001" }));
    await user.click(await screen.findByRole("button", { name: "Mark as declined" }));
    expect(lastOf(dispatched, "declineQuote")).toMatchObject({ id: "doc-quote" });
    expect(await screen.findByText("Marked Q-2027-0001 as declined.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Mark as accepted" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Make an invoice" })).toBeNull();
  });
});

describe("repeating invoices", () => {
  it("make an issued invoice repeat, and open the template it is made from", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    await user.click(await screen.findByRole("button", { name: "Repeat" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Repeat this invoice" }));
    // Each one is left to be looked over unless chosen otherwise.
    expect(drawer.getByLabelText("Each invoice is")).toHaveDisplayValue(
      "Left as a draft to look over",
    );
    await user.selectOptions(drawer.getByLabelText("Each invoice is"), "Issued at once");
    await user.click(drawer.getByRole("button", { name: "Repeat it" }));

    await waitFor(() =>
      expect(lastOf(dispatched, "repeatInvoice")).toMatchObject({
        issue: true,
        entry: "automatic",
        enabled: true,
        repeat: { every: "monthly", interval: 1 },
      }),
    );
    expect(
      await screen.findByRole("heading", { name: "Repeating invoice", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("The invoice now repeats. This is its template.")).toBeVisible();
    expect(screen.getByRole("link", { name: "Back to schedules" })).toBeVisible();
    // A template is dated by its schedule, so it has no dates of its own to type.
    expect(screen.queryByLabelText("Date")).toBeNull();

    // Changing how it repeats saves what was typed in its lines first, and then goes ahead.
    const quantity = screen.getByLabelText("Line 1: Quantity");
    await user.clear(quantity);
    await user.type(quantity, "7");
    await user.click(screen.getByRole("button", { name: "Change how it repeats" }));
    expect(await screen.findByRole("dialog")).toBeVisible();
    expect(lastOf(dispatched, "saveInvoice")).toMatchObject({ lines: [{ quantity: "7" }] });
  });

  it("say among the schedules that one was deleted, its schedule with it", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    await user.click(await screen.findByRole("button", { name: "Repeat" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Repeat this invoice" }));
    await user.click(drawer.getByRole("button", { name: "Repeat it" }));
    expect(
      await screen.findByRole("heading", { name: "Repeating invoice", level: 1 }),
    ).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Delete the repeating invoice" }));
    const question = within(
      await screen.findByRole("alertdialog", { name: "Delete this repeating invoice?" }),
    );
    await user.click(question.getByRole("button", { name: "Delete the repeating invoice" }));

    expect(await screen.findByText("Deleted the repeating invoice.")).toBeVisible();
    expect(screen.getByRole("heading", { name: "Schedules", level: 1 })).toBeVisible();
    expect(lastOf(dispatched, "deleteInvoice")).toBeDefined();
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
