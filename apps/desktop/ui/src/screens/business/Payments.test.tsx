// Payments as a person meets them, with a stand-in for the engine: the Payments tab, a payment
// recorded from the invoice it settles with its early-payment discount, one recorded from the
// tab for an amount typed as a sum, one changed until it settles no more than its money, a
// contact's page with a credit applied from it, and a payment taken apart from the invoice it
// settled. Every name and figure is made up.

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import { fakeEngine } from "../../test/fakeEngine";

/** Opens Business. With payments, the bakery has paid the November invoice with 50.00 over,
 * and Northmill has been paid 80.00 of its bill. */
async function openBusiness(options: { payments?: boolean } = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Business" }));
  expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
  return { ...fake, user };
}

const lastOf = (dispatched: { type: string }[], type: string) =>
  [...dispatched].reverse().find((command) => command.type === type);

/** A tile, by its label. */
function tile(label: string): HTMLElement {
  const found = screen.getByText(label, { selector: ".label" }).closest(".tile");
  if (!(found instanceof HTMLElement)) {
    throw new Error(`no tile ${label}`);
  }
  return found;
}

describe("the Payments tab", () => {
  it("leads with what came in and went out, and lists each payment with what it settled", async () => {
    const { user } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    const table = within(await screen.findByRole("table", { name: "Payments received and made" }));
    expect(within(tile("Received this month")).getByText("$150.00")).toBeVisible();
    expect(within(tile("Paid this month")).getByText("$80.00")).toBeVisible();
    expect(within(tile("Not yet set against anything")).getByText("$50.00")).toBeVisible();

    const bakery = within(table.getByRole("row", { name: /Harbor Lane Bakery/ }));
    expect(bakery.getByText("Received")).toBeVisible();
    expect(bakery.getByText("Assets:Checking")).toBeVisible();
    expect(bakery.getByRole("link", { name: "INV-2026-0007 (100.00)" })).toHaveAttribute(
      "href",
      "/#/business/invoice/doc-november",
    );
    // What is left of it waits on account.
    expect(bakery.getByText("50.00")).toBeVisible();
    expect(bakery.getByRole("link", { name: "Harbor Lane Bakery (made up)" })).toHaveAttribute(
      "href",
      "/#/business/contact/contact-bakery",
    );

    // Suppliers and employees alone.
    await user.click(screen.getByRole("button", { name: "Suppliers and employees" }));
    await waitFor(() =>
      expect(screen.queryByRole("row", { name: /Harbor Lane Bakery/ })).toBeNull(),
    );
    const mill = within(screen.getByRole("row", { name: /Northmill Paper/ }));
    expect(mill.getByText("Paid")).toBeVisible();
    expect(mill.getByRole("link", { name: "BILL-2027-0001 (80.00)" })).toBeVisible();
  });

  it("say so when there are none yet", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Payments" }));
    expect(await screen.findByRole("heading", { name: "No payments yet" })).toBeVisible();
    expect(within(tile("Received this month")).getByText("$0.00")).toBeVisible();
  });
});

describe("recording a payment", () => {
  it("from the invoice it settles, taking the early-payment discount the date earns", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2027-0001", level: 1 }),
    ).toBeVisible();
    // Nothing has been set against it yet.
    expect(screen.getByText("Nothing has been set against it yet.")).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Record a payment" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    // The whole invoice is settled, for its total less the discount for paying by today.
    expect(await drawer.findByLabelText("Amount")).toHaveValue("833.00");
    expect(drawer.getByLabelText("With")).toHaveDisplayValue("Harbor Lane Bakery (made up)");
    expect(drawer.getByLabelText("What it is")).toHaveDisplayValue("A payment from them");
    expect(drawer.getByLabelText("Paid into")).toHaveDisplayValue("Assets:Checking");
    expect(drawer.getByLabelText("Amount set against Invoice INV-2027-0001")).toHaveValue("850.00");
    expect(drawer.getByRole("columnheader", { name: "Early-payment discount" })).toBeVisible();
    expect(
      drawer.getByLabelText("Take the discount of 17.00 on Invoice INV-2027-0001"),
    ).toBeChecked();
    const summary = drawer.getByText("Left on account").closest("dl");
    expect(summary).toHaveTextContent("Set against items$850.00");
    expect(summary).toHaveTextContent("Of that, discounts taken$17.00");
    expect(summary).toHaveTextContent("Left on account$0.00");

    await user.click(drawer.getByRole("button", { name: "Record the payment" }));
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      contact: "contact-bakery",
      kind: "received",
      date: "2027-01-15",
      account: "Assets:Checking",
      amount: "833.00",
      shares: [{ item: "txn-doc-january", amount: "850.00", discount: "17.00" }],
      writeOff: "",
    });
    expect(
      await screen.findByText("Recorded a payment with Harbor Lane Bakery (made up)."),
    ).toBeVisible();
    // The invoice now says what settled it, and is paid.
    const settled = within(await screen.findByRole("table", { name: "What settled it" }));
    expect(settled.getByText("Payment")).toBeVisible();
    expect(settled.getByText("850.00")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Record a payment" })).toBeNull();
    // The button that opened the drawer has gone, so focus waits on the page's heading.
    await waitFor(() =>
      expect(
        screen.getByRole("heading", { name: "Invoice INV-2027-0001", level: 1 }),
      ).toHaveFocus(),
    );
  });

  it("to a supplier, with no column for a discount none of their bills offers", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Payments" }));
    await user.click(await screen.findByRole("button", { name: "Record a payment" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    await user.selectOptions(drawer.getByLabelText("With"), "Northmill Paper (made up)");
    expect(await drawer.findByLabelText("Amount set against Bill BILL-2027-0001")).toHaveValue(
      "200.00",
    );
    expect(drawer.queryByRole("columnheader", { name: "Early-payment discount" })).toBeNull();
  });

  it("from the tab, for an amount typed as a sum, which settles the invoice it matches", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Payments" }));
    await user.click(await screen.findByRole("button", { name: "Record a payment" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    await user.selectOptions(drawer.getByLabelText("With"), "Harbor Lane Bakery (made up)");

    // With no amount, everything open is settled, oldest due first.
    const amount = await drawer.findByLabelText("Amount");
    await waitFor(() => expect(amount).toHaveValue("933.00"));
    expect(drawer.getByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue("100.00");

    // An amount that matches one invoice exactly settles that one alone.
    await user.clear(amount);
    await user.type(amount, "60+40");
    await waitFor(() =>
      expect(drawer.getByLabelText("Amount set against Invoice INV-2027-0001")).toHaveValue(""),
    );
    expect(drawer.getByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue("100.00");
    const save = drawer.getByRole("button", { name: "Record the payment" });
    await waitFor(() => expect(save).toBeEnabled());
    await user.click(save);
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      contact: "contact-bakery",
      amount: "100.00",
      shares: [{ item: "txn-doc-november", amount: "100.00", discount: "" }],
    });
    // It is listed at once.
    expect(await screen.findByRole("link", { name: "INV-2026-0007 (100.00)" })).toBeVisible();
  });

  it("changed, refusing to save while it settles more than its money", async () => {
    const { user, dispatched } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    await user.click(
      await screen.findByRole("button", {
        name: "Change the payment with Harbor Lane Bakery (made up) of 01/08/2027",
      }),
    );
    const drawer = within(await screen.findByRole("dialog", { name: "Change the payment" }));
    // It opens as it was recorded, and who it is with stays.
    expect(await drawer.findByLabelText("Amount")).toHaveValue("150.00");
    expect(drawer.getByLabelText("With")).toBeDisabled();
    const share = drawer.getByLabelText("Amount set against Invoice INV-2026-0007");
    expect(share).toHaveValue("100.00");
    expect(drawer.getByLabelText("Amount set against Invoice INV-2027-0001")).toHaveValue("");

    await user.clear(share);
    await user.type(share, "160");
    expect(
      drawer.getByText("What is set against the items is 10.00 more than the payment settles."),
    ).toBeVisible();
    const save = drawer.getByRole("button", { name: "Save the payment" });
    expect(save).toBeDisabled();

    await user.clear(share);
    await user.type(share, "90");
    expect(drawer.getByText("Left on account").closest("dl")).toHaveTextContent(
      "Left on account$60.00",
    );
    await user.click(save);
    expect(lastOf(dispatched, "editPayment")).toMatchObject({
      transaction: "txn-pay-bakery",
      payment: {
        contact: "contact-bakery",
        amount: "150.00",
        number: "1042",
        shares: [{ item: "txn-doc-november", amount: "90.00", discount: "" }],
      },
    });
    expect(
      await screen.findByText("Changed the payment with Harbor Lane Bakery (made up)."),
    ).toBeVisible();
  });
});

describe("a contact's page", () => {
  it("leads with what they owe and their credit, and applies the credit to an invoice", async () => {
    const { user, dispatched } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    expect(
      await screen.findByRole("heading", { name: "Harbor Lane Bakery (made up)", level: 1 }),
    ).toBeVisible();
    expect(screen.getByText("Customer C-0001")).toBeVisible();
    expect(within(tile("Owes you")).getByText("$800.00")).toBeVisible();
    expect(within(tile("Their credit on account")).getByText("$50.00")).toBeVisible();
    expect(within(tile("Sales this year")).getByText("$850.00")).toBeVisible();
    // A customer and not a supplier: nothing owed to them.
    expect(screen.queryByText("You owe them")).toBeNull();

    // What is open: the January invoice, and what is left of the payment, as a credit.
    const open = within(screen.getByRole("table", { name: "Open items" }));
    const invoice = within(open.getByRole("row", { name: /INV-2027-0001/ }));
    expect(invoice.getByText("Not yet due")).toBeVisible();
    const credit = within(open.getByRole("row", { name: /Payment 1042/ }));
    expect(credit.getByText("Credit waiting")).toBeVisible();
    expect(credit.getByText("(50.00)")).toBeVisible();
    // Their documents and their payments, each in a table of its own.
    expect(screen.getByRole("table", { name: "Documents" })).toBeVisible();
    expect(
      within(screen.getByRole("table", { name: "Payments received and made" })).getByText(
        "Received",
      ),
    ).toBeVisible();

    await user.click(screen.getByRole("button", { name: "Apply credit" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Apply credit" }));
    expect(await drawer.findByLabelText("Credit to apply")).toHaveDisplayValue(
      "Payment 1042 of 01/08/2027: 50.00 left",
    );
    // The credit goes as far as it can against the oldest due.
    expect(drawer.getByLabelText("Amount set against Invoice INV-2027-0001")).toHaveValue("50.00");
    await user.click(drawer.getByRole("button", { name: "Apply the credit" }));
    expect(lastOf(dispatched, "allocate")).toEqual({
      type: "allocate",
      from: "txn-pay-bakery",
      account: "acc-receivable",
      to: [{ item: "txn-doc-january", amount: "50.00", discount: "" }],
    });
    expect(
      await screen.findByText(
        "Applied a credit to what is open with Harbor Lane Bakery (made up).",
      ),
    ).toBeVisible();
    await waitFor(() =>
      expect(within(tile("Their credit on account")).getByText("$0.00")).toBeVisible(),
    );
    expect(within(tile("Their credit on account")).getByText("Nothing waiting")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Apply credit" })).toBeNull();
    // Apply credit has gone with the credit, so focus waits on the page's heading.
    await waitFor(() =>
      expect(
        screen.getByRole("heading", { name: "Harbor Lane Bakery (made up)", level: 1 }),
      ).toHaveFocus(),
    );
  });

  it("warns of a share that is more than the credit holds, and will not apply it", async () => {
    const { user } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    await user.click(await screen.findByRole("button", { name: "Apply credit" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Apply credit" }));
    const share = await drawer.findByLabelText("Amount set against Invoice INV-2027-0001");
    await user.clear(share);
    await user.type(share, "70");
    expect(drawer.getByText("That is 20.00 more than the credit holds.")).toBeVisible();
    expect(drawer.getByRole("button", { name: "Apply the credit" })).toBeDisabled();
  });
});

describe("what settled an invoice", () => {
  it("lists the payment that settled it, and takes it apart when asked", async () => {
    const { user, dispatched } = await openBusiness({ payments: true });
    await user.click(await screen.findByRole("link", { name: "INV-2026-0007" }));
    expect(
      await screen.findByRole("heading", { name: "Invoice INV-2026-0007", level: 1 }),
    ).toBeVisible();
    // Paid in full, so there is no payment to record.
    expect(screen.queryByRole("button", { name: "Record a payment" })).toBeNull();
    const settled = within(screen.getByRole("table", { name: "What settled it" }));
    expect(settled.getByText("Payment 1042")).toBeVisible();
    expect(settled.getByText("01/08/2027")).toBeVisible();

    await user.click(
      settled.getByRole("button", { name: "Take Payment 1042 apart from this document" }),
    );
    const ask = within(
      await screen.findByRole("alertdialog", {
        name: "Take Payment 1042 apart from INV-2026-0007?",
      }),
    );
    await user.click(ask.getByRole("button", { name: "Take apart" }));
    expect(lastOf(dispatched, "unallocate")).toEqual({ type: "unallocate", ids: ["alloc-bakery"] });
    expect(await screen.findByText("Took Payment 1042 apart from INV-2026-0007.")).toBeVisible();
    // It is open again, so a payment can be recorded for it.
    expect(await screen.findByText("Nothing has been set against it yet.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Record a payment" })).toBeVisible();
    // The row and its button have gone, so focus waits on the heading of their section.
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "What settled it", level: 2 })).toHaveFocus(),
    );
  });
});
