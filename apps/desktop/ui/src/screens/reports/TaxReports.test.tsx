// The reconciliation report and the tax summaries as a person meets them, with a stand-in for
// the engine. Its Checking was reconciled to 30 September and to 31 October 2026; its ledger
// spent 54.20 on groceries and 80.00 dining out in November 2026.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openReports() {
  const fake = fakeEngine();
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Reports" }));
  expect(await screen.findByRole("heading", { name: "Reports", level: 1 })).toBeVisible();
  return { ...fake, user };
}

async function open(title: string) {
  const opened = await openReports();
  await opened.user.click(screen.getByRole("link", { name: new RegExp(`^${title}`) }));
  expect(await screen.findByRole("heading", { name: title, level: 1 })).toBeVisible();
  return opened;
}

const rowOf = (name: string) => screen.findByRole("row", { name: new RegExp(`^${name}`) });

describe("reconciliation and tax", () => {
  it("lists the reconciliation report and the tax summaries apart from the statements", async () => {
    await openReports();
    const group = within(screen.getByRole("region", { name: "Reconciliation and tax" }));
    expect(
      group.getAllByRole("link").map((link) => link.querySelector("span")?.textContent),
    ).toEqual(["Reconciliation", "Sales tax, VAT or GST", "Tax lines"]);
    const statements = within(screen.getByRole("region", { name: "Statements" }));
    expect(statements.queryByRole("link", { name: /^Tax lines/ })).toBeNull();
  });

  it("sets out a reconciliation, from the statement's balance to the book's", async () => {
    const { user } = await open("Reconciliation");

    expect(screen.getByText("Assets:Checking · statement of 10/31/2026")).toBeVisible();
    const tile = (label: string) =>
      screen.getByText(label, { selector: ".tile .label" }).closest(".tile");
    expect(tile("Statement balance")).toHaveTextContent("$2,300.00");
    expect(tile("Balance in the book")).toHaveTextContent("$2,265.80");
    expect(tile("Statement and book")).toHaveTextContent("Agree");

    const summary = within(screen.getByRole("region", { name: "From the statement to the book" }));
    expect(summary.getByRole("row", { name: /^Money in on the statement/ })).toHaveTextContent(
      "2,500.00",
    );
    expect(
      summary.getByRole("row", { name: /^Money out not yet on the statement/ }),
    ).toHaveTextContent("(54.20)");
    expect(
      summary.getByRole("row", { name: /^Balance in the book on 10\/31\/2026/ }),
    ).toBeVisible();

    const covered = within(screen.getByRole("region", { name: "On the statement: 2 lines" }));
    expect(covered.getByRole("link", { name: "Rent" })).toHaveAttribute(
      "href",
      expect.stringContaining("amount%3A1200.00"),
    );
    const outstanding = within(
      screen.getByRole("region", { name: "Not yet on the statement on 10/31/2026" }),
    );
    expect(outstanding.getByRole("row", { name: /Corner shop/ })).toHaveTextContent("Not yet");
    // The day it was finished is the reader's own, though it was the 3rd already in UTC.
    expect(screen.getByText("Finished by owner on 11/02/2026")).toBeVisible();

    await user.selectOptions(screen.getByRole("combobox", { name: "Statement" }), "09/30/2026");
    expect(await screen.findByText("Assets:Checking · statement of 09/30/2026")).toBeVisible();
    expect(
      await screen.findByText("Everything in the book by then was on the statement."),
    ).toBeVisible();
  });

  it("saves a reconciliation as a file in the screen's words", async () => {
    const { user, saved } = await open("Reconciliation");
    await user.click(screen.getByRole("button", { name: "Export" }));
    await user.click(await screen.findByRole("menuitem", { name: "PDF document" }));
    await screen.findByText(/^Saved C:/);
    const report = saved[0]?.query.report;
    expect(report?.title).toBe("Reconciliation of Assets:Checking");
    // A file's name cannot hold a colon.
    expect(saved[0]?.name).toBe("Reconciliation of Assets Checking 2026-10-31");
    expect(report?.rows.find((row) => row.style === "check")?.cells[2]?.text).toBe("Agree");
    expect(report?.rows.some((row) => row.cells[1]?.text === "Corner shop")).toBe(true);
    expect(report?.notes).toContain("Finished by owner on 11/02/2026");
  });

  it("counts the sales tax accounts a person chooses", async () => {
    const { user } = await open("Sales tax, VAT or GST");
    expect(
      screen.getByText(/^Found from the book: the tax in none; sales in none; purchases in none\./),
    ).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Choose the accounts" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Sales tax accounts" }));
    const purchases = within(drawer.getByRole("group", { name: "Where purchases are kept" }));
    await user.click(purchases.getByRole("checkbox", { name: "Groceries" }));
    const tax = within(drawer.getByRole("group", { name: "Where the tax is kept" }));
    await user.click(tax.getByRole("checkbox", { name: "Credit card" }));
    await user.click(drawer.getByRole("button", { name: "Count these" }));

    expect(
      await screen.findByText(
        /^Counted: the tax in Liabilities:Credit card; sales in none; purchases in Expenses:Groceries\./,
      ),
    ).toBeVisible();
    // A tenth of the groceries, in the stand-in's sums.
    expect(await rowOf("Total tax on purchases")).toHaveTextContent("5.42");
    expect(window.location.hash).toContain("purchases=Expenses");
  });

  it("adds tax lines, each adding up the accounts chosen for it", async () => {
    const { user } = await open("Tax lines");
    expect(screen.getByRole("heading", { name: "No lines yet" })).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Add lines" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Tax lines" }));
    await user.type(drawer.getByRole("textbox", { name: "Name of line 1" }), "Food");
    const line = within(drawer.getByRole("region", { name: "Line 1" }));
    await user.click(line.getByRole("checkbox", { name: "Groceries" }));
    await user.click(line.getByRole("checkbox", { name: "Dining out" }));
    await user.click(drawer.getByRole("button", { name: "Use these lines" }));

    expect(await rowOf("Food")).toHaveTextContent("134.20");
    expect(await rowOf("Expenses:Groceries")).toHaveTextContent("54.20");
    expect(screen.getByText(/^1 line, each adding up the accounts chosen for it/)).toBeVisible();

    // A line needs a name.
    await user.click(screen.getByRole("button", { name: "Change the lines" }));
    const again = within(await screen.findByRole("dialog", { name: "Tax lines" }));
    await user.clear(again.getByRole("textbox", { name: "Name of line 1" }));
    await user.click(again.getByRole("button", { name: "Use these lines" }));
    expect(await again.findByText("Give each tax line a name.")).toBeVisible();
    await waitFor(() => expect(screen.getByRole("dialog", { name: "Tax lines" })).toBeVisible());
  });
});
