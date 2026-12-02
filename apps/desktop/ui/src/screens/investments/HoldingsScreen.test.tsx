// The holdings and a security's page as a person meets them, with a stand-in for the engine:
// a made-up share bought twice, its latest price, its lots and its trades.

import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { today } from "../../format/entry";
import { fakeEngine } from "../../test/fakeEngine";
import { SHARES } from "../../test/fakeTrades";

async function openHoldings() {
  const fake = fakeEngine({ investing: true });
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Investments" }));
  expect(await screen.findByRole("heading", { name: "Investments", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const holdingsTable = () =>
  screen.findByRole("table", {
    name: "Every holding, under the account it is in, with its price, value, cost and gain",
  });

describe("holdings", () => {
  it("show what each account holds, what it cost and is worth, and the year so far", async () => {
    await openHoldings();

    expect(screen.getByRole("link", { name: "Holdings" })).toHaveAttribute("aria-current", "page");
    const tiles = within(screen.getByText("Gain not yet taken").closest(".tiles") as HTMLElement);
    expect(tiles.getByText("$3,802.00")).toBeVisible();
    expect(tiles.getByText("Up 3,802.00 since 01/01/2026")).toBeVisible();
    expect(tiles.getByText("$2,500.00")).toBeVisible();
    expect(tiles.getByText("12.3%")).toBeVisible();
    // A negative percentage is in brackets and read as minus, never by colour alone.
    expect(tiles.getByText("Your own: (4.5%)")).toBeVisible();

    const table = within(await holdingsTable());
    expect(table.getByRole("rowheader", { name: "Assets:Brokerage" })).toBeVisible();
    const row = within(table.getByRole("row", { name: /Northwind Tools/ }));
    expect(row.getByRole("link", { name: "Northwind Tools (made up)" })).toBeVisible();
    expect(row.getByRole("link", { name: SHARES })).toBeVisible();
    expect(row.getByText("190.1")).toBeVisible();
    expect(row.getByText("11/20/2026")).toBeVisible();
    // A price more than five working days old says so, with an icon and a word.
    expect(row.getByText("Old")).toBeVisible();
    expect(row.getByText("3,802.00")).toBeVisible();
    expect(row.getByText("1,302.00")).toBeVisible();
    expect(row.getByText("52.1%")).toBeVisible();
    const total = within(table.getByRole("row", { name: /Every holding/ }));
    expect(total.getByText("3,802.00")).toBeVisible();

    const attention = within(screen.getByRole("region", { name: "What needs attention" }));
    expect(
      attention.getByRole("link", { name: "The latest price of NWT is from 11/20/2026" }),
    ).toBeVisible();
  });

  it("show a security's page: its figures, returns, prices, lots and trades", async () => {
    const { user } = await openHoldings();

    const table = within(await holdingsTable());
    await user.click(table.getByRole("link", { name: "Northwind Tools (made up)" }));
    expect(
      await screen.findByRole("heading", { name: "Northwind Tools (made up)", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("NWT on NYSE")).toBeVisible();
    expect(screen.getByText("At 190.1 on 11/20/2026")).toBeVisible();

    const returns = within(
      screen.getByRole("table", {
        name: "Its returns over each period, time-weighted and money-weighted (your own)",
      }),
    );
    const year = within(returns.getByRole("row", { name: /This year/ }));
    expect(year.getByText("12.3%")).toBeVisible();
    expect(year.getByText("(4.5%)")).toBeVisible();

    // The chart's figures as a table, for reading without the picture.
    await user.click(screen.getByRole("button", { name: "All" }));
    const chart = screen.getByRole("figure", { name: "Price" });
    await user.click(within(chart).getByRole("button", { name: "Table" }));
    expect(within(chart).getByText("190.1")).toBeVisible();

    const lots = within(
      screen.getByRole("table", { name: "Each lot still held, with what it cost and is worth" }),
    );
    expect(lots.getAllByRole("row").slice(1)).toHaveLength(2);
    const trades = within(
      screen.getByRole("table", { name: "Its newest trades and the income it paid" }),
    );
    expect(trades.getAllByText("Buy 10 NWT")).toHaveLength(2);

    await user.click(screen.getByRole("link", { name: "All holdings" }));
    expect(await holdingsTable()).toBeVisible();
  });

  it("show sold holdings and another day only when asked, in the address", async () => {
    const { user } = await openHoldings();

    const sold = screen.getByRole("checkbox", { name: "Show holdings sold" });
    expect(sold).not.toBeChecked();
    await user.click(sold);
    await waitFor(() => expect(window.location.hash).toContain("sold=1"));
    expect(screen.getByRole("checkbox", { name: "Show holdings sold" })).toBeChecked();
  });

  it("keep the day as it is typed until the address follows, and follow the address", async () => {
    const { user } = await openHoldings();

    const day = screen.getByLabelText("As of");
    expect(day).toHaveValue(today());
    // A date box given back its old day before the new address comes forgets the digits
    // typed so far, so the day typed shows straight away.
    fireEvent.change(day, { target: { value: "2025-06-30" } });
    expect(day).toHaveValue("2025-06-30");
    await waitFor(() => expect(window.location.hash).toContain("asOf=2025-06-30"));
    expect(screen.getByLabelText("As of")).toHaveValue("2025-06-30");

    // A day left part typed goes back to the day the figures are for.
    fireEvent.change(day, { target: { value: "" } });
    expect(day).toHaveValue("");
    fireEvent.blur(day);
    expect(day).toHaveValue("2025-06-30");

    // The Holdings tab goes back to today, and the box goes with the address.
    await user.click(screen.getByRole("link", { name: "Holdings" }));
    await waitFor(() => expect(window.location.hash).not.toContain("asOf"));
    expect(screen.getByLabelText("As of")).toHaveValue(today());
  });
});

describe("the overview's investments", () => {
  it("show what the holdings are worth, and that something needs attention", async () => {
    const fake = fakeEngine({ investing: true });
    render(<App engine={fake.engine} />);
    expect(await screen.findByRole("heading", { name: "Overview", level: 1 })).toBeVisible();

    const tile = (await screen.findByText("Investments", { selector: ".tile .label" })).closest(
      ".tile",
    ) as HTMLElement;
    expect(within(tile).getByText("$3,802.00")).toBeVisible();
    expect(
      screen.getByRole("link", { name: "1 thing needs attention on the Investments screen" }),
    ).toBeVisible();
  });
});
