// The investment reports as a person meets them, with a stand-in for the engine: a made-up share
// bought twice and sold once at a loss on its second lot, bought back within thirty days, and a
// share sold long term from an account outside tax.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openInvestmentReport(title: string) {
  const fake = fakeEngine();
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Reports" }));
  const group = within(await screen.findByRole("region", { name: "Investments" }));
  await user.click(group.getByRole("link", { name: new RegExp(`^${title}`) }));
  expect(await screen.findByRole("heading", { name: title, level: 1 })).toBeVisible();
  return { ...fake, user };
}

describe("investment reports", () => {
  it("are listed together on the Reports screen", async () => {
    const fake = fakeEngine();
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: "Reports" }));
    const group = within(await screen.findByRole("region", { name: "Investments" }));
    const titles = group
      .getAllByRole("link")
      .map((link) => link.querySelector(".report-link-title")?.textContent);
    expect(titles).toEqual([
      "Portfolio",
      "Investment lots",
      "Realized gains",
      "Price history",
      "Cost basis history",
      "Performance",
    ]);
  });

  it("set out the portfolio by account, with what it made over the dates", async () => {
    await openInvestmentReport("Portfolio");
    const table = within(
      await screen.findByRole("table", {
        name: "Every holding, with what it is worth and what it made over the dates",
      }),
    );
    const row = table.getByRole("row", { name: /^NWT/ });
    expect(row).toHaveTextContent("Northwind Tools (made up)");
    expect(row).toHaveTextContent("840.00");
    expect(row).toHaveTextContent("(25.00)");
    expect(row).toHaveTextContent("2,415.00");
    expect(row).toHaveTextContent("1.2%");
    expect(table.getByRole("row", { name: /^Total Assets:Brokerage/ })).toHaveTextContent("15.00");
    expect(
      screen.getByText(
        "Made is the value at the end, less the value at the start, less money in, plus money out.",
      ),
    ).toBeVisible();
  });

  it("set out a tax year's gains in Form 8949's parts, with a possible wash sale marked W", async () => {
    const { user } = await openInvestmentReport("Realized gains");
    // A calendar year needs no dates beside its name.
    expect(screen.getByText("Tax year 2026")).toBeVisible();
    const short = within(
      await screen.findByRole("table", { name: "Part I · Short term: held a year or less" }),
    );
    const washed = short.getByRole("row", { name: /^5\.000 sh\. NWT/ });
    expect(washed).toHaveTextContent("W");
    expect(washed).toHaveTextContent("16.00");
    expect(short.getByRole("row", { name: /^Total, Part I/ })).toHaveTextContent("1,570.00");
    expect(screen.getByText("Left out as outside tax: Assets:IRA:Oldcastle.")).toBeVisible();
    expect(screen.queryByRole("table", { name: /^Part II/ })).toBeNull();

    await user.click(screen.getByRole("checkbox", { name: "Count accounts outside tax" }));
    const long = within(
      await screen.findByRole("table", { name: "Part II · Long term: held more than a year" }),
    );
    expect(long.getByRole("row", { name: /^10\.000 sh\. OLDC/ })).toHaveTextContent("200.00");
  });

  it("make a file in the screen's words, and save by name with their choices", async () => {
    const { user, saved, dispatched } = await openInvestmentReport("Realized gains");
    await screen.findByRole("table", { name: "Part I · Short term: held a year or less" });

    await user.click(screen.getByRole("button", { name: "Export" }));
    await user.click(await screen.findByRole("menuitem", { name: "PDF document" }));
    await waitFor(() => expect(saved).toHaveLength(1));
    const report = saved[0]?.query.report;
    expect(report?.title).toBe("Realized gains");
    expect(report?.columns.map((column) => column.head)).toEqual([
      "Description",
      "Date acquired",
      "Date sold",
      "Proceeds",
      "Cost",
      "Code",
      "Gain or loss",
      "May be disallowed",
    ]);
    const washed = report?.rows.find((row) => row.cells[5]?.text === "W");
    expect(washed?.cells[0]?.text).toBe("5.000 sh. NWT · Northwind Tools (made up)");
    expect(washed?.cells[7]).toMatchObject({ amount: { value: "16.00", places: 2 } });

    await user.click(screen.getByRole("button", { name: "Save" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Save this report" }));
    await user.type(drawer.getByRole("textbox", { name: "Name" }), "Gains for taxes");
    await user.click(drawer.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(dispatched).toContainEqual(
        expect.objectContaining({
          type: "saveReport",
          name: "Gains for taxes",
          definition: expect.objectContaining({ kind: "investment", report: "realized-gains" }),
        }),
      ),
    );
    const saving = dispatched.find((command) => command.type === "saveReport");
    expect(saving?.type === "saveReport" && "today" in saving.definition).toBe(false);
    expect(await screen.findByRole("heading", { name: "Gains for taxes", level: 1 })).toBeVisible();
  });

  it("set each sale beneath its lot, with a possible wash sale in words", async () => {
    await openInvestmentReport("Investment lots");
    const table = within(
      await screen.findByRole("table", {
        name: "The lots of Assets:Brokerage:Northwind, with their sales",
      }),
    );
    const rows = table.getAllByRole("row").slice(1);
    expect(rows[0]).toHaveTextContent(/^Bought/);
    expect(rows[1]).toHaveTextContent(/^Sold/);
    expect(rows[1]).toHaveTextContent("Possible wash sale: 16.00 may be disallowed");
  });

  it("draw a price history with its prices and the trades made at them", async () => {
    await openInvestmentReport("Price history");
    expect(await screen.findByText("Highest")).toBeVisible();
    expect(screen.getByText("5.0%")).toBeVisible();
    const trades = within(screen.getByRole("table", { name: "Your trades" }));
    expect(trades.getByRole("row", { name: /Buy/ })).toHaveTextContent("100");
  });

  it("follow a holding's cost trade by trade, and give every period's returns", async () => {
    await openInvestmentReport("Cost basis history");
    const steps = within(
      await screen.findByRole("table", { name: "The holding’s shares and cost, trade by trade" }),
    );
    expect(steps.getByRole("row", { name: /Sell 5 NWT/ })).toHaveTextContent("523.33");
    expect(steps.getByRole("row", { name: /^Total/ })).toHaveTextContent("1,000.00");
  });

  it("give every period's returns and each year's", async () => {
    await openInvestmentReport("Performance");
    const periods = within(await screen.findByRole("table", { name: "Periods" }));
    expect(periods.getByRole("row", { name: /^This year/ })).toHaveTextContent("1.2%");
    const years = within(screen.getByRole("table", { name: "Year by year" }));
    expect(years.getByRole("row", { name: /^2026/ })).toHaveTextContent("15.00");
    // A part of a year says which dates; a whole year is named once, not over its own dates.
    expect(years.getByRole("rowheader", { name: /^2026/ }).textContent).not.toBe("2026");
    expect(years.getByRole("rowheader", { name: /^2025/ }).textContent).toBe("2025");
  });
});
