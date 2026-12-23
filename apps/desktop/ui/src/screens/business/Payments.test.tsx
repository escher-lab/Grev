// Payments as a person meets them, with a stand-in for the engine: the Payments tab, a payment
// recorded from the invoice it settles with its early-payment discount, one of part of it, one
// recorded from the tab for an amount typed as a sum, one for what is open in the currency
// chosen, one changed until it settles no more than its money, one that turns out to be a refund,
// a rate typed and a difference written off, what cannot be taken as it is typed, a contact's
// page with a credit applied from it, a payment taken apart from the invoice it settled, and
// payments in another currency. Every name and figure is made up.

import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { App } from "../../app/App";
import type { Command, PaymentKind } from "../../engine";
import { fakeEngine } from "../../test/fakeEngine";
import { letScroll } from "../../test/scroll";
import { columnsWithoutWidth, loadStylesheets } from "../../test/styles";

/** Opens Business. With payments, the bakery has paid the November invoice with 50.00 over,
 * and Northmill has been paid 80.00 of its bill. With payments in euros, the bakery has also
 * paid 120.00 EUR: 100.00 against its invoice in euros, where it has one, and the rest for
 * nothing yet. */
async function openBusiness(options: Parameters<typeof fakeEngine>[0] = {}) {
  const fake = fakeEngine(options);
  const user = userEvent.setup();
  render(<App engine={fake.engine} />);
  await user.click(await screen.findByRole("link", { name: "Business" }));
  expect(await screen.findByRole("heading", { name: "Business", level: 1 })).toBeVisible();
  return { ...fake, user };
}

/** Opens the drawer to record a payment from the bakery's own page. */
async function payBakery(options: Parameters<typeof fakeEngine>[0]) {
  const opened = await openBusiness(options);
  const { user } = opened;
  await user.click(screen.getByRole("link", { name: "Contacts" }));
  await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
  await user.click(await screen.findByRole("button", { name: "Record a payment" }));
  const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
  await drawer.findByLabelText("Amount");
  return { ...opened, drawer };
}

/** Opens the drawer to change the bakery's payment of a day, from where payments are listed. */
async function changePayment(user: ReturnType<typeof userEvent.setup>, date: string) {
  await user.click(
    await screen.findByRole("button", {
      name: new RegExp(
        `^Change the payment with Harbor Lane Bakery \\(made up\\) of ${date}, for `,
      ),
    }),
  );
  const drawer = within(await screen.findByRole("dialog", { name: "Change the payment" }));
  await drawer.findByLabelText("Amount");
  return drawer;
}

/** Saves a drawer's form once it can be, and waits for it to have gone. */
async function saveDrawer(
  user: ReturnType<typeof userEvent.setup>,
  drawer: Awaited<ReturnType<typeof changePayment>>,
  name: "Record the payment" | "Save the payment",
) {
  const save = drawer.getByRole("button", { name });
  await waitFor(() => expect(save).toBeEnabled());
  await user.click(save);
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
}

/** Records money to or from the bakery that is set against nothing and has no number. */
function noNumber(
  engine: Awaited<ReturnType<typeof openBusiness>>["engine"],
  kind: PaymentKind,
  date: string,
  amount: string,
) {
  return engine.dispatch({
    type: "recordPayment",
    contact: "contact-bakery",
    kind,
    date,
    account: "Assets:Checking",
    amount,
    shares: [],
    writeOff: "",
    number: "",
    description: "",
  });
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

  it("lists just the payments with money not yet set against anything", async () => {
    const { user, queried } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    expect(await screen.findByRole("row", { name: /Northmill Paper/ })).toBeVisible();
    const showing = screen.getByLabelText("Showing");
    expect(showing).toHaveDisplayValue("Every payment");
    await user.selectOptions(showing, "With money not yet set against anything");
    await waitFor(() => expect(screen.queryByRole("row", { name: /Northmill Paper/ })).toBeNull());
    expect(screen.getByRole("row", { name: /Harbor Lane Bakery/ })).toBeVisible();
    const asked = queried.flatMap((one) => (one.type === "payments" ? [one] : []));
    expect(asked.at(-1)).toMatchObject({ unallocated: true, search: "", offset: 0 });
    // The figures are of every payment, however the list is narrowed.
    expect(within(tile("Paid this month")).getByText("$80.00")).toBeVisible();

    // Every payment made to a supplier is for something.
    await user.click(screen.getByRole("button", { name: "Suppliers and employees" }));
    expect(await screen.findByText("No payment matches.")).toBeVisible();
  });

  it("says when every payment is set against something", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Payments" }));
    await user.selectOptions(
      await screen.findByLabelText("Showing"),
      "With money not yet set against anything",
    );
    expect(await screen.findByText("Every payment is set against something.")).toBeVisible();
  });

  it("names a payment paid back by its number, or else by its day, as it does the refund", async () => {
    const { engine, user } = await openBusiness({
      payments: true,
      refundCharged: true,
      lateInEuros: true,
      paymentsInEuros: true,
    });
    // What is left of the payment in euros, which has no number, is paid back too.
    await engine.dispatch({
      type: "recordPayment",
      contact: "contact-bakery",
      kind: "refund_to_them",
      date: "2027-01-14",
      account: "Assets:Checking",
      amount: "25.00",
      owedAccount: "acc-sales-eur",
      shares: [{ item: "txn-pay-abroad", amount: "20.00", discount: "" }],
      writeOff: "",
      number: "",
      description: "",
    });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    const table = within(await screen.findByRole("table", { name: "Payments received and made" }));
    const settledOn = (day: string) =>
      within(table.getByRole("row", { name: new RegExp(`^${day}`) })).getAllByRole("cell")[5];
    expect(settledOn("01/14/2027")).toHaveTextContent(/^Payment of 01\/11\/2027 \(20\.00 EUR\)$/);
    expect(settledOn("01/13/2027")).toHaveTextContent(/^Payment 1042 \(20\.00\)$/);
    expect(settledOn("01/11/2027")).toHaveTextContent(
      /^INV-2026-0008 \(100\.00 EUR\), Refund of 01\/14\/2027 \(20\.00 EUR\)$/,
    );
    expect(settledOn("01/08/2027")).toHaveTextContent(
      /^INV-2026-0007 \(100\.00\), Refund of 01\/13\/2027 \(20\.00\)$/,
    );
  });

  it("comes a page at a time, each counted, and words find a payment on any page", async () => {
    // Four hundred older payments, each of an invoice paid in full.
    const { user, queried } = await openBusiness({ older: 400 });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    const table = await screen.findByRole("table", { name: "Payments received and made" });
    expect(table).toHaveAttribute("aria-rowcount", "401");
    // The figures are of every payment, though only the first page came with them.
    expect(within(tile("Not yet set against anything")).getByText("$0.00")).toBeVisible();
    const asked = () => queried.flatMap((one) => (one.type === "payments" ? [one] : []));
    expect(asked()[0]).toMatchObject({ offset: 0, limit: 200 });
    // The page after the first is asked for before a scroll or the keyboard reaches it.
    await waitFor(() => expect(asked().map((one) => one.offset)).toContain(200));

    // The oldest is on the second and last page, which was there before it was scrolled to.
    const region = table.parentElement as HTMLElement;
    letScroll(region)(395);
    const oldest = await within(table).findByRole("row", { name: /^10\/27\/2025/ });
    expect(oldest).toHaveAttribute("aria-rowindex", "401");
    expect(within(oldest).getByText("· 5400")).toBeVisible();
    expect(within(oldest).getByRole("link", { name: "INV-2025-0400 (100.00)" })).toBeVisible();
    expect(asked().map((one) => one.offset)).toEqual([0, 200]);

    // Words are looked for in every payment, not only in those sent so far, and what they find is
    // shown from its top.
    await user.type(screen.getByLabelText("Find payments"), "5400");
    await waitFor(() => expect(table).toHaveAttribute("aria-rowcount", "2"));
    expect(within(table).getByRole("row", { name: /^10\/27\/2025/ })).toBeVisible();
    expect(region.scrollTop).toBe(0);
    expect(asked().at(-1)).toMatchObject({ search: "5400", offset: 0, limit: 200 });
  });

  it("keeps its columns in place as rows come into view", async () => {
    const { user } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    const table = await screen.findByRole("table", { name: "Payments received and made" });
    loadStylesheets();
    // Names take what the others leave.
    expect(columnsWithoutWidth(table)).toEqual(["With"]);
  });

  it("say so when there are none yet", async () => {
    const { user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Payments" }));
    expect(await screen.findByRole("heading", { name: "No payments yet" })).toBeVisible();
    expect(within(tile("Received this month")).getByText("$0.00")).toBeVisible();
    expect(within(tile("Received this month")).queryByText(/^Not counting/)).toBeNull();
  });

  it("says which currency a payment is in, and how many more wait in others", async () => {
    const { user } = await openBusiness({
      payments: true,
      lateInEuros: true,
      paymentsInEuros: true,
    });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    const table = within(await screen.findByRole("table", { name: "Payments received and made" }));
    const abroad = within(table.getByRole("row", { name: /INV-2026-0008/ }));
    // What it came to, what it settled and what is left of it.
    expect(abroad.getByText("120.00 EUR")).toBeVisible();
    expect(abroad.getByRole("link", { name: /INV-2026-0008/ })).toHaveTextContent(
      "INV-2026-0008 (100.00 EUR)",
    );
    expect(abroad.getByText("20.00 EUR")).toBeVisible();
    // One in the book's own currency needs no more than its figures.
    const home = within(table.getByRole("row", { name: /INV-2026-0007/ }));
    expect(home.getByText("150.00")).toBeVisible();
    expect(home.getByRole("link", { name: "INV-2026-0007 (100.00)" })).toBeVisible();

    const waiting = within(tile("Not yet set against anything"));
    expect(waiting.getByText("$50.00")).toBeVisible();
    expect(waiting.getByText("On 1 payment, not counting 1 in another currency")).toBeVisible();
    // What came in this month leaves out the payment in euros, and says so.
    expect(
      within(tile("Received this month")).getByText("Not counting 1 payment in another currency"),
    ).toBeVisible();
    expect(within(tile("Paid this month")).queryByText(/^Not counting/)).toBeNull();
  });

  it("never says every payment is set against something while one in another currency waits", async () => {
    const { user } = await openBusiness({ paymentsInEuros: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    await screen.findByRole("table", { name: "Payments received and made" });
    const waiting = within(tile("Not yet set against anything"));
    expect(waiting.getByText("$0.00")).toBeVisible();
    expect(waiting.getByText("1 payment in another currency is waiting")).toBeVisible();
    expect(waiting.queryByText("Every payment is set against something")).toBeNull();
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

  it("of part of the invoice it was opened from, though another is open for as much", async () => {
    const { user, dispatched } = await openBusiness();
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    await user.click(await screen.findByRole("button", { name: "Record a payment" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    const amount = await drawer.findByLabelText("Amount");
    // The November invoice, the older of the two, asks for just 100.00.
    await user.clear(amount);
    await user.type(amount, "100");
    await waitFor(() =>
      expect(drawer.getByLabelText("Amount set against Invoice INV-2027-0001")).toHaveValue(
        "100.00",
      ),
    );
    expect(drawer.getByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue("");
    await saveDrawer(user, drawer, "Record the payment");
    const part = (figure: string) => ({
      amount: figure,
      shares: [{ item: "txn-doc-january", amount: figure, discount: "" }],
    });
    expect(lastOf(dispatched, "recordPayment")).toMatchObject(part("100.00"));

    // Changed to another amount, it is still for the one it settled.
    await user.click(screen.getByRole("link", { name: "Business" }));
    await user.click(await screen.findByRole("link", { name: "Payments" }));
    const change = await changePayment(user, "01/15/2027");
    await user.clear(change.getByLabelText("Amount"));
    await user.type(change.getByLabelText("Amount"), "90");
    await waitFor(() =>
      expect(change.getByLabelText("Amount set against Invoice INV-2027-0001")).toHaveValue(
        "90.00",
      ),
    );
    expect(change.getByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue("");
    await saveDrawer(user, change, "Save the payment");
    expect(lastOf(dispatched, "editPayment")).toMatchObject({ payment: part("90.00") });
  });

  it("keeps to the invoice chosen by hand as the amount and the day are put right", async () => {
    const { user, dispatched, drawer } = await payBakery({});
    const amount = drawer.getByLabelText("Amount");
    const share = (number: string) => drawer.getByLabelText(`Amount set against Invoice ${number}`);
    await user.clear(amount);
    await user.type(amount, "100");
    await waitFor(() => expect(share("INV-2027-0001")).toHaveValue(""));
    expect(share("INV-2026-0007")).toHaveValue("100.00");

    // It was for the other, which stays where it is in the list.
    const rows = () => drawer.getAllByRole("checkbox", { name: /^Settle / });
    const [november, january] = rows();
    expect(november).toHaveAccessibleName("Settle Invoice INV-2026-0007");
    await user.click(drawer.getByLabelText("Settle Invoice INV-2026-0007"));
    await user.type(share("INV-2027-0001"), "100");
    expect(share("INV-2026-0007")).toHaveValue("");
    await user.type(amount, "{Backspace}5");
    await waitFor(() => expect(share("INV-2027-0001")).toHaveValue("105.00"));
    expect(share("INV-2026-0007")).toHaveValue("");
    expect(rows()).toEqual([november, january]);
    fireEvent.change(drawer.getByLabelText("Date"), { target: { value: "2027-01-14" } });
    const save = drawer.getByRole("button", { name: "Record the payment" });
    await waitFor(() => expect(save).toBeEnabled());
    expect(share("INV-2027-0001")).toHaveValue("105.00");
    expect(rows()).toEqual([november, january]);

    // What it cannot take waits on account: the one unticked is never ticked again for it.
    await user.clear(amount);
    await user.type(amount, "900");
    await waitFor(() => expect(share("INV-2027-0001")).toHaveValue("850.00"));
    expect(share("INV-2026-0007")).toHaveValue("");
    const summary = drawer.getByText("Left on account").closest("dl");
    expect(summary).toHaveTextContent("Of that, discounts taken$17.00");
    expect(summary).toHaveTextContent("Left on account$67.00");
    await saveDrawer(user, drawer, "Record the payment");
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      date: "2027-01-14",
      amount: "900.00",
      shares: [{ item: "txn-doc-january", amount: "850.00", discount: "17.00" }],
    });
  });

  it("settles nothing once nothing is ticked, whatever the amount is put right to", async () => {
    const { user, dispatched, drawer } = await payBakery({});
    const amount = drawer.getByLabelText("Amount");
    await user.clear(amount);
    await user.type(amount, "105");
    const november = drawer.getByLabelText("Settle Invoice INV-2026-0007");
    const january = drawer.getByLabelText("Settle Invoice INV-2027-0001");
    await waitFor(() => expect(january).toBeChecked());
    await user.click(november);
    await user.click(january);
    await user.type(amount, "{Backspace}0");
    const save = drawer.getByRole("button", { name: "Record the payment" });
    await waitFor(() => expect(save).toBeEnabled());
    expect(november).not.toBeChecked();
    expect(january).not.toBeChecked();
    expect(drawer.getByText("Left on account").closest("dl")).toHaveTextContent("$100.00");
    await saveDrawer(user, drawer, "Record the payment");
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({ amount: "100.00", shares: [] });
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

  it("makes the account for what is owed in a contact's currency with the first payment", async () => {
    const { user, dispatched, drawer } = await payBakery({ paysInEuros: true });
    // It starts with what they owe, which is in dollars, and offers their usual currency too.
    const choice = within(drawer.getByRole("group", { name: "Which to settle" }));
    expect(choice.getByRole("button", { name: "2 items in USD" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(drawer.queryByText(/^Nothing has been owed in EUR/)).toBeNull();
    await user.click(choice.getByRole("button", { name: "Nothing in EUR" }));
    expect(
      await drawer.findByText(
        "Nothing has been owed in EUR before, so this makes an account for it: sales:EUR.",
      ),
    ).toBeVisible();

    // 50.00 dollars are worth 40.00 euros, all of it on account.
    const amount = drawer.getByLabelText("Amount");
    await user.clear(amount);
    await user.type(amount, "50");
    await waitFor(() =>
      expect(drawer.getByText("Left on account").closest("dl")).toHaveTextContent("€40.00"),
    );
    await saveDrawer(user, drawer, "Record the payment");
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      amount: "50.00",
      owedAccount: "sales:EUR",
      shares: [],
    });
  });

  it("settles what is open in the currency chosen, of those something is open in", async () => {
    const { user, dispatched, drawer } = await payBakery({ lateInEuros: true });
    // It starts with the book's own, and says what is open in the other.
    const choice = within(drawer.getByRole("group", { name: "Which to settle" }));
    const dollars = choice.getByRole("button", { name: "2 items in USD" });
    const euros = choice.getByRole("button", { name: "1 item in EUR" });
    expect(dollars).toHaveAttribute("aria-pressed", "true");
    expect(euros).toHaveAttribute("aria-pressed", "false");
    expect(drawer.getByText("One payment can settle items in one of these only.")).toBeVisible();
    const november = drawer.getByLabelText("Amount set against Invoice INV-2026-0007");
    expect(november).toHaveValue("100.00");
    expect(drawer.queryByLabelText("Amount set against Invoice INV-2026-0008")).toBeNull();
    await user.clear(november);
    await user.type(november, "90");

    await user.click(euros);
    expect(await drawer.findByLabelText("Amount set against Invoice INV-2026-0008")).toHaveValue(
      "500.00",
    );
    expect(euros).toHaveAttribute("aria-pressed", "true");
    expect(drawer.queryByLabelText("Amount set against Invoice INV-2026-0007")).toBeNull();
    const row = within(drawer.getByRole("row", { name: /INV-2026-0008/ }));
    expect(row.getByText("500.00 EUR")).toBeVisible();
    // 500.00 euros take 625.00 dollars, at the day's rate.
    expect(drawer.getByLabelText("Amount")).toHaveValue("625.00");
    expect(drawer.getByText("Set against items").closest("dl")).toHaveTextContent("€500.00");

    // Back again, what was typed has gone with the choice.
    await user.click(dollars);
    expect(await drawer.findByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue(
      "100.00",
    );
    await user.click(euros);
    await drawer.findByLabelText("Amount set against Invoice INV-2026-0008");
    const save = drawer.getByRole("button", { name: "Record the payment" });
    await waitFor(() => expect(save).toBeEnabled());
    await user.click(save);
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      contact: "contact-bakery",
      account: "Assets:Checking",
      amount: "625.00",
      owedAccount: "acc-sales-eur",
      shares: [{ item: "txn-doc-abroad", amount: "500.00", discount: "" }],
    });
    // The invoice in euros is settled, and those in dollars are not.
    await screen.findByText("Recorded a payment with Harbor Lane Bakery (made up).");
    const open = within(screen.getByRole("table", { name: "Open items" }));
    await waitFor(() => expect(open.queryByRole("row", { name: /INV-2026-0008/ })).toBeNull());
    expect(open.getByRole("row", { name: /INV-2026-0007/ })).toBeVisible();
  });

  it("starts with what is open, though nothing is in the book's own currency", async () => {
    const { user, drawer } = await payBakery({ paymentsInEuros: true });
    // Everything they owe is in dollars, so there is nothing to choose.
    expect(drawer.queryByRole("group", { name: "Which to settle" })).toBeNull();

    // All there is to pay back is in euros.
    await user.selectOptions(drawer.getByLabelText("What it is"), "A refund to them");
    const choice = within(await drawer.findByRole("group", { name: "Which to settle" }));
    expect(choice.getByRole("button", { name: "1 item in EUR" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(drawer.getByLabelText("Amount set against Payment of 01/11/2027")).toHaveValue("120.00");
    // There is an invoice in dollars, but no credit to pay back.
    await user.click(choice.getByRole("button", { name: "Nothing in USD" }));
    expect(
      await drawer.findByText("They have no credit waiting in USD now, so it settles nothing."),
    ).toBeVisible();

    // The choice was for a refund to them, and goes when that does.
    await user.selectOptions(drawer.getByLabelText("What it is"), "A payment from them");
    expect(await drawer.findByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue(
      "100.00",
    );
    await user.selectOptions(drawer.getByLabelText("What it is"), "A refund to them");
    expect(await drawer.findByLabelText("Amount set against Payment of 01/11/2027")).toHaveValue(
      "120.00",
    );
  });

  it("lets the choice of currency go when it is with somebody else", async () => {
    const { user, drawer } = await payBakery({ lateInEuros: true });
    await user.click(drawer.getByRole("button", { name: "1 item in EUR" }));
    await drawer.findByLabelText("Amount set against Invoice INV-2026-0008");
    await user.selectOptions(drawer.getByLabelText("With"), "Northmill Paper (made up)");
    expect(await drawer.findByLabelText("Amount set against Bill BILL-2027-0001")).toHaveValue(
      "200.00",
    );
    expect(drawer.queryByRole("group", { name: "Which to settle" })).toBeNull();
  });

  it("changed, refusing to save while it settles more than its money", async () => {
    const { user, dispatched } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    await user.click(
      await screen.findByRole("button", {
        name: "Change the payment with Harbor Lane Bakery (made up) of 01/08/2027, for $150.00",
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

  it("changed to a refund, which settles none of the invoices a payment does", async () => {
    const { user, dispatched } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    const change = await changePayment(user, "01/08/2027");
    expect(change.getByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue("100.00");
    await user.selectOptions(change.getByLabelText("What it is"), "A refund to them");
    // An invoice of theirs is open, but a refund has only a credit to settle.
    expect(
      await change.findByText("They have no credit waiting now, so it settles nothing."),
    ).toBeVisible();
    expect(change.queryByText(/Nothing is open with them/)).toBeNull();
    expect(
      change.getByText("What is not set against a credit is money they owe you."),
    ).toBeVisible();
    expect(change.queryByLabelText("Amount set against Invoice INV-2026-0007")).toBeNull();
    expect(change.getByLabelText("Amount")).toHaveValue("150.00");
    expect(change.getByLabelText("Paid from")).toHaveDisplayValue("Assets:Checking");

    // Put back as it was, it is for what it was for.
    await user.selectOptions(change.getByLabelText("What it is"), "A payment from them");
    expect(await change.findByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue(
      "100.00",
    );
    await user.selectOptions(change.getByLabelText("What it is"), "A refund to them");
    await saveDrawer(user, change, "Save the payment");
    expect(lastOf(dispatched, "editPayment")).toMatchObject({
      transaction: "txn-pay-bakery",
      payment: { kind: "refund_to_them", amount: "150.00", shares: [] },
    });
    expect(await screen.findByRole("row", { name: /Refund to them/ })).toBeVisible();
  });

  it("says who owes what is left of a refund, where what is left of a payment is a credit", async () => {
    const { user, drawer } = await payBakery({ payments: true });
    const credit =
      "What is not set against anything waits as a credit, to set against what comes later.";
    const left = () => drawer.getByText("Left on account").closest("dl");
    const amount = () => drawer.getByLabelText("Amount");
    const kind = () => drawer.getByLabelText("What it is");
    await user.clear(amount());
    await user.type(amount(), "900");
    expect(await drawer.findByText(credit)).toBeVisible();

    // They have 50.00 waiting, so of 70.00 paid back they owe 20.00.
    await user.selectOptions(kind(), "A refund to them");
    const share = await drawer.findByLabelText("Amount set against Payment 1042");
    await user.clear(amount());
    await user.type(amount(), "50");
    await waitFor(() => expect(left()).toHaveTextContent("Left on account$0.00"));
    expect(drawer.queryByText(/money they owe you/)).toBeNull();
    await user.type(amount(), "{Backspace}{Backspace}70");
    await waitFor(() => expect(left()).toHaveTextContent("Left on account$20.00"));
    expect(share).toHaveValue("50.00");
    expect(
      drawer.getByText("What is not set against a credit is money they owe you."),
    ).toBeVisible();
    expect(drawer.queryByText(credit)).toBeNull();

    // A supplier who pays back more than they were overpaid is owed it.
    await user.selectOptions(drawer.getByLabelText("With"), "Northmill Paper (made up)");
    await waitFor(() => expect(kind()).toHaveDisplayValue("A payment to them"));
    await user.selectOptions(kind(), "A refund from them");
    expect(
      await drawer.findByText("You have no credit waiting with them now, so it settles nothing."),
    ).toBeVisible();
    expect(
      drawer.getByText("What is not set against a credit is money you owe them."),
    ).toBeVisible();
  });

  it("tells payments with no number apart by their day, and by what is left of each", async () => {
    const { engine, user } = await openBusiness();
    await noNumber(engine, "received", "2027-01-09", "30.00");
    await noNumber(engine, "received", "2027-01-12", "45.00");
    await noNumber(engine, "received", "2027-01-12", "60.00");
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    await user.click(await screen.findByRole("button", { name: "Record a payment" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    // A document goes by its number, and needs no more than that.
    expect(await drawer.findByLabelText("Amount set against Invoice INV-2026-0007")).toBeVisible();
    expect(drawer.getByRole("checkbox", { name: "Settle Invoice INV-2026-0007" })).toBeVisible();

    await user.selectOptions(drawer.getByLabelText("What it is"), "A refund to them");
    const first = await drawer.findByLabelText("Amount set against Payment of 01/09/2027");
    expect(first).toHaveAccessibleDescription("Open 30.00");
    expect(drawer.getByRole("checkbox", { name: "Settle Payment of 01/09/2027" })).toBeVisible();
    // Two of one day have the same name, so what is left of each is said too.
    const twin = (left: string) =>
      drawer.getByRole("textbox", {
        name: "Amount set against Payment of 01/12/2027",
        description: `Open ${left}`,
      });
    expect(twin("45.00")).toHaveValue("45.00");
    expect(twin("60.00")).toHaveValue("60.00");
    await user.click(
      drawer.getByRole("checkbox", {
        name: "Settle Payment of 01/12/2027",
        description: "Open 60.00",
      }),
    );
    expect(twin("45.00")).toHaveValue("45.00");
    expect(twin("60.00")).toHaveValue("");
  });

  it("says what cannot be taken, and keeps the form as it was typed", async () => {
    const { user, drawer } = await payBakery({ writesOff: true });
    const save = drawer.getByRole("button", { name: "Record the payment" });
    const share = () => drawer.getByLabelText("Amount set against Invoice INV-2026-0007");
    const huge = "99999999999999999999";

    // A figure too large to keep is said to be, at its own field.
    for (const label of ["Amount", "Written off"]) {
      const field = drawer.getByLabelText(label);
      await user.clear(field);
      await user.type(field, huge);
      expect(field).toHaveValue(huge);
      expect(field).toBeInvalid();
      expect(field).toHaveAccessibleDescription("That figure is too large to keep.");
      expect(save).toBeDisabled();
      expect(share()).toBeVisible();
      await user.clear(field);
      await user.type(field, label === "Amount" ? "100" : "0");
      await waitFor(() => expect(save).toBeEnabled());
      expect(field).toBeValid();
    }

    // So is a day that is none, as a year of more figures than four is. Typing stops at four.
    const date = drawer.getByLabelText("Date");
    expect(date).toHaveAttribute("max", "9999-12-31");
    fireEvent.change(date, { target: { value: "252026-12-15" } });
    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "252026-12-15 can’t be read as a date.",
    );
    expect(save).toBeDisabled();
    expect(drawer.getByLabelText("Amount")).toHaveValue("100");
    expect(share()).toHaveValue("100.00");
    fireEvent.change(date, { target: { value: "2027-01-14" } });
    await waitFor(() => expect(save).toBeEnabled());
    expect(drawer.queryByRole("alert")).toBeNull();
    expect(date).toHaveValue("2027-01-14");
  });

  it("says why, where there is nothing it can start from", async () => {
    const { engine, user } = await openBusiness({ payments: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    // Deleted somewhere else in the meantime.
    engine.paymentDraft = () =>
      Promise.reject({ code: "payment.not_found", message: "no such payment", details: {} });
    await user.click(
      await screen.findByRole("button", {
        name: "Change the payment with Harbor Lane Bakery (made up) of 01/08/2027, for $150.00",
      }),
    );
    const drawer = within(await screen.findByRole("dialog", { name: "Change the payment" }));
    expect(await drawer.findByRole("alert")).toHaveTextContent(
      "That payment is no longer in the book.",
    );
    expect(drawer.queryByText("Working out what it settles")).toBeNull();
    expect(drawer.getByRole("button", { name: "Save the payment" })).toBeDisabled();
  });

  it("never turns into another kind by itself, once its contact is no customer", async () => {
    const { engine, user } = await openBusiness({ payments: true });
    const { contact } = await engine.contact("contact-bakery");
    await engine.dispatch({
      type: "editContact",
      id: "contact-bakery",
      contact: { ...contact, customer: false, supplier: true },
    });
    const why =
      "Harbor Lane Bakery (made up) is not a customer, so this payment cannot be with them.";
    await user.click(screen.getByRole("link", { name: "Payments" }));
    const change = await changePayment(user, "01/08/2027");
    expect(change.getByLabelText("What it is")).toHaveDisplayValue("A payment from them");
    expect(change.getByRole("alert")).toHaveTextContent(why);
    // What is open with them was never looked at, so nothing is said of it.
    expect(change.queryByText(/Nothing is open with them now/)).toBeNull();
    expect(change.getByRole("button", { name: "Save the payment" })).toBeDisabled();
    await user.click(change.getByRole("button", { name: "Cancel" }));

    // Nor does one recorded from an invoice of theirs.
    await user.click(screen.getByRole("link", { name: "Sales" }));
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    await user.click(await screen.findByRole("button", { name: "Record a payment" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    expect(await drawer.findByRole("alert")).toHaveTextContent(why);
    expect(drawer.getByLabelText("What it is")).toHaveDisplayValue("A payment from them");
    expect(drawer.getByRole("button", { name: "Record the payment" })).toBeDisabled();
  });

  it("says who it is with, though they are no longer active", async () => {
    const { engine, user, dispatched } = await openBusiness({ payments: true });
    const retire = async (id: string) => {
      const { contact } = await engine.contact(id);
      await engine.dispatch({
        type: "editContact",
        id,
        contact: { ...contact, active: false },
      });
    };
    await retire("contact-bakery");
    const names = (who: HTMLElement) =>
      within(who)
        .getAllByRole("option")
        .map((option) => option.textContent);
    const kinds = ["A payment from them", "A refund to them"];

    // From an invoice of theirs. Nobody else who is no longer active is offered with them.
    await user.click(await screen.findByRole("link", { name: "INV-2027-0001" }));
    await user.click(await screen.findByRole("button", { name: "Record a payment" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    await drawer.findByLabelText("Amount");
    const who = drawer.getByLabelText("With");
    expect(who).toHaveDisplayValue("Harbor Lane Bakery (made up)");
    expect(names(who)).toEqual(["Harbor Lane Bakery (made up)", "Northmill Paper (made up)"]);
    expect(names(drawer.getByLabelText("What it is"))).toEqual(kinds);
    await saveDrawer(user, drawer, "Record the payment");
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({ contact: "contact-bakery" });

    // As one is changed, though nobody is active any more.
    await retire("contact-mill");
    await user.click(screen.getByRole("link", { name: "Business" }));
    await user.click(await screen.findByRole("link", { name: "Payments" }));
    const change = await changePayment(user, "01/08/2027");
    expect(change.getByLabelText("With")).toHaveDisplayValue("Harbor Lane Bakery (made up)");
    expect(names(change.getByLabelText("What it is"))).toEqual(kinds);
    expect(change.queryByText("There are no contacts to pay or be paid by yet.")).toBeNull();
    await user.click(change.getByRole("button", { name: "Cancel" }));

    // And from their own page.
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("checkbox", { name: "Show those no longer active" }));
    await user.click(await screen.findByRole("link", { name: "Northmill Paper (made up)" }));
    await user.click(await screen.findByRole("button", { name: "Record a payment" }));
    const bill = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    await bill.findByLabelText("Amount");
    expect(bill.getByLabelText("With")).toHaveDisplayValue("Northmill Paper (made up)");
    expect(bill.getByLabelText("What it is")).toHaveDisplayValue("A payment to them");
  });

  it("asks only what it can be with them, opened from a page that does not say", async () => {
    const { engine, user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("link", { name: "Northmill Paper (made up)" }));
    const asked: string[] = [];
    const draft = engine.paymentDraft.bind(engine);
    engine.paymentDraft = (query) => {
      asked.push(query.kind);
      return draft(query);
    };
    await user.click(await screen.findByRole("button", { name: "Record a payment" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    expect(await drawer.findByLabelText("Amount set against Bill BILL-2027-0001")).toBeVisible();
    expect(drawer.getByLabelText("What it is")).toHaveDisplayValue("A payment to them");
    // A supplier is never a customer, so what they might have paid is never asked about.
    expect(asked).toEqual(["paid"]);
  });

  it("names nobody in place of a contact it cannot find", async () => {
    const { engine, user } = await openBusiness();
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    const pay = await screen.findByRole("button", { name: "Record a payment" });
    // Deleted somewhere else in the meantime.
    const everyone = engine.contacts.bind(engine);
    engine.contacts = async (query) => {
      const found = await everyone(query);
      return {
        ...found,
        contacts: found.contacts.filter((contact) => contact.id !== "contact-bakery"),
      };
    };
    const draft = engine.paymentDraft.bind(engine);
    engine.paymentDraft = (query) =>
      query.contact === "contact-bakery"
        ? Promise.reject({ code: "contact.not_found", message: "no such contact", details: {} })
        : draft(query);
    await user.click(pay);
    const drawer = within(await screen.findByRole("dialog", { name: "Record a payment" }));
    expect(await drawer.findByRole("alert")).toHaveTextContent("That contact is not in this book.");
    const who = drawer.getByLabelText("With");
    expect(who).toHaveDisplayValue("Choose who it is with");
    expect(drawer.getByRole("button", { name: "Record the payment" })).toBeDisabled();

    // Somebody else can be chosen, and is then who it is with.
    await user.selectOptions(who, "Northmill Paper (made up)");
    expect(await drawer.findByLabelText("Amount set against Bill BILL-2027-0001")).toBeVisible();
    expect(who).toHaveDisplayValue("Northmill Paper (made up)");
    expect(within(who).queryByRole("option", { name: "Choose who it is with" })).toBeNull();
  });

  it("never lists one contact's invoices under another's name", async () => {
    const { engine, user, drawer } = await payBakery({});
    expect(drawer.getByLabelText("Amount set against Invoice INV-2026-0007")).toBeVisible();
    // Deleted somewhere else in the meantime.
    const draft = engine.paymentDraft.bind(engine);
    engine.paymentDraft = (query) =>
      query.contact === "contact-bakery"
        ? draft(query)
        : Promise.reject({ code: "contact.not_found", message: "no such contact", details: {} });
    const who = drawer.getByLabelText("With");
    await user.selectOptions(who, "Northmill Paper (made up)");
    expect(await drawer.findByRole("alert")).toHaveTextContent("That contact is not in this book.");
    expect(drawer.queryByLabelText("Amount set against Invoice INV-2026-0007")).toBeNull();
    expect(drawer.getByRole("button", { name: "Record the payment" })).toBeDisabled();

    await user.selectOptions(who, "Harbor Lane Bakery (made up)");
    expect(await drawer.findByLabelText("Amount set against Invoice INV-2026-0007")).toBeVisible();
    expect(drawer.queryByRole("alert")).toBeNull();
  });

  it("at a rate typed, which says what the money settles, and stays the payment's", async () => {
    const { user, dispatched, drawer } = await payBakery({ lateInEuros: true });
    await user.click(drawer.getByRole("button", { name: "1 item in EUR" }));
    const share = await drawer.findByLabelText("Amount set against Invoice INV-2026-0008");
    const amount = drawer.getByLabelText("Amount");
    const rate = drawer.getByLabelText("Rate");
    // The price list's, until another is typed.
    expect(rate).toHaveValue("0.8");
    expect(amount).toHaveValue("625.00");
    await user.clear(rate);
    await user.type(rate, "0.75");
    // It says what money settles the 500.00 euros, and what a hundred dollars settle of them.
    await waitFor(() => expect(amount).toHaveValue("666.67"));
    expect(share).toHaveValue("500.00");
    await user.clear(amount);
    await user.type(amount, "100");
    await waitFor(() => expect(share).toHaveValue("75.00"));
    const summary = drawer.getByText("Left on account").closest("dl");
    expect(summary).toHaveTextContent("Set against items€75.00Left on account€0.00");
    await saveDrawer(user, drawer, "Record the payment");
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      amount: "100.00",
      rate: "0.75",
      shares: [{ item: "txn-doc-abroad", amount: "75.00", discount: "" }],
    });

    // Changed in something else, it is worth what it was.
    let change = await changePayment(user, "01/15/2027");
    expect(change.getByLabelText("Rate")).toHaveValue("0.75");
    expect(change.getByLabelText("Amount")).toHaveValue("100.00");
    expect(change.getByLabelText("Amount set against Invoice INV-2026-0008")).toHaveValue("75.00");
    await user.type(change.getByLabelText("Description"), "First of several");
    await saveDrawer(user, change, "Save the payment");
    const { payment } = lastOf(dispatched, "editPayment") as unknown as { payment: object };
    expect(payment).toMatchObject({
      amount: "100.00",
      description: "First of several",
      shares: [{ item: "txn-doc-abroad", amount: "75.00", discount: "" }],
    });
    // Nothing is said of the rate, so it keeps its own.
    expect(payment).not.toHaveProperty("rate");

    // Emptied, it is the price list's again.
    change = await changePayment(user, "01/15/2027");
    expect(change.getByLabelText("Rate")).toHaveValue("0.75");
    await user.clear(change.getByLabelText("Rate"));
    await waitFor(() =>
      expect(change.getByLabelText("Amount set against Invoice INV-2026-0008")).toHaveValue(
        "80.00",
      ),
    );
    expect(change.getByLabelText("Rate")).toHaveValue("");
    await saveDrawer(user, change, "Save the payment");
    expect(lastOf(dispatched, "editPayment")).toMatchObject({
      payment: {
        rate: "",
        shares: [{ item: "txn-doc-abroad", amount: "80.00", discount: "" }],
      },
    });
    change = await changePayment(user, "01/15/2027");
    expect(change.getByLabelText("Rate")).toHaveValue("0.8");
  });

  it("asks for a rate where the price list has none for the day, and takes the one typed", async () => {
    const { user, dispatched, drawer } = await payBakery({ lateInEuros: true });
    await user.click(drawer.getByRole("button", { name: "1 item in EUR" }));
    await drawer.findByLabelText("Amount set against Invoice INV-2026-0008");
    fireEvent.change(drawer.getByLabelText("Date"), { target: { value: "2025-12-31" } });
    const asks =
      "There is no rate from USD to EUR on 12/31/2025. Add one to the price list, or type it.";
    expect(await drawer.findByText(asks)).toBeVisible();
    // Until it has one it cannot say what money would settle it.
    const amount = drawer.getByLabelText("Amount");
    expect(amount).toHaveValue("");
    expect(drawer.queryByText("Left on account")).toBeNull();
    const save = drawer.getByRole("button", { name: "Record the payment" });
    expect(save).toBeDisabled();

    // Nought is how most rates begin, so it is no mistake until the field is left.
    const rate = drawer.getByLabelText("Rate");
    const wrong = "Type a rate above nought, such as 0.92.";
    await user.type(rate, "0");
    expect(drawer.queryByText(wrong)).toBeNull();
    await user.tab();
    expect(drawer.getByText(wrong)).toBeVisible();
    expect(rate).toBeInvalid();
    expect(save).toBeDisabled();

    await user.type(rate, ".75");
    await waitFor(() => expect(amount).toHaveValue("666.67"));
    expect(drawer.queryByText(wrong)).toBeNull();
    expect(drawer.queryByText(asks)).toBeNull();
    await saveDrawer(user, drawer, "Record the payment");
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      date: "2025-12-31",
      amount: "666.67",
      rate: "0.75",
      shares: [{ item: "txn-doc-abroad", amount: "500.00", discount: "" }],
    });
  });

  it("lets a rate typed go with the account whose money it was for", async () => {
    const { user, dispatched, drawer } = await payBakery({ lateInEuros: true });
    await user.click(drawer.getByRole("button", { name: "1 item in EUR" }));
    await drawer.findByLabelText("Amount set against Invoice INV-2026-0008");
    const account = drawer.getByLabelText("Paid into");
    await user.clear(drawer.getByLabelText("Rate"));
    await user.type(drawer.getByLabelText("Rate"), "0.75");
    await waitFor(() => expect(drawer.getByLabelText("Amount")).toHaveValue("666.67"));
    // Another account in dollars changes nothing of it.
    await user.selectOptions(account, "Assets:Cash");
    expect(drawer.getByLabelText("Rate")).toHaveValue("0.75");
    // Euros need no rate.
    await user.selectOptions(account, "Assets:Euro account");
    await waitFor(() => expect(drawer.getByLabelText("Amount")).toHaveValue("500.00"));
    expect(drawer.queryByLabelText("Rate")).toBeNull();
    await user.selectOptions(account, "Assets:Checking");
    expect(await drawer.findByLabelText("Rate")).toHaveValue("0.8");
    await waitFor(() => expect(drawer.getByLabelText("Amount")).toHaveValue("625.00"));
    await saveDrawer(user, drawer, "Record the payment");
    expect(lastOf(dispatched, "recordPayment")).not.toHaveProperty("rate");
  });

  it("with a difference written off, which settles with the money, and stays written off", async () => {
    const { user, dispatched, drawer } = await payBakery({ writesOff: true });
    const amount = drawer.getByLabelText("Amount");
    const share = drawer.getByLabelText("Amount set against Invoice INV-2026-0007");
    await user.clear(amount);
    await user.type(amount, "99");
    await waitFor(() => expect(share).toHaveValue("99.00"));
    expect(
      drawer.getByText(
        "A small difference settled without money moving. It is kept in Expenses:Rounding.",
      ),
    ).toBeVisible();
    await user.type(drawer.getByLabelText("Written off"), "1");
    await waitFor(() => expect(share).toHaveValue("100.00"));
    const summary = drawer.getByText("Left on account").closest("dl");
    expect(summary).toHaveTextContent("Set against items$100.00Left on account$0.00");
    await saveDrawer(user, drawer, "Record the payment");
    const settled = [{ item: "txn-doc-november", amount: "100.00", discount: "" }];
    expect(lastOf(dispatched, "recordPayment")).toMatchObject({
      amount: "99.00",
      writeOff: "1.00",
      shares: settled,
    });

    // It opens with it, and can be saved as it is.
    let change = await changePayment(user, "01/15/2027");
    expect(change.getByLabelText("Written off")).toHaveValue("1.00");
    expect(change.getByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue("100.00");
    expect(change.queryByText(/more than the payment settles/)).toBeNull();
    await saveDrawer(user, change, "Save the payment");
    expect(lastOf(dispatched, "editPayment")).toMatchObject({
      payment: { amount: "99.00", writeOff: "1.00", shares: settled },
    });

    // Without it, the money goes as far as it did.
    change = await changePayment(user, "01/15/2027");
    await user.clear(change.getByLabelText("Written off"));
    await waitFor(() =>
      expect(change.getByLabelText("Amount set against Invoice INV-2026-0007")).toHaveValue(
        "99.00",
      ),
    );
    await saveDrawer(user, change, "Save the payment");
    expect(lastOf(dispatched, "editPayment")).toMatchObject({
      payment: {
        amount: "99.00",
        writeOff: "",
        shares: [{ item: "txn-doc-november", amount: "99.00", discount: "" }],
      },
    });
  });

  it("keeps what was typed against an item while a difference is written off", async () => {
    const { user, drawer } = await payBakery({ writesOff: true });
    const amount = drawer.getByLabelText("Amount");
    const share = drawer.getByLabelText("Amount set against Invoice INV-2026-0007");
    await user.clear(amount);
    await user.type(amount, "99");
    await waitFor(() => expect(share).toHaveValue("99.00"));
    await user.clear(share);
    await user.type(share, "99.50");
    const save = drawer.getByRole("button", { name: "Record the payment" });
    expect(
      drawer.getByText("What is set against the items is 0.50 more than the payment settles."),
    ).toBeVisible();
    expect(save).toBeDisabled();

    const writeOff = drawer.getByLabelText("Written off");
    await user.type(writeOff, "0.50");
    await waitFor(() => expect(save).toBeEnabled());
    expect(share).toHaveValue("99.50");

    // What cannot be written off is said to be wrong, and how.
    await user.clear(writeOff);
    await user.type(writeOff, "half");
    expect(writeOff).toBeInvalid();
    expect(writeOff).toHaveAccessibleDescription("This cannot be read as an amount.");
    expect(save).toBeDisabled();
    await user.clear(writeOff);
    await user.type(writeOff, "-0.50");
    expect(writeOff).toBeInvalid();
    expect(writeOff).toHaveAccessibleDescription("What is written off cannot be below nought.");
    expect(save).toBeDisabled();
    // Once, under its field: not over the items as well, nor counted in what they come to.
    await waitFor(() => expect(drawer.queryByText(/more than the payment settles/)).toBeNull());
    expect(drawer.getAllByText("What is written off cannot be below nought.")).toHaveLength(1);
    await user.clear(writeOff);
    await user.type(writeOff, "0.50");
    await waitFor(() => expect(save).toBeEnabled());
  });

  it("opens a refund with what was kept back of it, though nothing says where that goes", async () => {
    const { user, dispatched } = await openBusiness({ payments: true, refundCharged: true });
    await user.click(screen.getByRole("link", { name: "Payments" }));
    const change = await changePayment(user, "01/13/2027");
    expect(change.getByLabelText("What it is")).toHaveDisplayValue("A refund to them");
    expect(change.getByLabelText("Amount")).toHaveValue("18.50");
    expect(change.getByLabelText("Amount set against Payment 1042")).toHaveValue("20.00");
    const writeOff = change.getByLabelText("Written off");
    expect(writeOff).toHaveValue("1.50");
    expect(writeOff).toHaveAccessibleDescription(
      "It stays where it was kept. To write off another amount, first choose where write-offs are kept, in the business’s details.",
    );
    await user.type(change.getByLabelText("Description"), "Less the bank's charge");
    await saveDrawer(user, change, "Save the payment");
    expect(lastOf(dispatched, "editPayment")).toMatchObject({
      payment: {
        kind: "refund_to_them",
        amount: "18.50",
        writeOff: "1.50",
        shares: [{ item: "txn-pay-bakery", amount: "20.00", discount: "" }],
      },
    });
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

  it("tells refunds with no number apart, for a credit to be set against", async () => {
    const { engine, user, dispatched } = await openBusiness({ payments: true });
    // Paid back without a credit, so each is money the bakery owes.
    await noNumber(engine, "refund_to_them", "2027-01-02", "15.00");
    await noNumber(engine, "refund_to_them", "2027-01-03", "25.00");
    await noNumber(engine, "refund_to_them", "2027-01-03", "40.00");
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    await user.click(await screen.findByRole("button", { name: "Apply credit" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Apply credit" }));
    const share = (day: string, open: string) =>
      drawer.findByRole("textbox", {
        name: `Amount set against Refund of ${day}`,
        description: `Open ${open}`,
      });
    expect(await share("01/02/2027", "15.00")).toHaveValue("15.00");
    await user.clear(await share("01/03/2027", "25.00"));
    const last = await share("01/03/2027", "40.00");
    await user.clear(last);
    await user.type(last, "35");
    await user.click(drawer.getByRole("button", { name: "Apply the credit" }));
    const { to } = lastOf(dispatched, "allocate") as Extract<Command, { type: "allocate" }>;
    expect(to.map((one) => one.amount)).toEqual(["15.00", "35.00"]);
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

  it("marks what is in another currency, and counts it beside the figures that leave it out", async () => {
    const { user } = await openBusiness({
      payments: true,
      lateInEuros: true,
      paymentsInEuros: true,
    });
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    const open = within(await screen.findByRole("table", { name: "Open items" }));
    // An invoice in euros, partly paid, and the credit left of the payment.
    const invoice = within(open.getByRole("row", { name: /INV-2026-0008/ }));
    expect(invoice.getByText("500.00 EUR")).toBeVisible();
    expect(invoice.getByText("400.00 EUR")).toBeVisible();
    const left = within(open.getByRole("row", { name: /01\/11\/2027/ }));
    expect(left.getByText("(120.00) EUR")).toBeVisible();
    expect(left.getByText("(20.00) EUR")).toBeVisible();
    // Those in dollars, as the figures over the table are, need no more than their figures.
    const home = within(open.getByRole("row", { name: /INV-2027-0001/ }));
    expect(home.getAllByText("850.00")).toHaveLength(2);

    const payments = within(screen.getByRole("table", { name: "Payments received and made" }));
    const paid = within(payments.getByRole("row", { name: /INV-2026-0008/ }));
    expect(paid.getByText("120.00 EUR")).toBeVisible();
    expect(paid.getByRole("link")).toHaveTextContent("INV-2026-0008 (100.00 EUR)");
    expect(paid.getByText("20.00 EUR")).toBeVisible();

    // Nothing in dollars is past due, but the invoice in euros is.
    const overdue = within(tile("Overdue"));
    expect(overdue.getByText("$0.00")).toBeVisible();
    expect(overdue.getByText("1 item in another currency is overdue")).toBeVisible();
    expect(overdue.queryByText("Nothing past due")).toBeNull();
    const credit = within(tile("Their credit on account"));
    expect(credit.getByText("$50.00")).toBeVisible();
    expect(credit.getByText("Waiting, not counting 1 in another currency")).toBeVisible();

    // Each credit is offered in its own currency.
    await user.click(screen.getByRole("button", { name: "Apply credit" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Apply credit" }));
    const from = await drawer.findByLabelText("Credit to apply");
    const choices = within(from).getAllByRole("option");
    expect(choices).toHaveLength(2);
    expect(choices[0]).toHaveTextContent("Payment 1042 of 01/08/2027: 50.00 left");
    expect(choices[1]).toHaveTextContent("Payment of 01/11/2027: 20.00 EUR left");
  });

  it("offers a credit in another currency where there is no other, and applies it", async () => {
    const { user, dispatched } = await openBusiness({ lateInEuros: true, paymentsInEuros: true });
    await user.click(screen.getByRole("link", { name: "Contacts" }));
    await user.click(await screen.findByRole("link", { name: "Harbor Lane Bakery (made up)" }));
    await screen.findByRole("table", { name: "Open items" });
    // An invoice in each currency is past due.
    const overdue = within(tile("Overdue"));
    expect(overdue.getByText("$100.00")).toBeVisible();
    expect(overdue.getByText("On 1 item, not counting 1 in another currency")).toBeVisible();
    const credit = within(tile("Their credit on account"));
    expect(credit.getByText("$0.00")).toBeVisible();
    expect(credit.getByText("1 credit in another currency is waiting")).toBeVisible();
    expect(credit.queryByText("Nothing waiting")).toBeNull();

    await user.click(screen.getByRole("button", { name: "Apply credit" }));
    const drawer = within(await screen.findByRole("dialog", { name: "Apply credit" }));
    const share = await drawer.findByLabelText("Amount set against Invoice INV-2026-0008");
    expect(drawer.getByText("400.00 EUR")).toBeVisible();
    expect(share).toHaveValue("20.00");
    await user.clear(share);
    await user.type(share, "30");
    expect(drawer.getByText("That is 10.00 EUR more than the credit holds.")).toBeVisible();
    await user.clear(share);
    await user.type(share, "20");
    await user.click(drawer.getByRole("button", { name: "Apply the credit" }));
    expect(lastOf(dispatched, "allocate")).toMatchObject({
      from: "txn-pay-abroad",
      to: [{ item: "txn-doc-abroad", amount: "20.00" }],
    });
    expect(
      await within(tile("Their credit on account")).findByText("Nothing waiting"),
    ).toBeVisible();
    expect(screen.queryByRole("button", { name: "Apply credit" })).toBeNull();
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
