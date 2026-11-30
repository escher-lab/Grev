// Prices from the internet as a person meets them, with a stand-in for the desktop app: off
// until turned on, saying what would be sent and to whom, the key kept out of sight, and each
// problem in words.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";
import { REFUSED_KEY } from "../../test/fakeInvest";

/** A made-up key: the stand-in takes any but the one it refuses. */
const KEY = "made-up-key-for-tests";

async function openPrices(fake = fakeEngine()) {
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Investments" }));
  await user.click(await screen.findByRole("link", { name: "Prices" }));
  await screen.findByRole("table", {
    name: "Every security and currency besides the book’s own, with its latest price",
  });
  return { ...fake, user };
}

/** Ticks "Fetch its prices" for the made-up share, then goes back to the prices. */
async function fetchNorthwind(user: ReturnType<typeof userEvent.setup>) {
  await user.click(screen.getByRole("link", { name: "Securities" }));
  await user.click(await screen.findByRole("button", { name: "Change NWT" }));
  const security = within(await screen.findByRole("dialog", { name: "Change NWT" }));
  await user.click(security.getByRole("checkbox", { name: /Fetch its prices/ }));
  await user.click(security.getByRole("button", { name: "Save" }));
  await screen.findByText("Saved NWT.");
  await user.click(screen.getByRole("link", { name: "Prices" }));
}

async function openDrawer(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Prices from the internet" }));
  const drawer = within(await screen.findByRole("dialog", { name: "Prices from the internet" }));
  await drawer.findByRole("heading", { name: "What is sent, and to whom" });
  return drawer;
}

describe("prices from the internet", () => {
  it("are not offered where the app cannot fetch them", async () => {
    await openPrices(fakeEngine({ fetching: false }));
    expect(screen.getByRole("button", { name: "Import prices" })).toBeVisible();
    expect(screen.queryByRole("button", { name: "Prices from the internet" })).toBeNull();
  });

  it("stay off until turned on, and say first what would be sent and to whom", async () => {
    const { user } = await openPrices();
    const drawer = await openDrawer(user);

    const on = drawer.getByRole("checkbox", {
      name: /Fetch prices from the internet for this book/,
    });
    expect(on).not.toBeChecked();
    expect(drawer.getByText(/Nothing would be sent to EODHD now/)).toBeVisible();
    expect(
      drawer.getByText(
        "To www.ecb.europa.eu: only a request for its published file of exchange rates, for USD against the euro. No key, and nothing from the book.",
      ),
    ).toBeVisible();
    expect(drawer.getByText("Nothing else in the book leaves this computer.")).toBeVisible();
    const fetchNow = drawer.getByRole("button", { name: "Fetch now" });
    expect(fetchNow).toBeDisabled();
    expect(fetchNow).toHaveAccessibleDescription("Turn fetching on first.");

    await user.click(on);
    expect(await drawer.findByText("Saved.")).toBeVisible();
    expect(on).toBeChecked();
    expect(drawer.getByRole("button", { name: "Fetch now" })).toBeEnabled();
  });

  it("fetch the rates without a key, and say why the share prices were not asked for", async () => {
    const { user } = await openPrices();
    await fetchNorthwind(user);
    const drawer = await openDrawer(user);
    await user.click(
      drawer.getByRole("checkbox", { name: /Fetch prices from the internet for this book/ }),
    );
    await drawer.findByText("Saved.");
    await user.click(drawer.getByRole("button", { name: "Fetch now" }));

    expect(await drawer.findByRole("heading", { name: "Last fetch", level: 3 })).toBeVisible();
    expect(drawer.getAllByText("Stored no prices and 1 rate, up to 11/27/2026.")[0]).toBeVisible();
    expect(drawer.getByRole("listitem")).toHaveTextContent(
      "EODHD: No EODHD key is saved, so no share prices were asked for.",
    );
  });

  it("keep the key out of sight once saved, and fetch the prices of a security set to be fetched", async () => {
    const { user, priceKey } = await openPrices();
    await fetchNorthwind(user);
    const drawer = await openDrawer(user);
    const sent = within(
      drawer.getByRole("table", {
        name: "The securities whose prices would be asked for, with the days wanted",
      }),
    );
    const row = sent.getByRole("row", { name: /NWT\.US/ });
    expect(row).toHaveTextContent("11/21/2026 to 11/27/2026");

    const field = drawer.getByLabelText("EODHD key");
    expect(field).toHaveAttribute("type", "password");
    await user.type(field, KEY);
    await user.click(drawer.getByRole("button", { name: "Save the key" }));
    expect(await drawer.findByText("Saved in Windows Credential Manager")).toBeVisible();
    await waitFor(() => expect(drawer.getByRole("button", { name: "Replace" })).toHaveFocus());
    expect(priceKey()).toBe(KEY);
    expect(document.body.textContent).not.toContain(KEY);
    expect(drawer.queryByLabelText("EODHD key")).toBeNull();

    await user.click(
      drawer.getByRole("checkbox", { name: /Fetch prices from the internet for this book/ }),
    );
    await drawer.findByText("Saved.");
    await user.click(drawer.getByRole("button", { name: "Fetch now" }));
    expect(
      (await drawer.findAllByText("Stored 1 price and 1 rate, up to 11/27/2026."))[0],
    ).toBeVisible();
    expect(drawer.queryByRole("listitem")).toBeNull();
    await user.click(drawer.getByRole("button", { name: "Done" }));

    // The list shows where each latest price came from, and says so beneath.
    const list = within(
      await screen.findByRole("table", {
        name: "Every security and currency besides the book’s own, with its latest price",
      }),
    );
    await waitFor(() =>
      expect(list.getByRole("row", { name: /Prices of NWT/ })).toHaveTextContent("EODHD"),
    );
    expect(list.getByRole("row", { name: /Prices of EUR/ })).toHaveTextContent(
      "European Central Bank",
    );
    expect(screen.getByText("Rates: European Central Bank. Prices: EODHD.")).toBeVisible();
  });

  it("say in words when EODHD refuses the key, and forget the key after asking", async () => {
    const { user, priceKey } = await openPrices();
    await fetchNorthwind(user);
    const drawer = await openDrawer(user);
    await user.type(drawer.getByLabelText("EODHD key"), REFUSED_KEY);
    await user.click(drawer.getByRole("button", { name: "Save the key" }));
    await drawer.findByText("Saved in Windows Credential Manager");
    await user.click(
      drawer.getByRole("checkbox", { name: /Fetch prices from the internet for this book/ }),
    );
    await drawer.findByText("Saved.");
    await user.click(drawer.getByRole("button", { name: "Fetch now" }));
    expect(await drawer.findByRole("listitem")).toHaveTextContent(
      "EODHD refused the key. Check it, or replace it if it has changed.",
    );

    await user.click(drawer.getByRole("button", { name: "Forget" }));
    const confirm = within(
      await screen.findByRole("alertdialog", { name: "Forget the EODHD key?" }),
    );
    expect(
      confirm.getByText(
        "It is taken out of Windows Credential Manager. Prices cannot be fetched from EODHD until a key is saved again.",
      ),
    ).toBeVisible();
    await user.click(confirm.getByRole("button", { name: "Forget" }));
    expect(await drawer.findByText("The key is forgotten.")).toBeVisible();
    // The field takes the place of what was there, and the keyboard with it.
    await waitFor(() => expect(drawer.getByLabelText("EODHD key")).toHaveFocus());
    expect(drawer.getByLabelText("EODHD key")).toHaveValue("");
    expect(priceKey()).toBeNull();
  });

  it("refuse a key with spaces in it, in words", async () => {
    const { user, priceKey } = await openPrices();
    const drawer = await openDrawer(user);
    await user.type(drawer.getByLabelText("EODHD key"), "two words");
    await user.click(drawer.getByRole("button", { name: "Save the key" }));
    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "A key is letters, digits and signs, with no spaces.",
    );
    expect(priceKey()).toBeNull();
  });
});

describe("finding a security's symbol at EODHD", () => {
  it("is offered only once fetching is on with a key saved, and fills in what it finds", async () => {
    const { user, dispatched } = await openPrices();
    const drawer = await openDrawer(user);
    await user.click(
      drawer.getByRole("checkbox", { name: /Fetch prices from the internet for this book/ }),
    );
    await drawer.findByText("Saved.");
    await user.click(drawer.getByRole("button", { name: "Done" }));

    await user.click(screen.getByRole("link", { name: "Securities" }));
    await user.click(await screen.findByRole("button", { name: "Change NWT" }));
    let security = within(await screen.findByRole("dialog", { name: "Change NWT" }));
    expect(security.queryByRole("button", { name: "Find its symbol at EODHD" })).toBeNull();
    await user.click(security.getByRole("button", { name: "Cancel" }));

    await user.click(screen.getByRole("link", { name: "Prices" }));
    const again = await openDrawer(user);
    await user.type(again.getByLabelText("EODHD key"), KEY);
    await user.click(again.getByRole("button", { name: "Save the key" }));
    await again.findByText("Saved in Windows Credential Manager");
    await user.click(again.getByRole("button", { name: "Done" }));

    await user.click(screen.getByRole("link", { name: "Securities" }));
    await user.click(await screen.findByRole("button", { name: "Change NWT" }));
    security = within(await screen.findByRole("dialog", { name: "Change NWT" }));
    await user.click(security.getByRole("button", { name: "Find its symbol at EODHD" }));
    // The ISIN is searched for, as the security has one.
    const words = security.getByLabelText("Name or ISIN to search for");
    expect(words).toHaveValue("XX0000000001");
    expect(words).toHaveAccessibleDescription(
      "Sends these words, with your key, to eodhd.com: one of the day’s calls.",
    );
    // Enter searches, and saves nothing.
    await user.type(words, "{Enter}");
    const found = within(await security.findByRole("table", { name: "What EODHD found" }));
    expect(dispatched.some((command) => command.type === "editSecurity")).toBe(false);
    await user.click(found.getByRole("button", { name: "Use NWT.LSE" }));
    expect(security.getByLabelText("Symbol at the price service")).toHaveValue("NWT.LSE");
    expect(security.getByLabelText("Currency at the price service")).toHaveValue("GBX");
    expect(security.getByText("NWT.LSE will be used to fetch its prices, in GBX.")).toBeVisible();
    await user.click(security.getByRole("button", { name: "Save" }));

    expect(dispatched).toContainEqual(
      expect.objectContaining({
        type: "editSecurity",
        id: "nwt",
        security: expect.objectContaining({ quoteSymbol: "NWT.LSE", quoteCurrency: "GBX" }),
      }),
    );
  });
});
