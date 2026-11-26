// Reports as a person meets them, with a stand-in for the engine. Its ledger spent 54.20 on
// groceries and 80.00 dining out in November 2026, both from Checking, and its reports are
// asked for on 21 November 2026.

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

async function openReport(title: string) {
  const opened = await openReports();
  await opened.user.click(screen.getByRole("link", { name: new RegExp(`^${title}`) }));
  expect(await screen.findByRole("heading", { name: title, level: 1 })).toBeVisible();
  return opened;
}

const rowOf = (name: string) => screen.findByRole("row", { name: new RegExp(`^${name}`) });

/** A register's row, by its transaction's words. */
const registerRow = (description: string) =>
  screen.findByRole("row", { name: new RegExp(description) });

/** The link that opens the transactions behind a figure. */
const figure = (amount: string, account: string, dates: string) =>
  screen.findByRole("link", { name: `Transactions behind ${amount}: ${account}, ${dates}` });

describe("reports", () => {
  it("lists the statements, and changes the day the financial year starts", async () => {
    const { user, dispatched } = await openReports();

    for (const title of [
      "Balance sheet",
      "Income statement",
      "Cash flow",
      "Trial balance",
      "Budget against actual",
    ]) {
      expect(screen.getByRole("link", { name: new RegExp(`^${title}`) })).toBeVisible();
    }
    expect(screen.getByText("Your financial year starts on January 1.")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Change" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Financial year" }));
    await user.selectOptions(drawer.getByRole("combobox", { name: "Starts in" }), "April");
    const day = drawer.getByRole("textbox", { name: "On day" });
    await user.clear(day);
    await user.type(day, "6");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(dispatched).toContainEqual({ type: "setYearStart", yearStart: "04-06" }),
    );
    expect(await screen.findByText("The financial year now starts on April 6")).toBeVisible();
    expect(await screen.findByText("Your financial year starts on April 6.")).toBeVisible();
  });

  it("leads a statement with its figures, and says what it left out", async () => {
    await openReport("Balance sheet");

    const table = within(
      await screen.findByRole("table", { name: "Balance sheet, On 11/21/2026" }),
    );
    // The tiles: assets, what is owed, and what that leaves.
    expect(screen.getByText("$1,450.00")).toBeVisible();
    expect(screen.getByText("$80.00")).toBeVisible();
    expect(screen.getByText("$1,370.00")).toBeVisible();
    // The account in euros is shown in euros, and its group says it is not added in.
    expect(within(await rowOf("Euro account")).getByText("100.00")).toBeVisible();
    expect(screen.getByRole("button", { name: "Fold Assets" }).closest("tr")).toHaveTextContent(
      "1 below left out",
    );
    expect(
      screen.getByText("1 account in EUR is shown in EUR and not added into the totals."),
    ).toBeVisible();
    // The check is an icon and a word, not a colour.
    expect(
      within(table.getByRole("row", { name: /^Assets less liabilities and equity/ })).getByText(
        "Balances",
      ),
    ).toBeVisible();
  });

  it("says in words whether a trial balance balances", async () => {
    await openReport("Trial balance");

    expect(screen.getAllByText("$1,634.20")).toHaveLength(2);
    expect(within(await rowOf("Debits less credits")).getByText("Balances")).toBeVisible();
    expect(within(await rowOf("Totals")).getAllByText("1,634.20")).toHaveLength(2);
  });

  it("opens the transactions behind a figure, and goes back to the report", async () => {
    const { user } = await openReport("Income statement");

    await user.click(await figure("54.20", "Expenses:Groceries", "2026"));

    expect(await screen.findByRole("heading", { name: "Groceries", level: 1 })).toBeVisible();
    expect(
      screen.getByText("The transactions behind a figure in the Income statement"),
    ).toBeVisible();
    expect(screen.getByRole("searchbox", { name: "Filter transactions" })).toHaveValue(
      "from:2026-01-01 to:2026-12-31",
    );
    expect(await registerRow("Weekly shop")).toBeVisible();
    expect(screen.queryByRole("row", { name: /Dinner/ })).toBe(null);

    await user.click(screen.getByRole("button", { name: "Back to the report" }));
    expect(
      await screen.findByRole("heading", { name: "Income statement", level: 1 }),
    ).toBeVisible();
  });

  it("opens a group's figure as its account with the accounts below it", async () => {
    const { user } = await openReport("Income statement");

    await user.click(await figure("134.20", "Expenses", "2026"));

    expect(
      await screen.findByRole("heading", { name: "Expenses and the accounts below it", level: 1 }),
    ).toBeVisible();
    expect(screen.getByRole("columnheader", { name: "Sub-account" })).toBeVisible();
    expect(within(await registerRow("Weekly shop")).getByText("Groceries")).toBeVisible();
    expect(within(await registerRow("Dinner")).getByText("Dining out")).toBeVisible();
    // The rows belong to the accounts below, so nothing new is entered here.
    expect(screen.queryByRole("combobox", { name: "Description" })).toBe(null);
  });

  it("moves between figures with the arrow keys, and folds a group", async () => {
    const { user } = await openReport("Income statement");

    // Only one figure is reached by Tab: the first that opens transactions.
    const group = await figure("134.20", "Expenses", "2026");
    expect(group).toHaveAttribute("tabindex", "0");
    group.focus();
    await user.keyboard("{ArrowDown}");
    await waitFor(async () =>
      expect(await figure("54.20", "Expenses:Groceries", "2026")).toHaveFocus(),
    );
    await user.keyboard("{ArrowDown}");
    await waitFor(async () =>
      expect(await figure("80.00", "Expenses:Dining out", "2026")).toHaveFocus(),
    );
    await user.keyboard("{ArrowUp}");
    await waitFor(async () =>
      expect(await figure("54.20", "Expenses:Groceries", "2026")).toHaveFocus(),
    );

    await user.click(screen.getByRole("button", { name: "Fold Expenses" }));
    expect(screen.queryByRole("row", { name: /^Groceries/ })).toBe(null);
    await user.click(screen.getByRole("button", { name: "Unfold Expenses" }));
    expect(await rowOf("Groceries")).toBeVisible();
  });

  it("filters a statement in the register's language, and moves to earlier dates", async () => {
    const { user } = await openReport("Income statement");

    await user.type(screen.getByRole("searchbox", { name: "Filter, as in a register" }), "shop");
    await waitFor(() => expect(screen.queryByRole("row", { name: /^Dining out/ })).toBe(null));
    // A figure opens its rows with the report's filter too.
    expect(await figure("54.20", "Expenses:Groceries", "2026")).toHaveAttribute(
      "href",
      expect.stringContaining("shop"),
    );

    await user.click(screen.getByRole("button", { name: "Earlier dates" }));
    expect(await screen.findByText("Nothing happened in these dates.")).toBeVisible();
  });

  it("counts the cash accounts a person chooses in a cash flow", async () => {
    const { user } = await openReport("Cash flow");

    expect(await screen.findByText(/^Counted as cash: Assets:Checking$/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Choose the cash accounts" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Cash accounts" }));
    expect(drawer.getByRole("checkbox", { name: "Checking" })).toBeChecked();
    await user.click(drawer.getByRole("checkbox", { name: "Cash" }));
    await user.click(drawer.getByRole("button", { name: "Use these" }));

    expect(
      await screen.findByText(/^Counted as cash: Assets:Checking, Assets:Cash$/),
    ).toBeVisible();
  });

  it("shows a statement's largest figures as a chart, the table one switch away", async () => {
    const { user } = await openReport("Income statement");

    await user.click(screen.getByRole("button", { name: "Chart" }));
    const chart = within(await screen.findByRole("figure", { name: "The largest spending" }));
    expect(chart.getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Dining out80.00",
      "Groceries54.20",
    ]);
    // Each opens the transactions behind it, as the table's figure does.
    expect(chart.getByRole("link", { name: /^Groceries/ })).toHaveAttribute(
      "href",
      expect.stringContaining("Groceries"),
    );

    await user.click(screen.getByRole("button", { name: "Table" }));
    expect(await rowOf("Groceries")).toBeVisible();
  });

  it("saves a statement as a PDF in the screen's words, with the book's figures", async () => {
    const { user, saved } = await openReport("Balance sheet");

    await user.click(screen.getByRole("button", { name: "Export" }));
    await user.click(await screen.findByRole("menuitem", { name: "PDF document" }));
    expect(
      await screen.findByText("Saved C:\\Users\\Sam\\Documents\\Balance sheet 2026-11-21.pdf"),
    ).toBeVisible();

    expect(saved).toHaveLength(1);
    const [file] = saved;
    expect(file?.name).toBe("Balance sheet 2026-11-21");
    expect(file?.label).toBe("PDF document");
    expect(file?.query.format).toBe("pdf");
    const report = file?.query.report;
    expect(report?.title).toBe("Balance sheet");
    expect(report?.lines).toEqual(["On 11/21/2026"]);
    // The reader is in the United States, so the PDF is set on US Letter.
    expect(report?.paper).toBe("us_letter");
    expect(report?.columns.map((column) => column.head)).toEqual(["Account", "11/21/2026"]);
    const byAccount = (path: string) => report?.rows.find((row) => row.account === path);
    expect(byAccount("Assets:Checking")).toMatchObject({
      style: "plain",
      depth: 1,
      cells: [
        { text: "Checking" },
        { text: "1,500.00", negative: false, amount: { value: "1500.00", places: 2, unit: null } },
      ],
    });
    expect(byAccount("Assets:Cash")?.cells[1]).toMatchObject({ text: "(50.00)", negative: true });
    expect(byAccount("Assets:Euro account")?.cells).toMatchObject([
      { text: "Euro account · EUR" },
      { amount: { value: "100.00", unit: "EUR" } },
    ]);
    expect(byAccount("Assets")).toMatchObject({
      style: "group",
      cells: [{ text: "Assets (1 below left out)" }, {}],
    });
    expect(report?.rows.at(-1)).toMatchObject({
      style: "check",
      cells: [{ text: "Assets less liabilities and equity" }, { text: "Balances" }],
    });
    expect(report?.notes).toEqual([
      "1 account in EUR is shown in EUR and not added into the totals.",
    ]);
    expect(report?.footer).toMatch(
      /^Made by Books on \d\d\/\d\d\/\d{4} · Page \{page\} of \{pages\}$/,
    );
  });
});

describe("a report in one currency", () => {
  it("converts accounts in other currencies when a currency is chosen, and says so", async () => {
    const { user } = await openReport("Balance sheet");

    await user.selectOptions(await screen.findByRole("combobox", { name: "Currency" }), "EUR");
    await waitFor(() => expect(window.location.hash).toContain("currency=EUR"));
    await user.selectOptions(screen.getByRole("combobox", { name: "Currency" }), "USD");
    await waitFor(() => expect(window.location.hash).toContain("currency=USD"));

    // The euro account is in dollars now, counted in the totals, and the gain has a line.
    expect(within(await rowOf("Euro account")).getByText("108.00")).toBeVisible();
    expect(await rowOf("Gains on other currencies")).toHaveTextContent("108.00");
    expect(screen.getByText(/^Accounts in EUR are converted into USD/)).toBeVisible();
    expect(screen.queryByText(/not added into the totals/)).toBeNull();

    // Its figure opens its rows in dollars too, with its balance at the day's rate.
    await user.click(await figure("108.00", "Assets:Euro account", "11/21/2026"));
    expect(await screen.findByRole("heading", { name: "Euro account", level: 1 })).toBeVisible();
    expect(window.location.hash).toContain("in=USD");
    expect(await screen.findByRole("columnheader", { name: "In USD" })).toBeVisible();
    expect(screen.getByText("Balance in USD")).toBeVisible();
    expect(screen.getByText("At the prices and rates on 11/21/2026")).toBeVisible();
  });
});
