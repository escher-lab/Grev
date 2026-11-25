// Trades as a person meets them: the register of an account holding a made-up share, the
// drawer that enters and changes a trade, and the investment settings, with a stand-in for
// the engine that works out each trade's transaction and lots.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { today } from "../../format/entry";
import { fakeEngine } from "../../test/fakeEngine";
import { BROKERAGE_CASH, SHARES } from "../../test/fakeTrades";

async function openShares(fake = fakeEngine({ investing: true })) {
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Investments" }));
  await user.click(await screen.findByRole("link", { name: SHARES }));
  expect(await screen.findByRole("heading", { name: "Northwind", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const tradesTable = () => screen.findByRole("grid", { name: /Northwind/ });

describe("trades", () => {
  it("show an account holding a share as its trades, with what it holds", async () => {
    await openShares();

    const tiles = screen.getByText("Shares held").closest(".tiles");
    expect(tiles).not.toBeNull();
    expect(within(tiles as HTMLElement).getByText("Cost")).toBeVisible();
    expect(await screen.findByText("At 190.1 USD on 11/20/2026")).toBeVisible();

    const table = within(await tradesTable());
    expect(table.getByRole("columnheader", { name: "Trade" })).toBeVisible();
    expect(table.getByRole("columnheader", { name: "Price" })).toBeVisible();
    const rows = table.getAllByRole("row").slice(1);
    expect(rows).toHaveLength(2);
    const first = within(rows[0] as HTMLElement);
    expect(first.getByText("Buy")).toBeVisible();
    expect(first.getByText("Buy 10 NWT")).toBeVisible();
    expect(first.getByText("100")).toBeVisible();
    // No line for typing a transaction: trades go through the drawer.
    expect(screen.queryByRole("button", { name: "New transaction" })).toBeNull();
    expect(screen.getByRole("button", { name: "Enter a trade" })).toBeVisible();
  });

  it("enter a purchase, seeing the transaction it makes first", async () => {
    const { user, dispatched } = await openShares();

    await user.click(screen.getByRole("button", { name: "Enter a trade" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Enter a trade" }));
    expect(drawer.getByLabelText("What happened")).toHaveValue("buy");
    expect(drawer.getByLabelText("Money from or to")).toHaveValue(BROKERAGE_CASH);
    await user.type(drawer.getByLabelText("Shares"), "5");
    await user.type(drawer.getByLabelText("Price of one share"), "200");
    await user.type(drawer.getByLabelText("Fees and commission"), "4.95");

    const made = within(
      await drawer.findByRole("table", { name: "The transaction this trade makes" }),
    );
    const shares = within(made.getByRole("row", { name: new RegExp(SHARES) }));
    expect(shares.getByText("1,004.95")).toBeVisible();
    expect(drawer.getByText("NWT: 20 shares held before, 25 after.")).toBeVisible();
    expect(drawer.getByText("Left empty, it is “Buy 5 NWT”.")).toBeVisible();

    await user.click(drawer.getByRole("button", { name: "Save" }));
    expect(dispatched).toContainEqual({
      type: "enterTrade",
      kind: "buy",
      date: today(),
      account: SHARES,
      shares: "5.0000",
      price: "200",
      fees: "4.95",
      cash: BROKERAGE_CASH,
      lots: [],
      description: "Buy 5 NWT",
    });
    expect(await screen.findByText("Saved Buy 5 NWT.")).toBeVisible();
    await waitFor(async () =>
      expect(
        within(await tradesTable())
          .getAllByRole("row")
          .slice(1),
      ).toHaveLength(3),
    );
  });

  it("sell from the lots chosen, and see what the sale gains", async () => {
    const fake = fakeEngine({ investing: true });
    await fake.engine.dispatch({
      type: "setInvestmentSettings",
      costBasis: "fifo",
      taxRules: "us",
      accounts: [{ account: SHARES, costBasis: "chosen", tax: "taxable", role: "none" }],
    });
    const { user, dispatched } = await openShares(fake);

    await user.click(screen.getByRole("button", { name: "Enter a trade" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Enter a trade" }));
    await user.selectOptions(drawer.getByLabelText("What happened"), "Sell");
    await user.type(drawer.getByLabelText("Shares"), "5");
    await user.type(drawer.getByLabelText("Price of one share"), "200");

    const lots = await drawer.findByRole("table", {
      name: "The lots held on the trade’s date, and how many shares to take from each",
    });
    await user.type(
      within(lots).getByLabelText("Shares to sell from the lot bought 02/05/2026"),
      "5",
    );
    const parts = within(
      await drawer.findByRole("table", {
        name: "Each lot the trade takes shares from, and what they cost and brought",
      }),
    );
    await waitFor(() => expect(parts.getByText("02/05/2026")).toBeVisible());
    const total = within(parts.getByRole("row", { name: /Total/ }));
    expect(total.getByText("750.00")).toBeVisible();
    expect(total.getByText("1,000.00")).toBeVisible();
    expect(total.getByText("250.00")).toBeVisible();

    await user.click(drawer.getByRole("button", { name: "Save" }));
    expect(dispatched).toContainEqual(
      expect.objectContaining({
        type: "enterTrade",
        kind: "sell",
        shares: "5.0000",
        price: "200",
        lots: [{ lot: "trade-2-lot", shares: "5.0000" }],
        description: "Sell 5 NWT",
      }),
    );
  });

  it("will not save a sale of more shares than are held, and says why", async () => {
    const { user, dispatched } = await openShares();

    await user.click(screen.getByRole("button", { name: "Enter a trade" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Enter a trade" }));
    await user.selectOptions(drawer.getByLabelText("What happened"), "Sell");
    await user.type(drawer.getByLabelText("Shares"), "25");
    await user.type(drawer.getByLabelText("Price of one share"), "200");

    expect(
      await drawer.findByText("It gives up more shares than the account holds on that date."),
    ).toBeVisible();
    expect(drawer.getByRole("button", { name: "Save" })).toBeDisabled();
    expect(dispatched.some((command) => command.type === "enterTrade")).toBe(false);
  });

  it("say what a trade still needs, in words", async () => {
    const { user } = await openShares();

    await user.click(screen.getByRole("button", { name: "Enter a trade" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Enter a trade" }));
    await user.type(drawer.getByLabelText("Shares"), "5");
    expect(await drawer.findByText("Still needed: a price or a total.")).toBeVisible();
    await user.type(drawer.getByLabelText("Price of one share"), "abc");
    expect(drawer.getByText("Type a figure, such as 12.5.")).toBeVisible();
  });

  it("change a trade from its row, as it was entered", async () => {
    const { user, dispatched } = await openShares();

    const table = within(await tradesTable());
    const first = table.getAllByRole("row")[1] as HTMLElement;
    await user.click(within(first).getByText("Buy 10 NWT"));
    await user.keyboard("{Enter}");
    const drawer = within(await screen.findByRole("dialog", { name: "Change a trade" }));
    expect(drawer.getByLabelText("Shares")).toHaveValue("10.0000");
    expect(drawer.getByLabelText("Price of one share")).toHaveValue("100");
    await user.clear(drawer.getByLabelText("Price of one share"));
    await user.type(drawer.getByLabelText("Price of one share"), "110");
    // Nothing was held before the first purchase.
    await drawer.findByText("NWT: 0 shares held before, 10 after.");

    await user.click(drawer.getByRole("button", { name: "Save" }));
    expect(dispatched).toContainEqual({
      type: "editTrade",
      id: "trade-1",
      trade: {
        kind: "buy",
        date: "2026-01-05",
        account: SHARES,
        shares: "10.0000",
        price: "110",
        cash: BROKERAGE_CASH,
        lots: [],
        description: "Buy 10 NWT",
      },
    });
  });
});

describe("investment settings", () => {
  it("set how cost is worked out, for the book and an account, in one save", async () => {
    const fake = fakeEngine({ investing: true });
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: "Investments" }));
    await user.click(await screen.findByRole("button", { name: "Investment settings" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Investment settings" }));

    await user.selectOptions(
      drawer.getByLabelText("Work out the cost of shares sold"),
      "At the average cost",
    );
    await user.selectOptions(drawer.getByLabelText("Tax rules"), "United States");
    await user.selectOptions(
      drawer.getByLabelText(`How ${SHARES} works out cost`),
      "From the lots chosen",
    );
    await user.click(drawer.getByRole("checkbox", { name: "Income:Dividends" }));
    await user.click(drawer.getByRole("button", { name: "Save" }));

    expect(fake.dispatched).toContainEqual({
      type: "setInvestmentSettings",
      costBasis: "average",
      taxRules: "us",
      accounts: [
        { account: SHARES, costBasis: "chosen", tax: "taxable", role: "none" },
        { account: "Income:Dividends", tax: "taxable", role: "gains" },
      ],
    });
    expect(await screen.findByText("Saved the investment settings.")).toBeVisible();
  });
});
