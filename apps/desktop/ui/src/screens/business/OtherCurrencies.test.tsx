// Invoices in other currencies as a person meets them, with a stand-in for the engine: a draft
// put into another currency and what that takes off it, its VAT in the currency of the country it
// is due in, and the account the first invoice in a currency makes. Every name and figure is made
// up.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import type { VatLeftOut } from "../../engine";
import { fakeEngine } from "../../test/fakeEngine";

async function openSales(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Business" }));
  expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
  return { ...fake, user };
}

type Opened = Awaited<ReturnType<typeof openSales>>;

/** Opens the draft invoice in dollars, for three prints at 19.99. */
async function openDraft(options?: Parameters<typeof fakeEngine>[0]) {
  const opened = await openSales(options);
  await opened.user.click(await screen.findByRole("link", { name: "Invoice, not yet numbered" }));
  expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();
  return opened;
}

/** Opens the draft invoice in euros that the price list has a rate for, for a sign at 40.00. */
async function openDraftAbroad(options: Parameters<typeof fakeEngine>[0]) {
  const opened = await openSales({ draftsInEuros: true, ...options });
  const row = await screen.findByRole("row", { name: /01\/14\/2027/ });
  await opened.user.click(within(row).getByRole("link", { name: "Invoice, not yet numbered" }));
  expect(await screen.findByRole("heading", { name: "Draft invoice", level: 1 })).toBeVisible();
  return opened;
}

const lastOf = (dispatched: Opened["dispatched"], type: string) =>
  [...dispatched].reverse().find((command) => command.type === type);

const currencyField = () => screen.getByLabelText("Currency");
const totals = () => within(screen.getByRole("table", { name: "Totals" }));
const save = (user: Opened["user"]) =>
  user.click(screen.getByRole("button", { name: "Save the draft" }));

/** Charges the shelving on to the draft: its second line, at 120.00 in dollars. */
async function chargeOnShelving(user: Opened["user"]) {
  await user.click(screen.getByRole("button", { name: "Add the cost to charge on (1)" }));
  const drawer = within(await screen.findByRole("dialog", { name: "Costs to charge on" }));
  await user.click(await drawer.findByRole("button", { name: "Add 1 cost" }));
  expect(await screen.findByLabelText("Line 2: Description")).toHaveValue("Shelving");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}

describe("a draft's currency", () => {
  it("is chosen on its page, and leaves its prices as they are typed", async () => {
    const { user, dispatched } = await openDraft();
    expect(currencyField()).toHaveValue("USD");
    // Those the book has come first, then every other.
    const offered = (group: string) =>
      within(within(currencyField()).getByRole("group", { name: group }))
        .getAllByRole("option")
        .map((option) => option.textContent);
    await waitFor(() => expect(offered("Other currencies")).toEqual(["GBP · British Pound"]));
    expect(offered("In this book")).toEqual(["USD · US Dollar", "EUR · Euro"]);
    expect(currencyField()).toHaveAccessibleDescription("");

    await user.selectOptions(currencyField(), "GBP");
    // Said before it is saved, and taken back with the choice.
    const said = "The prices stay as they are typed, now in GBP. Nothing is converted.";
    expect(screen.getByText(said)).toBeVisible();
    expect(currencyField()).toHaveAccessibleDescription(said);
    await user.selectOptions(currencyField(), "USD");
    expect(currencyField()).toHaveAccessibleDescription("");
    expect(lastOf(dispatched, "saveInvoice")).toBeUndefined();

    await user.selectOptions(currencyField(), "GBP");
    await save(user);
    expect(await screen.findByText("Saved the draft.")).toBeVisible();
    expect(lastOf(dispatched, "saveInvoice")).toMatchObject({
      id: "doc-draft",
      currency: "GBP",
      lines: [{ description: "Printing", quantity: "3", price: "19.99" }],
    });
    await waitFor(() => expect(totals().getByText("£59.97")).toBeVisible());
    expect(currencyField()).toHaveValue("GBP");
    expect(currencyField()).toHaveAccessibleDescription("");
    expect(screen.getByLabelText("Line 1: Price")).toHaveValue("19.99");
  });

  it("says nothing of prices before there are any", async () => {
    const { user } = await openDraft();
    await user.clear(screen.getByLabelText("Line 1: Price"));
    await user.selectOptions(currencyField(), "EUR");
    expect(currencyField()).toHaveAccessibleDescription("");
    await user.type(screen.getByLabelText("Line 1: Price"), "18");
    expect(currencyField()).toHaveAccessibleDescription(
      "The prices stay as they are typed, now in EUR. Nothing is converted.",
    );
  });

  it("takes off the costs it charges on, says so first, and keeps them if chosen again", async () => {
    const { user, dispatched } = await openDraft({ jobs: true, jobsInEuros: true });
    await chargeOnShelving(user);
    const warning =
      "A line charges on a cost in USD, which cannot go on a document in EUR. It comes off when you save, and the cost waits to be charged on again.";

    await user.selectOptions(currencyField(), "EUR");
    expect(screen.getByText(warning)).toBeVisible();
    // The line itself says so too, in words beside a mark, and cannot be written in.
    expect(screen.getByText("Comes off when you save")).toBeVisible();
    for (const field of ["Description", "Quantity", "Unit", "Price", "Discount (%)", "Account"]) {
      expect(screen.getByLabelText(`Line 2: ${field}`)).toBeDisabled();
      expect(screen.getByLabelText(`Line 1: ${field}`)).toBeEnabled();
    }
    expect(screen.getByLabelText("Line 2: Tax code")).toBeDisabled();
    // Which costs can go on it now is not known until it is saved.
    expect(
      screen.getByText("Save the draft to see which costs can be charged on in EUR."),
    ).toBeVisible();
    expect(screen.queryByRole("button", { name: /costs? to charge on/ })).toBeNull();

    // The old currency chosen again, the line stays on.
    await user.selectOptions(currencyField(), "USD");
    expect(screen.queryByText(warning)).toBeNull();
    expect(screen.queryByText("Comes off when you save")).toBeNull();
    expect(screen.getByLabelText("Line 2: Description")).toBeEnabled();
    expect(screen.getByLabelText("Line 2: Description")).toHaveValue("Shelving");

    await user.selectOptions(currencyField(), "EUR");
    await save(user);
    expect(await screen.findByText("Saved the draft.")).toBeVisible();
    const sent = lastOf(dispatched, "saveInvoice");
    expect(sent).toMatchObject({ currency: "EUR", lines: [{ description: "Printing" }] });
    expect(sent).toHaveProperty("lines.length", 1);
    await waitFor(() => expect(screen.queryByLabelText("Line 2: Description")).toBeNull());
    // The two costs in euros can now go on it, and the one taken off waits for one in dollars.
    expect(screen.getByRole("button", { name: "Add costs to charge on (2)" })).toBeVisible();
    expect(
      screen.getByText(
        "1 cost waiting to be charged on is in another currency. It can go only on an invoice in that currency.",
      ),
    ).toBeVisible();
  });

  it("names a line by its place, and goes on to the next, where one above it comes off", async () => {
    const { user, dispatched } = await openDraft({ jobs: true });
    await chargeOnShelving(user);
    await user.click(screen.getByRole("button", { name: "Add a line" }));
    await user.type(screen.getByLabelText("Line 3: Description"), "Delivery");
    await user.selectOptions(currencyField(), "EUR");
    // The engine is sent two lines, and refuses the second: the third on the page.
    await save(user);
    expect(await screen.findByRole("alert")).toHaveTextContent(/^Line 3: it needs a price/);

    await user.type(screen.getByLabelText("Line 3: Price"), "15{Enter}");
    expect(await screen.findByText("Saved the draft.")).toBeVisible();
    expect(lastOf(dispatched, "saveInvoice")).toMatchObject({
      lines: [{ description: "Printing" }, { description: "Delivery", price: "15" }],
    });
    // Delivery is the second line now, and the cursor is in a new one after it.
    await waitFor(() => expect(screen.getByLabelText("Line 3: Description")).toHaveFocus());
    expect(screen.getByLabelText("Line 2: Description")).toHaveValue("Delivery");
    expect(screen.getByLabelText("Line 3: Description")).toHaveValue("");
    expect(screen.queryByLabelText("Line 4: Description")).toBeNull();
  });

  it("is that of what a credit credits, and only said", async () => {
    const { user, dispatched } = await openSales({ lateInEuros: true });
    await user.click(await screen.findByRole("link", { name: "INV-2026-0008" }));
    await user.click(await screen.findByRole("button", { name: "Credit" }));
    expect(
      await screen.findByRole("heading", { name: "Draft credit note", level: 1 }),
    ).toBeVisible();
    expect(screen.queryByLabelText("Currency")).toBeNull();
    expect(screen.getByText("EUR · Euro")).toBeVisible();
    expect(screen.getByText("That of INV-2026-0008, which it credits.")).toBeVisible();

    await user.clear(screen.getByLabelText("Line 1: Price"));
    await user.type(screen.getByLabelText("Line 1: Price"), "80");
    await save(user);
    expect(await screen.findByText("Saved the draft.")).toBeVisible();
    // The engine is left to give it the currency of the invoice.
    const sent = lastOf(dispatched, "saveInvoice");
    expect(sent).toMatchObject({ credits: "doc-abroad", lines: [{ price: "80" }] });
    expect(sent).toHaveProperty("currency", undefined);
    await waitFor(() => expect(totals().getByText("€80.00")).toBeVisible());
  });
});

describe("VAT in the currency of the country it is due in", () => {
  it("stands under the total, at the rate the document goes at", async () => {
    const { user } = await openDraftAbroad({ vat: 19 });
    // 19% of 40.00 is 7.60 euros, and the price list has 1.25 for one.
    const drafted = totals().getByRole("row", { name: /^VAT in USD, at EUR 1 = USD 1.25/ });
    expect(within(drafted).getByText("$9.50")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Issue" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Issue this document" }));
    expect(await drawer.findByText("VAT in USD")).toBeVisible();
    expect(drawer.getByText("$9.50")).toBeVisible();
    // Another rate typed, it is what that makes it.
    const rate = drawer.getByLabelText("Rate");
    await user.clear(rate);
    await user.type(rate, "1.5");
    expect(await drawer.findByText("$11.40")).toBeVisible();

    await user.click(drawer.getByRole("button", { name: /^Issue INV-/ }));
    expect(await screen.findByRole("heading", { name: /^Invoice INV-/, level: 1 })).toBeVisible();
    const issued = totals().getByRole("row", { name: /^VAT in USD, at EUR 1 = USD 1.5/ });
    expect(within(issued).getByText("$11.40")).toBeVisible();
  });

  const byHand = " Before you issue it, you can write the amount yourself under “Printed on it”.";
  const cases: [VatLeftOut, string, string][] = [
    [
      { currency: "EUR", keptIn: "USD", why: "kept_in_another" },
      "This VAT is due in EUR, but the book keeps it in USD, so the document does not state it in EUR.",
      byHand,
    ],
    [
      { currency: "GBP", keptIn: "GBP", why: "posted_together" },
      "This VAT is due in GBP, but the book posts it together with something else. There is no figure for it alone, so the document does not state it in GBP.",
      byHand,
    ],
    [
      { currency: "", keptIn: "USD", why: "country_unknown" },
      "Grev cannot tell which country this VAT is due in, so the document states it in EUR alone. Say where the business is, or give its VAT number, in the business’s details.",
      "",
    ],
  ];
  it.each(cases)(
    "is left out where it would be wrong, and why is said: %o",
    async (vat, why, then) => {
      const { user } = await openDraftAbroad({ vat });
      expect(screen.getByText(`${why}${then}`)).toBeVisible();
      expect(totals().queryByRole("row", { name: /^VAT in/ })).toBeNull();

      // It is said again before it is issued, while something can still be done.
      await user.click(screen.getByRole("button", { name: "Issue" }));
      const drawer = within(await screen.findByRole("dialog", { name: "Issue this document" }));
      expect(await drawer.findByText(`${why}${then}`)).toBeVisible();
      expect(drawer.queryByText(/^VAT in/)).toBeNull();
      await user.click(drawer.getByRole("button", { name: /^Issue INV-/ }));
      expect(await screen.findByRole("heading", { name: /^Invoice INV-/, level: 1 })).toBeVisible();
      // Issued, it can no longer be written on, so that is not offered.
      expect(screen.getByText(why)).toBeVisible();
    },
  );

  it("is not spoken of where the document charges none of it, or is in the book's currency", async () => {
    await openDraft({ vat: 19 });
    expect(totals().queryByRole("row", { name: /^VAT in/ })).toBeNull();
    expect(screen.queryByText(/VAT/)).toBeNull();
  });
});

describe("the first of a repeating invoice in a currency", () => {
  it("is said to make an account wherever each one is issued at once", async () => {
    const fake = fakeEngine({ repeatsInEuros: true });
    const user = userEvent.setup();
    render(<App engine={fake.engine} />);
    await user.click(await screen.findByRole("link", { name: /^Schedules/ }));
    const schedules = await screen.findByRole("table", { name: "Every schedule, by description" });
    const row = within(within(schedules).getByRole("row", { name: /Harbor Lane Bakery/ }));
    expect(row.getByText("Each one issued")).toBeVisible();
    expect(row.getByText("The first makes an account: sales:EUR")).toBeVisible();

    await user.click(row.getByRole("link", { name: "Invoice to Harbor Lane Bakery (made up)" }));
    expect(
      await screen.findByRole("heading", { name: "Repeating invoice", level: 1 }),
    ).toBeVisible();
    const said =
      "Nothing has been owed in EUR before, so the first invoice issued makes an account for it: sales:EUR.";
    expect(screen.getByText(said)).toBeVisible();

    // Said as it is chosen, and not of drafts: each of those says so when it is issued.
    await user.click(screen.getByRole("button", { name: "Change how it repeats" }));
    const drawer = within(await screen.findByRole("dialog", { name: "How it repeats" }));
    expect(drawer.getByText(said)).toBeVisible();
    await user.selectOptions(
      drawer.getByLabelText("Each invoice is"),
      "Left as a draft to look over",
    );
    expect(drawer.queryByText(said)).toBeNull();
    await user.click(drawer.getByRole("button", { name: "Save how it repeats" }));
    expect(lastOf(fake.dispatched, "repeatInvoice")).toMatchObject({ issue: false });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(screen.queryByText(said)).toBeNull());
  });
});
