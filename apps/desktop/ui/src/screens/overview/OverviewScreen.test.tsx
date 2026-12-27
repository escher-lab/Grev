// The Overview as a person meets it, with a stand-in for the engine. Its book spent 134.20 in
// November 2026, on groceries and dining out, nothing was earned this year, and its budget
// plans 300.00 for the month, 50.00 of it for groceries.

import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openOverview(fake = fakeEngine()) {
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  expect(await screen.findByRole("heading", { name: "Overview", level: 1 })).toBeVisible();
  // The figures come once the engine answers.
  await screen.findByText("Net worth", { selector: ".tile .label" });
  return { ...fake, user };
}

/** A tile, by its name. */
function tile(label: string): HTMLElement {
  const found = screen.getByText(label, { selector: ".tile .label" }).closest(".tile");
  if (!(found instanceof HTMLElement)) {
    throw new Error(`There is no tile ${label}.`);
  }
  return found;
}

describe("the Overview", () => {
  it("is where a book opens, first in the bar, with the headline figures", async () => {
    await openOverview();

    expect(screen.getByRole("link", { name: "Overview" })).toHaveAttribute("aria-current", "page");
    expect(tile("Net worth")).toHaveTextContent("$1,370.00");
    expect(tile("Net worth")).toHaveTextContent("Up 1,370.00 since 01/01/2026");
    expect(tile("Income this month")).toHaveTextContent("$0.00");
    expect(tile("Spending this month")).toHaveTextContent("$134.20");
    expect(tile("Spending this month")).toHaveTextContent("Last month 0.00");
    expect(tile("Left to spend")).toHaveTextContent("$165.80");
    expect(tile("Left to spend")).toHaveTextContent("Of 300.00 planned for Nov 2026");
    expect(
      screen.getByText("1 account in EUR is shown in EUR and not added into the totals."),
    ).toBeVisible();
  });

  it("says what needs attention, each leading to where it is dealt with", async () => {
    const { user, engine } = await openOverview();
    const book = (await engine.session()).book;
    const attention = within(await screen.findByRole("region", { name: "Needs attention" }));

    if ((book?.waitingLines ?? 0) > 0) {
      expect(attention.getByRole("link", { name: /in the inbox$/ })).toHaveAttribute(
        "href",
        "/#/inbox",
      );
    }
    if ((book?.documentsToReview ?? 0) > 0) {
      expect(attention.getByRole("link", { name: /to be reviewed$/ })).toHaveAttribute(
        "href",
        "/#/documents",
      );
    }
    const over = attention.getByRole("link", {
      name: "Expenses:Groceries is over its plan: 54.20 spent of 50.00",
    });
    await user.click(over);
    expect(await screen.findByRole("heading", { name: "Budgets", level: 1 })).toBeVisible();
  });

  it("says when the book has not been copied for a week, or the copies go nowhere else", async () => {
    const uncopied = await openOverview(
      fakeEngine({
        backups: {
          attention: {
            kind: "not_copied",
            folder: "C:\\Books\\Household\\backups",
            since: "2026-12-15T17:00:00Z",
            reason: "full",
          },
        },
      }),
    );
    const line = await screen.findByRole("link", {
      name: "No copy of the book could be made since 12/15/2026: the disk is full",
    });
    await uncopied.user.click(line);
    expect(await screen.findByRole("heading", { name: "Settings", level: 1 })).toBeVisible();
  });

  it("says when nothing has ever reached the second place", async () => {
    await openOverview(
      fakeEngine({
        backups: {
          attention: {
            kind: "place_not_reached",
            folder: "E:\\Copies",
            since: null,
            reason: "missing",
          },
        },
      }),
    );

    expect(
      await screen.findByRole("link", {
        name: "Nothing has reached the second place for copies yet: the folder is not there, as when a disk is not connected",
      }),
    ).toHaveAttribute("href", "/#/settings");
  });

  it("draws net worth over the year, moved through by keyboard, with its figures as a table", async () => {
    const { user } = await openOverview();
    const chart = within(screen.getByRole("figure", { name: "Net worth" }));

    // One mark is reached with Tab, the latest; the arrow keys move between them.
    const latest = chart.getByRole("link", {
      name: "Net worth on 11/21/2026: 1,370.00. Opens the balance sheet.",
    });
    expect(latest).toHaveAttribute("tabindex", "0");
    expect(latest).toHaveAttribute("href", expect.stringContaining("/reports/balance-sheet"));
    latest.focus();
    await user.keyboard("{ArrowLeft}");
    expect(
      chart.getByRole("link", {
        name: "Net worth on 10/31/2026: 1,504.20. Opens the balance sheet.",
      }),
    ).toHaveFocus();

    await user.click(chart.getByRole("button", { name: "Table" }));
    expect(chart.getByRole("cell", { name: "10/31/2026" })).toBeVisible();
    // A heading row, and one for each of twelve months.
    expect(chart.getAllByRole("row")).toHaveLength(13);
  });

  it("shows income and spending month by month, each month opening its income statement", async () => {
    const { user } = await openOverview();
    const chart = within(screen.getByRole("figure", { name: "Income and spending" }));

    // Two series have a legend.
    expect(chart.getByText("Income")).toBeVisible();
    expect(chart.getByText("Spending")).toBeVisible();
    await user.click(
      chart.getByRole("link", {
        name: "November 2026: income 0.00, spending 134.20. Opens the income statement.",
      }),
    );
    expect(
      await screen.findByRole("heading", { name: "Income statement", level: 1 }),
    ).toBeVisible();
    expect(
      screen.getByText("11/01/2026 to 11/21/2026", { selector: ".page-head p" }),
    ).toBeVisible();
  });

  it("ranks this month's spending by category, each opening its register", async () => {
    const { user } = await openOverview();
    const chart = within(screen.getByRole("figure", { name: "Spending by category" }));

    expect(chart.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Dining out80.00",
      "Groceries54.20",
    ]);
    await user.click(chart.getByRole("link", { name: /^Dining out/ }));
    expect(
      await screen.findByRole("heading", {
        name: "Dining out and the accounts below it",
        level: 1,
      }),
    ).toBeVisible();
  });

  it("says what is owed each way where the book keeps a business, and what waits", async () => {
    const { user } = await openOverview();

    // Two invoices owed, one of them late; one bill, due within the week.
    expect(tile("Owed to you")).toHaveTextContent("$950.00");
    expect(tile("Owed to you")).toHaveTextContent("100.00 of it overdue");
    expect(tile("You owe")).toHaveTextContent("$200.00");
    expect(tile("You owe")).toHaveTextContent("200.00 due within seven days");

    const attention = within(screen.getByRole("region", { name: "Needs attention" }));
    // The late invoice leads to the list of just what is overdue.
    expect(attention.getByRole("link", { name: "1 invoice is overdue" })).toHaveAttribute(
      "href",
      "/#/business?state=overdue",
    );
    // The bill leads to the list of just the bills that are due or overdue.
    expect(
      attention.getByRole("link", { name: "1 bill is due within seven days, or overdue" }),
    ).toHaveAttribute("href", "/#/business/purchases?kind=bill&state=due");
    // Every payment is set against something, so none is said to wait.
    expect(attention.queryByRole("link", { name: /not yet set against anything/ })).toBeNull();
    // No bill waits as a draft, so none is said to.
    expect(attention.queryByRole("link", { name: /purchase document/ })).toBeNull();
    await user.click(attention.getByRole("link", { name: "1 sales document waits as a draft" }));
    expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
    expect(await screen.findByRole("link", { name: "Invoice, not yet numbered" })).toBeVisible();
  });

  it("counts the drafts of each side, each leading to the list that holds as many", async () => {
    const fake = fakeEngine();
    // Two bills still to enter, beside the invoice still to issue.
    for (const theirNumber of ["NP-4519", "NP-4520"]) {
      await fake.engine.dispatch({
        type: "saveInvoice",
        kind: "bill",
        contact: "contact-mill",
        theirNumber,
        orderRef: "",
        buyerRef: "",
        notes: "",
        memo: "",
        job: "",
        lines: [],
        costs: [],
      });
    }
    const { user } = await openOverview(fake);
    const attention = within(screen.getByRole("region", { name: "Needs attention" }));
    expect(
      attention.getByRole("link", { name: "1 sales document waits as a draft" }),
    ).toHaveAttribute("href", "/#/business?state=draft");
    await user.click(attention.getByRole("link", { name: "2 purchase documents wait as drafts" }));
    expect(await screen.findAllByRole("link", { name: "Bill, not yet numbered" })).toHaveLength(2);
    expect(screen.queryByRole("link", { name: "Invoice, not yet numbered" })).toBeNull();
  });

  it("says nothing of a business where the book keeps none", async () => {
    render(<App engine={fakeEngine({ business: false }).engine} />);
    expect(await screen.findByText("Net worth", { selector: ".tile .label" })).toBeVisible();
    expect(screen.queryByText("Owed to you")).toBeNull();
    expect(screen.queryByText("You owe")).toBeNull();
  });

  it("says when payments wait to be set against something, leading to them", async () => {
    const user = userEvent.setup();
    render(<App engine={fakeEngine({ payments: true }).engine} />);
    const attention = within(await screen.findByRole("region", { name: "Needs attention" }));
    // The November invoice is paid, so nothing is overdue.
    expect(tile("Owed to you")).toHaveTextContent("None of it overdue");
    await user.click(
      attention.getByRole("link", { name: "1 payment has money not yet set against anything" }),
    );
    // Just that one, though a supplier has been paid too.
    const table = within(await screen.findByRole("table", { name: "Payments received and made" }));
    expect(table.getByRole("row", { name: /Harbor Lane Bakery/ })).toBeVisible();
    expect(table.queryByRole("row", { name: /Northmill Paper/ })).toBeNull();
    expect(screen.getByLabelText("Showing")).toHaveDisplayValue(
      "With money not yet set against anything",
    );
  });
});
