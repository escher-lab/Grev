// The Explorer and saved reports as a person meets them, with a stand-in for the engine. Its
// ledger spent 54.20 on groceries ("Weekly shop") and 80.00 dining out ("Dinner") in November
// 2026, and its reports are asked for on 21 November 2026.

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

async function openExplorer() {
  const opened = await openReports();
  await opened.user.click(screen.getByRole("link", { name: /^Explorer/ }));
  expect(await screen.findByRole("heading", { name: "Explorer", level: 1 })).toBeVisible();
  await screen.findByRole("table");
  return opened;
}

const rowOf = (name: string) => screen.findByRole("row", { name: new RegExp(`^${name}`) });

describe("the Explorer", () => {
  it("adds up spending by category, month by month, each figure opening its rows", async () => {
    const { user } = await openExplorer();

    const table = within(screen.getByRole("table"));
    expect(table.getByRole("columnheader", { name: "Nov 2026" })).toBeVisible();
    expect(table.getAllByRole("columnheader")).toHaveLength(14);
    expect(await rowOf("Groceries")).toHaveTextContent("54.20");
    expect(await rowOf("Dining out")).toHaveTextContent("80.00");
    expect(await rowOf("Total")).toHaveTextContent("134.20");

    const groceries = screen.getByRole("link", {
      name: "Transactions behind 54.20: Groceries, Nov 2026",
    });
    // Spaces in an address are written as plus signs.
    const address = decodeURIComponent((groceries.getAttribute("href") ?? "").replace(/\+/g, " "));
    expect(address).toContain("/account/Expenses:Groceries");
    expect(address).toContain("from:2026-01-01 to:2026-12-31 from:2026-11-01 to:2026-11-30");
    expect(address).toContain("sub=1");
    expect(address).toContain("report=explore");

    await user.click(groceries);
    expect(
      await screen.findByRole("heading", { name: "Groceries and the accounts below it", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("The transactions behind a figure in the Explorer")).toBeVisible();
  });

  it("groups by what the reader chooses, keeping it in the address", async () => {
    const { user, engine } = await openExplorer();

    await user.selectOptions(screen.getByRole("combobox", { name: "Rows" }), "Description");
    await user.selectOptions(screen.getByRole("combobox", { name: "Columns" }), "One column");
    expect(await rowOf("Weekly shop")).toHaveTextContent("54.20");
    expect(await rowOf("Dinner")).toHaveTextContent("80.00");
    expect(
      screen.getByRole("link", { name: "Transactions behind 54.20: Weekly shop, Total" }),
    ).toBeVisible();
    expect(window.location.hash).toContain("rows=description");
    expect(window.location.hash).toContain("columns=none");

    await user.selectOptions(screen.getByRole("combobox", { name: "Show" }), "Transactions");
    await waitFor(async () => expect(await rowOf("Weekly shop")).toHaveTextContent(/1$/));
    const asked = await engine.explore({
      rows: ["description"],
      measure: "transactions",
      accounts: ["Expenses"],
      filter: "",
      own: false,
      today: "2026-11-21",
    });
    expect(asked.totals).toEqual(["2"]);
  });

  it("groups by whom the money went to, each contact opening their rows", async () => {
    const { user } = await openExplorer();

    await user.selectOptions(
      screen.getByRole("combobox", { name: "Rows" }),
      "Customer, supplier or employee",
    );
    await user.selectOptions(screen.getByRole("combobox", { name: "Columns" }), "One column");
    expect(await rowOf("Harbor Lane Bakery \\(made up\\)")).toHaveTextContent("54.20");
    expect(await rowOf("No contact")).toHaveTextContent("80.00");
    expect(window.location.hash).toContain("rows=contact");

    const bakery = screen.getByRole("link", {
      name: "Transactions behind 54.20: Harbor Lane Bakery (made up), Total",
    });
    const address = decodeURIComponent((bakery.getAttribute("href") ?? "").replace(/\+/g, " "));
    expect(address).toContain('contact:"Harbor Lane Bakery (made up)"');
    // Those with no one have no register term, so their figure opens nothing.
    expect(
      screen.queryByRole("link", { name: /^Transactions behind 80\.00: No contact/ }),
    ).not.toBeInTheDocument();
  });

  it("saves an exploration by name, renames it and deletes it", async () => {
    const { user, dispatched } = await openExplorer();

    await user.click(screen.getByRole("button", { name: "Save" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Save this report" }));
    await user.type(drawer.getByRole("textbox", { name: "Name" }), "Spending by month");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    expect(
      await screen.findByRole("heading", { name: "Spending by month", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("Saved the report “Spending by month”")).toBeVisible();
    const save = dispatched.find((command) => command.type === "saveReport");
    expect(save).toMatchObject({
      name: "Spending by month",
      definition: { kind: "exploration", rows: ["account:2"], columns: "month" },
    });
    expect(save && "definition" in save && "today" in save.definition).toBe(false);

    await user.click(screen.getByRole("button", { name: "Saved report" }));
    await user.click(await screen.findByRole("menuitem", { name: "Rename" }));
    const rename = within(await screen.findByRole("dialog", { name: "Rename the report" }));
    const name = rename.getByRole("textbox", { name: "Name" });
    await user.clear(name);
    await user.type(name, "Monthly spending");
    await user.click(rename.getByRole("button", { name: "Save" }));
    expect(
      await screen.findByRole("heading", { name: "Monthly spending", level: 1 }),
    ).toBeVisible();

    await user.click(screen.getByRole("link", { name: "All reports" }));
    const saved = within(await screen.findByRole("region", { name: "Saved reports" }));
    await user.click(saved.getByRole("link", { name: /^Monthly spending/ }));
    expect(
      await screen.findByRole("heading", { name: "Monthly spending", level: 1 }),
    ).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Saved report" }));
    await user.click(await screen.findByRole("menuitem", { name: "Delete" }));
    const confirm = within(
      await screen.findByRole("alertdialog", {
        name: "Delete the saved report “Monthly spending”?",
      }),
    );
    await user.click(confirm.getByRole("button", { name: "Delete" }));
    expect(await screen.findByRole("heading", { name: "Explorer", level: 1 })).toBeVisible();
    expect(dispatched.map((command) => command.type)).toEqual(
      expect.arrayContaining(["saveReport", "editReport", "deleteReport"]),
    );
  });

  it("saves an exploration as a workbook in the screen's words", async () => {
    const { user, saved } = await openExplorer();
    await user.selectOptions(screen.getByRole("combobox", { name: "Columns" }), "One column");
    await rowOf("Groceries");

    await user.click(screen.getByRole("button", { name: "Export" }));
    await user.click(await screen.findByRole("menuitem", { name: "Excel workbook" }));
    await screen.findByText(/^Saved C:/);
    const report = saved[0]?.query.report;
    expect(report?.title).toBe("Explorer");
    expect(report?.lines).toEqual(["2026", "Total in Expenses, in USD"]);
    expect(report?.columns.map((column) => column.head)).toEqual([
      "Accounts, second level",
      "Total",
    ]);
    expect(report?.rows.map((row) => row.cells.map((cell) => cell.text))).toEqual([
      ["Groceries", "54.20"],
      ["Dining out", "80.00"],
      ["Total", "134.20"],
    ]);
    expect(report?.rows.at(-1)?.style).toBe("total");
  });

  it("refuses a name another saved report has, in words", async () => {
    const { user } = await openExplorer();
    for (const attempt of [0, 1]) {
      await user.click(
        screen.getByRole("button", { name: attempt === 0 ? "Save" : "Saved report" }),
      );
      if (attempt === 1) {
        await user.click(await screen.findByRole("menuitem", { name: "Save as a new report" }));
      }
      const drawer = within(await screen.findByRole("dialog"));
      const name = drawer.getByRole("textbox", { name: "Name" });
      await user.clear(name);
      await user.type(name, "Spending");
      await user.click(drawer.getByRole("button", { name: "Save" }));
      if (attempt === 1) {
        expect(
          await drawer.findByText(
            "A report is already saved as “Spending”. Give this one another name.",
          ),
        ).toBeVisible();
      }
    }
  });
});

describe("a saved statement", () => {
  it("keeps its options, and saves them again once they change", async () => {
    const { user, dispatched } = await openReports();
    await user.click(screen.getByRole("link", { name: /^Income statement/ }));
    expect(
      await screen.findByRole("heading", { name: "Income statement", level: 1 }),
    ).toBeVisible();

    await user.click(await screen.findByRole("button", { name: "Save" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Save this report" }));
    await user.type(drawer.getByRole("textbox", { name: "Name" }), "Earnings");
    await user.type(drawer.getByRole("textbox", { name: "Notes" }), "For the accountant");
    await user.click(drawer.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("heading", { name: "Earnings", level: 1 })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Save changes" })).toBeNull();

    // Shown by month, it differs from what was saved, and can be saved again.
    await user.click(screen.getByRole("button", { name: "Months" }));
    await user.click(await screen.findByRole("button", { name: "Save changes" }));
    expect(await screen.findByText("Saved the changes to “Earnings”")).toBeVisible();
    const edit = dispatched.find((command) => command.type === "editReport");
    expect(edit).toMatchObject({
      definition: { kind: "statement", report: "income-statement", by: "month" },
    });

    // Listed with what it is and its notes, and opened as it was saved.
    await user.click(screen.getByRole("link", { name: "All reports" }));
    const saved = within(await screen.findByRole("region", { name: "Saved reports" }));
    const link = saved.getByRole("link", { name: /^Earnings/ });
    expect(link).toHaveTextContent("Income statement · For the accountant");
    await user.click(link);
    expect(await screen.findByRole("heading", { name: "Earnings", level: 1 })).toBeVisible();
    expect(window.location.hash).toContain("by=month");
    expect(screen.getByRole("button", { name: "Months" })).toHaveAttribute("aria-pressed", "true");
  });
});
