// The business reports as a person meets them, with a stand-in for the engine: a made-up bakery
// owes two invoices, one part paid and past due; a made-up cafe owes one long past due; a
// made-up paper mill is owed for a bill. Sales are taxed by a state and a city, one sale is
// exempt for resale, and one job earns more than it costs.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, onTestFinished, vi } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";
import { readBusinessSearch, sumOf } from "./business";

async function openBusinessReport(title: string) {
  const fake = fakeEngine();
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Reports" }));
  const group = within(await screen.findByRole("region", { name: "Business" }));
  await user.click(group.getByRole("link", { name: new RegExp(`^${title}`) }));
  expect(await screen.findByRole("heading", { name: title, level: 1 })).toBeVisible();
  return { ...fake, user };
}

/** The rows of a table under its head, each as its words. */
function bodyRows(table: HTMLElement): string[] {
  return within(table)
    .getAllByRole("row")
    .slice(1)
    .map((row) => row.textContent ?? "");
}

describe("business reports", () => {
  it("are listed together on the Reports screen", async () => {
    const fake = fakeEngine();
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: "Reports" }));
    const group = within(await screen.findByRole("region", { name: "Business" }));
    const titles = group
      .getAllByRole("link")
      .map((link) => link.querySelector(".report-link-title")?.textContent);
    expect(titles).toEqual([
      "Receivables ageing",
      "Payables ageing",
      "Statement of account",
      "Sales by customer",
      "Purchases by supplier",
      "Sales tax by jurisdiction",
      "Tax by code",
      "Job profit",
      "Invoice journal",
    ]);
  });

  it("age what customers owe, in the order asked for, and open a customer's statement", async () => {
    const { user } = await openBusinessReport("Receivables ageing");
    const table = await screen.findByRole("table", {
      name: "What is owed, by contact and by how long it has been due",
    });
    expect(bodyRows(table)[0]).toMatch(/^Harbor Lane Bakery \(made up\)/);
    expect(within(table).getByRole("row", { name: /^Harbor Lane Bakery/ })).toHaveTextContent(
      "350.00",
    );
    expect(within(table).getByRole("row", { name: /^Total/ })).toHaveTextContent("400.00");
    // What is owed is counted before credits, as the Overview counts it, and the cafe's credit
    // stands apart.
    expect(screen.getByText("Owed to you").closest(".tile")).toHaveTextContent("430.00");
    expect(screen.getByText("Credit on account").closest(".tile")).toHaveTextContent("($30.00)");
    // Overdue is all that is past its due day: the bakery's 250.00 and the cafe's 80.00.
    expect(screen.getByText("Overdue").closest(".tile")).toHaveTextContent("330.00");

    await user.selectOptions(screen.getByRole("combobox", { name: "Order" }), "Oldest first");
    await waitFor(() =>
      expect(bodyRows(screen.getByRole("table", { name: /^What is owed/ }))[0]).toMatch(
        /^Old Pier Cafe/,
      ),
    );

    await user.click(screen.getByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    expect(
      await screen.findByRole("heading", { name: "Statement of account", level: 1 }),
    ).toBeVisible();
    const account = within(
      await screen.findByRole("table", { name: "The account of Harbor Lane Bakery (made up)" }),
    );
    expect(account.getByRole("row", { name: /^Owed before/ })).toHaveTextContent("0.00");
    expect(account.getByRole("link", { name: "INV-2026-0001" })).toBeVisible();
    expect(account.getByText("Part payment by card")).toBeVisible();
    expect(account.getByRole("row", { name: /^Owed on/ })).toHaveTextContent("350.00");
  });

  it("ask whose statement to show, and save it as a letter", async () => {
    const { user, letters } = await openBusinessReport("Statement of account");
    expect(await screen.findByRole("heading", { name: "Whose statement?" })).toBeVisible();
    // Nothing to save or make a file of until it is someone's.
    expect(screen.queryByRole("button", { name: "Export" })).toBeNull();

    await user.selectOptions(
      screen.getByRole("combobox", { name: "Contact" }),
      "Harbor Lane Bakery (made up)",
    );
    await screen.findByRole("table", { name: "The account of Harbor Lane Bakery (made up)" });
    expect(screen.getByRole("table", { name: "What is owed, by when it fell due" })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Save as a letter" }));
    await waitFor(() =>
      expect(letters).toContainEqual(
        expect.objectContaining({ kind: "statement", contact: "contact-bakery" }),
      ),
    );
    expect(await screen.findByText(/^Saved the statement letter to /)).toBeVisible();
  });

  it("open a customer's documents from their sales", async () => {
    const { user } = await openBusinessReport("Sales by customer");
    const table = within(await screen.findByRole("table", { name: "Sales by customer" }));
    expect(table.getByRole("row", { name: /^Harbor Lane Bakery/ })).toHaveTextContent("362.54");
    expect(table.getByRole("row", { name: /^Total/ })).toHaveTextContent("442.54");

    await user.click(table.getByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    expect(await screen.findByRole("heading", { name: "Invoice journal", level: 1 })).toBeVisible();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Contact" })).toHaveDisplayValue(
        "Harbor Lane Bakery (made up)",
      ),
    );
    expect(screen.getByRole("combobox", { name: "Documents" })).toHaveDisplayValue("Sales only");
    const journal = screen.getByRole("table", { name: "The documents over the dates" });
    expect(bodyRows(journal)).toHaveLength(3);
    expect(within(journal).getByRole("row", { name: /^2 documents/ })).toHaveTextContent("100.00");
    // Every row is the bakery's, so no column repeats their name.
    expect(within(journal).queryByRole("columnheader", { name: "Contact" })).toBeNull();
  });

  it("add up sales tax by jurisdiction, with what was not taxed by why", async () => {
    const { user } = await openBusinessReport("Sales tax by jurisdiction");
    const table = within(
      await screen.findByRole("table", { name: "Sales and tax by jurisdiction" }),
    );
    expect(table.getByRole("row", { name: /^Washington/ })).toHaveTextContent("6.5%");
    expect(table.getByRole("row", { name: /^Exempt: resale/ })).toHaveTextContent("80.00");
    expect(table.getByRole("row", { name: /^All sales/ })).toHaveTextContent("502.54");
    expect(
      screen.getByText(
        "A sale taxed by more than one jurisdiction is counted under each, but once in the taxable sales.",
      ),
    ).toBeVisible();

    // A jurisdiction opens what it taxed, its part of each document by tax point.
    await user.click(table.getByRole("link", { name: "Seattle (made up)" }));
    expect(await screen.findByRole("heading", { name: "Invoice journal", level: 1 })).toBeVisible();
    expect(await screen.findByText("Taxed by Seattle (made up)")).toBeVisible();
    const journal = screen.getByRole("table", { name: "The documents over the dates" });
    expect(within(journal).getByRole("columnheader", { name: "Tax point" })).toBeVisible();
    expect(within(journal).getByRole("columnheader", { name: "Document total" })).toBeVisible();
    expect(within(journal).getByRole("columnheader", { name: "Contact" })).toBeVisible();

    await user.click(
      screen.getByRole("button", { name: "Remove the choice: Taxed by Seattle (made up)" }),
    );
    await waitFor(() => expect(screen.queryByText("Taxed by Seattle (made up)")).toBeNull());
    // The keyboard stays in the strip, on its last control.
    expect(screen.getByRole("combobox", { name: "Documents" })).toHaveFocus();
    expect(
      within(screen.getByRole("table", { name: "The documents over the dates" })).getByRole(
        "columnheader",
        { name: "Open" },
      ),
    ).toBeVisible();
  });

  it("open the sales that were not taxed, by why", async () => {
    const { user } = await openBusinessReport("Sales tax by jurisdiction");
    await user.click(await screen.findByRole("link", { name: "Exempt: resale" }));
    expect(await screen.findByRole("heading", { name: "Invoice journal", level: 1 })).toBeVisible();
    expect(await screen.findByText("Exempt: resale")).toBeVisible();
    expect(screen.getByRole("combobox", { name: "Documents" })).toHaveDisplayValue("Sales only");
    const journal = screen.getByRole("table", { name: "The documents over the dates" });
    // The part of each document that was not taxed, beside its total. There is no tax to show.
    expect(
      within(journal)
        .getAllByRole("columnheader")
        .map((head) => head.textContent),
    ).toEqual(["Tax point", "Number", "What", "Contact", "Not taxed", "Document total"]);
    expect(within(journal).getByRole("row", { name: /^1 document/ })).toHaveTextContent("80.00");
    expect(
      screen.getByText(
        "Not taxed is the part of each document that no tax was charged on for this reason, dated by its tax point.",
      ),
    ).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Remove the choice: Exempt: resale" }));
    await waitFor(() => expect(screen.queryByText("Exempt: resale")).toBeNull());
  });

  it("open what a tax code taxed, and set out each job's margin", async () => {
    // Asked for no dates, job profit is said to run up to today, so today is held at one day.
    // Only Date is faked: the waiting and user-event keep their real timers.
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 11, 21, 12));
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const { user } = await openBusinessReport("Tax by code");
    const table = within(
      await screen.findByRole("table", { name: "Sales and purchases by tax code" }),
    );
    expect(table.getByRole("row", { name: /^No tax code/ })).toHaveTextContent("120.00");
    await user.click(table.getByRole("link", { name: "SEA" }));
    expect(await screen.findByText("Taxed under SEA")).toBeVisible();
    expect(
      screen.getByText("Taxed and tax are each document’s part under SEA, dated by its tax point."),
    ).toBeVisible();

    await user.click(screen.getByRole("link", { name: "All reports" }));
    const group = within(await screen.findByRole("region", { name: "Business" }));
    await user.click(group.getByRole("link", { name: /^Job profit/ }));
    const jobs = within(
      await screen.findByRole("table", { name: "Income, costs and margin by job" }),
    );
    const row = jobs.getByRole("row", { name: /^Shop fit-out/ });
    expect(row).toHaveTextContent("268.64");
    expect(row).toHaveTextContent("Open");
    // Asked for no dates, it covers each job's whole life, and the strip and the title say so.
    expect(screen.getByRole("combobox", { name: "Dates" })).toHaveDisplayValue("Every date");
    expect(screen.getByText("Everything up to 12/21/2026")).toBeVisible();

    await user.selectOptions(screen.getByRole("combobox", { name: "Dates" }), "Last year");
    await waitFor(() => expect(screen.queryByText(/^Everything up to/)).toBeNull());
    await user.selectOptions(screen.getByRole("combobox", { name: "Dates" }), "Every date");
    expect(await screen.findByText("Everything up to 12/21/2026")).toBeVisible();
  });

  it("open what is under no tax code, on both sides, as that row adds it up", async () => {
    const { user, queried, saved } = await openBusinessReport("Tax by code");
    const table = within(
      await screen.findByRole("table", { name: "Sales and purchases by tax code" }),
    );
    const none = table.getByRole("row", { name: /^No tax code/ });
    expect(none).toHaveTextContent("80.00");
    expect(none).toHaveTextContent("120.00");
    await user.click(within(none).getByRole("link", { name: "No tax code" }));

    // The sale and the bill, each with the part of it that has no code, and no tax to show.
    const journal = await screen.findByRole("table", { name: "The documents over the dates" });
    expect(
      within(journal)
        .getAllByRole("columnheader")
        .map((head) => head.textContent),
    ).toEqual(["Tax point", "Number", "What", "Contact", "Not taxed", "Document total"]);
    expect(within(journal).getByRole("row", { name: /Invoice/ })).toHaveTextContent("80.00");
    expect(within(journal).getByRole("row", { name: /Bill/ })).toHaveTextContent("120.00");
    expect(within(journal).getByRole("row", { name: /^2 documents/ })).toHaveTextContent("200.00");
    const note =
      "Not taxed is the part of each document that has no tax code, dated by its tax point.";
    expect(screen.getByText(note)).toBeVisible();
    const asked = queried.flatMap((one) => (one.type === "businessReport" ? [one] : []));
    expect(asked.at(-1)).toMatchObject({ report: "invoice-journal", noTaxCode: true });

    // Its file says so too.
    await user.click(screen.getByRole("button", { name: "Export" }));
    await user.click(await screen.findByRole("menuitem", { name: "PDF document" }));
    await waitFor(() => expect(saved).toHaveLength(1));
    const report = saved[0]?.query.report;
    expect(report?.lines).toContain("Under no tax code");
    expect(report?.columns.map((column) => column.head)).toEqual([
      "Tax point",
      "Number",
      "What",
      "Contact",
      "Not taxed",
      "Document total",
    ]);

    await user.click(screen.getByRole("button", { name: "Remove the choice: Under no tax code" }));
    await waitFor(() => expect(screen.queryByText("Under no tax code")).toBeNull());
    expect(screen.queryByText(note)).toBeNull();
  });

  it("make a file in the screen's words, and save by name with their choices", async () => {
    const { user, saved, dispatched } = await openBusinessReport("Receivables ageing");
    await screen.findByRole("table", { name: /^What is owed/ });

    await user.click(screen.getByRole("button", { name: "Export" }));
    await user.click(await screen.findByRole("menuitem", { name: "PDF document" }));
    await waitFor(() => expect(saved).toHaveLength(1));
    const report = saved[0]?.query.report;
    expect(report?.title).toBe("Receivables ageing");
    expect(report?.columns.map((column) => column.head)).toEqual([
      "Contact",
      "Not yet due",
      "1 to 30 days",
      "31 to 60 days",
      "61 to 90 days",
      "Over 90 days",
      "Credit",
      "Total",
      "Oldest due",
    ]);
    expect(report?.lines).toContain("Days past due");
    expect(report?.rows[0]?.cells[0]?.text).toBe("Harbor Lane Bakery (made up)");
    expect(report?.rows[0]?.cells[3]).toMatchObject({ amount: { value: "250.00", places: 2 } });

    await user.click(screen.getByRole("button", { name: "Save" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Save this report" }));
    await user.type(drawer.getByRole("textbox", { name: "Name" }), "Who owes us");
    await user.click(drawer.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "saveReport",
          name: "Who owes us",
          definition: expect.objectContaining({ kind: "business", report: "receivables-ageing" }),
        }),
      ),
    );
    const saving = dispatched.find((command) => command.type === "saveReport");
    expect(saving?.type === "saveReport" && "today" in saving.definition).toBe(false);
    expect(await screen.findByRole("heading", { name: "Who owes us", level: 1 })).toBeVisible();
  });
});

describe("send reminders", () => {
  it("lists who is past due, sends the next reminder, and asks before taking it back", async () => {
    const { user, letters, dispatched } = await openBusinessReport("Receivables ageing");
    await user.click(await screen.findByRole("button", { name: "Send reminders" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Send reminders" }));
    const bakery = (
      await drawer.findByRole("link", { name: "Harbor Lane Bakery (made up)" })
    ).closest("li") as HTMLElement;
    expect(within(bakery).getByText("1 invoice past due, the oldest by 50 days")).toBeVisible();
    expect(within(bakery).getByText("First reminder")).toBeVisible();
    expect(drawer.getByText("No reminder has been sent yet.")).toBeVisible();

    await user.click(within(bakery).getByRole("button", { name: "Send a first reminder" }));
    await waitFor(() =>
      expect(letters).toContainEqual(
        expect.objectContaining({ kind: "reminder", contact: "contact-bakery" }),
      ),
    );
    expect(
      await drawer.findByText(/^Sent Harbor Lane Bakery \(made up\) a first reminder, saved to /),
    ).toBeVisible();
    // The next one goes up a level, and the one sent is listed.
    expect(await drawer.findByRole("button", { name: "Send a second reminder" })).toBeVisible();
    const history = within(drawer.getByRole("table", { name: "Reminders sent" }));
    expect(history.getByRole("row", { name: /Harbor Lane Bakery/ })).toHaveTextContent(
      "First reminder",
    );

    // The drawer closes from its head, or from its foot.
    const [, foot] = drawer.getAllByRole("button", { name: "Close" });
    await user.click(foot as HTMLElement);
    await user.click(screen.getByRole("button", { name: "Undo" }));
    const question = within(
      await screen.findByRole("alertdialog", {
        name: /Undo: Send Harbor Lane Bakery \(made up\) a reminder/,
      }),
    );
    await user.click(question.getByRole("button", { name: "Undo it" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(expect.objectContaining({ type: "undoConfirmed" })),
    );
  });
});

describe("a business report's address", () => {
  it("keeps only what it can use", () => {
    expect(
      readBusinessSearch({
        preset: "last_month",
        from: "2026-02-30x",
        to: "2026-03-31",
        issued: "1",
        sort: "largest",
        side: "purchases",
        contact: " contact-bakery ",
        taxCode: "",
      }),
    ).toEqual({
      preset: "last_month",
      to: "2026-03-31",
      issued: 1,
      side: "purchases",
      contact: "contact-bakery",
    });
  });

  it("adds figures exactly, in the currency's places", () => {
    expect(sumOf(["0.10", "0.20"], 2)).toBe("0.30");
    expect(sumOf(["-5.00", "1.25"], 2)).toBe("-3.75");
    expect(sumOf(["12", "3"], 0)).toBe("15");
    expect(sumOf([], 2)).toBe("0.00");
  });
});
