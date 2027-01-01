// Securities and their prices as a person meets them, with a stand-in for the engine: a made-up
// share held in a brokerage account, a made-up fund held nowhere, and a few prices.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

async function openInvestments(fake = fakeEngine()) {
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Investments" }));
  expect(await screen.findByRole("heading", { name: "Investments", level: 1 })).toBeVisible();
  await user.click(await screen.findByRole("link", { name: "Securities" }));
  return { ...fake, user };
}

const securitiesTable = () =>
  screen.findByRole("table", {
    name: "Every security in the book, with where it is held and its latest price",
  });

describe("investments", () => {
  it("list each security with where it is held and its latest price", async () => {
    await openInvestments();

    const table = within(await securitiesTable());
    const share = within(table.getByRole("row", { name: /Prices of NWT/ }));
    expect(share.getByText("Northwind Tools (made up)")).toBeVisible();
    expect(share.getByText("NYSE")).toBeVisible();
    expect(share.getByText("190.1 USD, 11/20/2026")).toBeVisible();
    expect(share.getByRole("link", { name: "Assets:Brokerage:Northwind" })).toBeVisible();
    const fund = within(table.getByRole("row", { name: /Prices of FJIX/ }));
    expect(fund.getByText("Not held")).toBeVisible();
    expect(fund.getByText("No price yet")).toBeVisible();
  });

  it("add a security, and say so", async () => {
    const { user, dispatched } = await openInvestments();

    await user.click(screen.getByRole("button", { name: "Add a security" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Add a security" }));
    await user.type(drawer.getByLabelText("Symbol"), "LRK");
    await user.type(drawer.getByLabelText("Name"), "Larkspur Bonds (made up)");
    await user.type(drawer.getByLabelText("Exchange"), "FUND");
    await user.clear(drawer.getByLabelText("Decimal places of a holding"));
    await user.type(drawer.getByLabelText("Decimal places of a holding"), "3");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    expect(dispatched).toContainEqual({
      type: "createSecurity",
      code: "LRK",
      name: "Larkspur Bonds (made up)",
      exchange: "FUND",
      places: 3,
      identifier: "",
      quoteSymbol: "",
      quoteCurrency: "",
      fetch: false,
    });
    expect(await screen.findByText("Saved LRK.")).toBeVisible();
    expect(
      within(await securitiesTable()).getByRole("row", { name: /Prices of LRK/ }),
    ).toBeVisible();
  });

  it("refuse a symbol an exchange already lists, in words", async () => {
    const { user } = await openInvestments();

    await user.click(screen.getByRole("button", { name: "Add a security" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Add a security" }));
    await user.type(drawer.getByLabelText("Symbol"), "NWT");
    await user.type(drawer.getByLabelText("Exchange"), "NYSE");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "There is already a security NWT on NYSE.",
    );
  });

  it("offer to delete only a security nothing holds or prices", async () => {
    const { user, dispatched } = await openInvestments();

    await user.click(await screen.findByRole("button", { name: "Change NWT" }));
    let drawer = within(await screen.findByRole("dialog", { name: "Change NWT" }));
    expect(drawer.queryByRole("button", { name: "Delete" })).toBeNull();
    expect(
      drawer.getByText("It is held in an account or has prices, so it cannot be deleted."),
    ).toBeVisible();
    await user.click(drawer.getByRole("button", { name: "Cancel" }));

    await user.click(await screen.findByRole("button", { name: "Change FJIX" }));
    drawer = within(await screen.findByRole("dialog", { name: "Change FJIX" }));
    await user.click(drawer.getByRole("button", { name: "Delete" }));
    const confirm = within(await screen.findByRole("alertdialog", { name: "Delete FJIX?" }));
    await user.click(confirm.getByRole("button", { name: "Delete" }));

    expect(dispatched).toContainEqual({ type: "deleteSecurity", id: "fjix" });
    expect(await screen.findByText("Deleted FJIX.")).toBeVisible();
  });

  it("list prices, open one's history, and add a price to it", async () => {
    const { user, dispatched } = await openInvestments();

    await user.click(screen.getByRole("link", { name: "Prices" }));
    const list = within(
      await screen.findByRole("table", {
        name: "Every security and currency besides the book’s own, with its latest price",
      }),
    );
    const euro = within(list.getByRole("row", { name: /Prices of EUR/ }));
    expect(euro.getByText("1.0823 USD")).toBeVisible();
    expect(euro.getByText("Typed")).toBeVisible();
    const share = within(list.getByRole("row", { name: /Prices of NWT/ }));
    expect(share.getByText("From a file")).toBeVisible();
    expect(share.getByText("2")).toBeVisible();

    await user.click(share.getByRole("link", { name: "Prices of NWT" }));
    expect(await screen.findByRole("heading", { name: "Prices of NWT", level: 2 })).toBeVisible();
    const history = within(screen.getByRole("table", { name: "Prices of NWT, newest first" }));
    const rows = history.getAllByRole("row").slice(1);
    expect(rows.map((row) => row.textContent)).toEqual([
      expect.stringContaining("190.1\u00a0USD"),
      expect.stringContaining("187.45\u00a0USD"),
    ]);

    await user.click(screen.getByRole("button", { name: "Add a price" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Add a price of NWT" }));
    const date = drawer.getByLabelText("Date");
    await user.clear(date);
    await user.type(date, "2026-11-23");
    await user.type(drawer.getByLabelText("Price of one NWT"), "1500/8");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    expect(dispatched).toContainEqual({
      type: "setPrice",
      commodity: "nwt",
      currency: "usd",
      date: "2026-11-23",
      price: "187.500000000000",
    });
    expect(await screen.findByText("Saved the price of NWT on 11/23/2026.")).toBeVisible();
  });

  it("refuse a price that is not above nought before sending it", async () => {
    const { user, dispatched } = await openInvestments();

    await user.click(screen.getByRole("link", { name: "Prices" }));
    await user.click(await screen.findByRole("link", { name: "Prices of NWT" }));
    await user.click(await screen.findByRole("button", { name: "Add a price" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Add a price of NWT" }));
    await user.type(drawer.getByLabelText("Price of one NWT"), "0");
    await user.click(drawer.getByRole("button", { name: "Save" }));

    expect(drawer.getByText("Type a price above nought, such as 187.45.")).toBeVisible();
    expect(dispatched.some((command) => command.type === "setPrice")).toBe(false);
  });

  it("delete a price after asking", async () => {
    const { user, dispatched } = await openInvestments();

    await user.click(screen.getByRole("link", { name: "Prices" }));
    await user.click(await screen.findByRole("link", { name: "Prices of NWT" }));
    await user.click(await screen.findByRole("button", { name: "Delete the price of 11/02/2026" }));
    const confirm = within(
      await screen.findByRole("alertdialog", { name: "Delete the price of 11/02/2026?" }),
    );
    await user.click(confirm.getByRole("button", { name: "Delete" }));

    expect(dispatched).toContainEqual({ type: "deletePrices", ids: ["p1"] });
    expect(await screen.findByText("Deleted the price of 11/02/2026.")).toBeVisible();
  });

  it("bring prices in from a file of one security's prices, once the security is chosen", async () => {
    const { user, dispatched } = await openInvestments();

    await user.click(screen.getByRole("link", { name: "Prices" }));
    await user.click(await screen.findByRole("button", { name: "Import prices" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Import prices" }));
    const file = new File(
      ["Date,Open,High,Low,Close\n2026-11-23,190,192,189,191.25\n"],
      "nwt.csv",
      {
        type: "text/csv",
      },
    );
    const chooser = document.querySelector<HTMLInputElement>('input[type="file"]');
    if (!chooser) {
      throw new Error("no file chooser");
    }
    await user.upload(chooser, file);

    expect(await drawer.findByText("No prices can come in yet.")).toBeVisible();
    expect(drawer.getByText("Line 2: the file does not say what it prices")).toBeVisible();
    expect(drawer.getByRole("button", { name: "Import" })).toBeDisabled();

    await user.selectOptions(drawer.getByLabelText("Prices of"), "nwt");
    expect(await drawer.findByText("1 price will come in.")).toBeVisible();
    expect(drawer.getByText("Line 3: no price above nought that can be read (x)")).toBeVisible();
    await user.click(drawer.getByRole("button", { name: "Import 1 price" }));

    expect(dispatched).toContainEqual(
      expect.objectContaining({ type: "importPrices", fileName: "nwt.csv", commodity: "nwt" }),
    );
    expect(await screen.findByText("Brought in 1 price from nwt.csv.")).toBeVisible();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});
