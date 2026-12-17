// What the inbox's list says a line would be. It is shown in full, so a payment of many items
// names the first and how many more there are; and it wraps only where it reads well.

import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { AccountRef, PaymentProposal, Proposal } from "../../engine";
import { createI18n, type Translate } from "../../i18n";
import { USD } from "../../test/fakeEngine";
import { Destination } from "./proposal";

const i18n = createI18n();
const t: Translate = (id, values) => i18n._(id, values);

const account = (path: string): AccountRef => ({
  id: `acc-${path}`,
  path,
  kind: "asset",
  commodity: USD,
});

/** The bakery's payment of invoices with the numbers given. */
const payment = (numbers: string[], kind: PaymentProposal["kind"] = "received"): Proposal => ({
  type: "payment",
  contact: "contact-bakery",
  contactName: "Harbor Lane Bakery (made up)",
  kind,
  account: account("Assets:Accounts receivable"),
  items: numbers.map((number) => ({
    transaction: `txn-${number}`,
    invoice: number === "" ? null : `doc-${number}`,
    kind: number === "" ? "payment" : "invoice",
    number,
    date: "2027-01-05",
    amount: "45.00",
    discount: "",
  })),
  onAccount: "0.00",
  confidence: 70,
});

function shown(proposal: Proposal): HTMLElement {
  return render(<Destination proposal={proposal} t={t} locale="en-US" />).container;
}

/** The words that are never broken over two lines. */
const keptWhole = (words: HTMLElement) =>
  [...words.querySelectorAll(".number-whole")].map((kept) => kept.textContent);

describe("where a line would go", () => {
  it("names every invoice a payment settles, up to three", () => {
    const three = shown(payment(["INV-2027-0012", "INV-2027-0013", "INV-2027-0014"]));
    expect(three).toHaveTextContent(
      /^Payment from Harbor Lane Bakery \(made up\) for INV-2027-0012, INV-2027-0013, and INV-2027-0014$/,
    );
    expect(keptWhole(three)).toEqual(["INV-2027-0012", "INV-2027-0013", "INV-2027-0014"]);
  });

  it("names the first of more than three, and says how many more there are", () => {
    const numbers = Array.from({ length: 12 }, (_, at) => `INV-2027-${1001 + at}`);
    expect(shown(payment(numbers))).toHaveTextContent(
      /^Payment from Harbor Lane Bakery \(made up\) for INV-2027-1001, INV-2027-1002, and 10 more$/,
    );
    // Never one more, which its own number would say in as few words.
    expect(shown(payment(numbers.slice(0, 4)))).toHaveTextContent(
      /for INV-2027-1001, INV-2027-1002, and 2 more$/,
    );
  });

  it("keeps the day of a payment with no number whole, and that of a transaction", () => {
    const refund = shown(payment([""], "refund_to_them"));
    expect(refund).toHaveTextContent(
      /^Refund to Harbor Lane Bakery \(made up\) for the payment of 01\/05\/2027$/,
    );
    expect(keptWhole(refund)).toEqual(["01/05/2027"]);
    const match = shown({
      type: "match",
      transactionId: "t2",
      date: "2026-11-14",
      description: "Weekly shop",
      confidence: 92,
    });
    expect(match).toHaveTextContent(/^Is “Weekly shop”, 11\/14\/2026$/);
    expect(keptWhole(match)).toEqual(["11/14/2026"]);
  });

  it("lets an account's path break after its colons, and nowhere in a name", () => {
    const path = "Expenses:Household:Repairs and maintenance";
    const filed = shown({
      type: "account",
      account: account(path),
      source: "learned",
      confidence: 62,
      rule: null,
      examples: 3,
    });
    expect(filed.innerHTML).toBe("Expenses:<wbr>Household:<wbr>Repairs and maintenance");
    const transfer = shown({
      type: "transfer",
      account: account("Assets:Savings"),
      lineId: "l9",
      date: "2026-12-15",
      confidence: 95,
    });
    expect(transfer.innerHTML).toBe("Transfer with Assets:<wbr>Savings");
  });
});
