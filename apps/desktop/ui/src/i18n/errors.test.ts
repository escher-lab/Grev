// Failures in words, where the engine's particulars need putting together: what an e-invoice
// still needs, each field in words and listed as a sentence lists things.

import { describe, expect, it } from "vitest";
import { EngineError } from "../engine";
import { createI18n, describeError, type Translate } from ".";

const i18n = createI18n();
const t: Translate = (id, values) => i18n._(id, values);

const failure = (code: string, details: Record<string, string>) =>
  new EngineError({ code, message: code, details });

describe("failures in words", () => {
  it("name an account that is not there as it was typed, but never by its id", () => {
    const told = (reference: string) =>
      describeError(t, failure("account.not_found", { reference }));
    expect(told("Expenses:Pets")).toBe("There is no account called Expenses:Pets.");
    expect(told("01a2a8e1-d277-778d-b880-101fee649391")).toBe(
      "That account is no longer in the book.",
    );
  });

  it("name a security or a currency that is not there by its code, but never by its id", () => {
    const told = (code: string) => describeError(t, failure("commodity.not_found", { code }));
    expect(told("ACME")).toBe("There is no ACME in this book.");
    expect(told("01a2a8e1-d277-778d-b880-101fee649391")).toBe(
      "That security or currency is no longer in the book.",
    );
  });

  it("list what an e-invoice still needs, each field in words", () => {
    const fields = "buyer_postcode,buyer_reference,buyer_endpoint";
    expect(describeError(t, failure("einvoice.missing", { format: "xrechnung", fields }))).toBe(
      "To be sent as XRechnung, it still needs the contact’s postcode, the reference the " +
        "contact asks for (such as a Leitweg-ID), and the contact’s e-invoice address (or " +
        "their email address).",
    );
  });

  it("name the tax codes that lack a reason, and the line that lacks a code", () => {
    expect(
      describeError(
        t,
        failure("einvoice.missing", { format: "factur_x", fields: "tax_reason:DE-RC" }),
      ),
    ).toBe("To be sent as Factur-X, it still needs a reason for exemption in tax code DE-RC.");
    expect(
      describeError(
        t,
        failure("einvoice.missing", {
          format: "factur_x",
          fields: "tax_reason:DE-RC DE-EU,line_tax:3",
        }),
      ),
    ).toBe(
      "To be sent as Factur-X, it still needs a reason for exemption in tax codes DE-RC and " +
        "DE-EU and a tax code on line 3.",
    );
  });

  it("say that a currency with three decimal places does not fit an e-invoice", () => {
    expect(
      describeError(
        t,
        failure("einvoice.missing", {
          format: "factur_x",
          kind: "invoice",
          fields: "two_decimal_currency",
          kept: "",
        }),
      ),
    ).toBe("To be sent as Factur-X, it still needs a currency with at most two decimal places.");
  });

  it("say that an issued document keeps what it went out without", () => {
    expect(
      describeError(
        t,
        failure("einvoice.missing", {
          format: "factur_x",
          kind: "invoice",
          fields: "",
          kept: "seller_identifier",
        }),
      ),
    ).toBe(
      "This invoice was issued without your VAT number or company registration, which " +
        "Factur-X needs, and it keeps the details it was issued with. Add what is missing, " +
        "then cancel it and issue a new one.",
    );
    expect(
      describeError(
        t,
        failure("einvoice.missing", {
          format: "xrechnung",
          kind: "credit_note",
          fields: "tax_reason:DE-EX",
          kept: "buyer_reference,buyer_endpoint",
        }),
      ),
    ).toBe(
      "This credit note was issued without the reference the contact asks for (such as a " +
        "Leitweg-ID) and the contact’s e-invoice address (or their email address), which " +
        "XRechnung needs, and it keeps the details it was issued with. Add what is missing, " +
        "and credit notes issued after that can be sent this way. It also needs a reason " +
        "for exemption in tax code DE-EX.",
    );
  });

  it("say why a tax code cannot go on an e-invoice", () => {
    expect(
      describeError(t, failure("einvoice.tax_code", { code: "ZZ-SALES", why: "category" })),
    ).toBe(
      "Tax code ZZ-SALES cannot go on an e-invoice: it has no e-invoice category. Give it one " +
        "in the tax code.",
    );
  });

  it("say which documents share a number, and how to name one", () => {
    expect(
      describeError(
        t,
        failure("invoice.ambiguous", {
          reference: "000001",
          documents: "invoice 000001, bill 000001",
          example: "bill 000001",
        }),
      ),
    ).toBe(
      "More than one document is numbered 000001: invoice 000001, bill 000001. Say which, " +
        "such as “bill 000001”.",
    );
  });

  it("name what more would be set against than is open: a payment by its day, with no number", () => {
    const told = (kind: string, number: string) =>
      describeError(
        t,
        failure("payment.exceeds", { kind, number, date: "2027-01-11", open: "20.00" }),
      );
    expect(told("invoice", "INV-2027-0001")).toBe(
      "More would be set against INV-2027-0001 than the 20.00 still open on it.",
    );
    expect(told("payment", "1042")).toBe(
      "More would be set against payment 1042 than the 20.00 still open on it.",
    );
    expect(told("payment", "")).toBe(
      "More would be set against the payment of 01/11/2027 than the 20.00 still open on it.",
    );
    expect(told("other", "")).toContain("against the entry of 01/11/2027 than");
  });

  it("say why an account that holds what is owed cannot be replaced", () => {
    const told = (role: string) =>
      describeError(
        t,
        failure("business.account_in_use", { role, account: "Assets:Accounts Receivable" }),
      );
    expect(told("receivable")).toBe(
      "Assets:Accounts Receivable already holds what customers owe, so another account cannot " +
        "take its place. It can be renamed instead.",
    );
    expect(told("payable")).toContain("already holds what is owed to suppliers");
  });

  it("say what uses an account that cannot be deleted, closed or made a group", () => {
    const told = (code: string) =>
      describeError(
        t,
        failure(code, { account: "Assets:Checking", rules: "2", transactions: "38", budgets: "0" }),
      );
    expect(told("account.in_use")).toBe(
      "Assets:Checking cannot be deleted, because it is used by 38 transactions and 2 rules. It " +
        "can be closed instead.",
    );
    expect(told("account.in_use_closing")).toContain(
      "cannot be closed yet, because it is still needed by 38 transactions and 2 rules.",
    );
    expect(told("account.in_use_group")).toContain("cannot only group others");
  });

  it("say what an account still holds, and why one cannot open with a balance", () => {
    expect(
      describeError(
        t,
        failure("account.not_empty", {
          account: "Assets:Checking",
          balance: "1500.00",
          commodity: "USD",
        }),
      ),
    ).toBe(
      "Assets:Checking still stands at 1,500.00 USD. Bring that to nought first, then close it.",
    );
    const opening = (why: string) =>
      describeError(t, failure("account.opening", { account: "Wages", why }));
    expect(opening("group")).toBe(
      "Wages cannot open with a balance: it only groups other accounts.",
    );
    expect(opening("kind")).toContain("income and expenses begin at nought.");
    expect(opening("security")).toContain("its shares come in as a trade.");
  });

  it("say what to do about a tax Grev cannot work out", () => {
    expect(describeError(t, failure("tax.fixed_amount", { code: "RECYCLING" }))).toBe(
      "Tax code RECYCLING charges a fixed amount, or takes a percentage off, as GnuCash’s tax " +
        "tables can. Grev cannot work that out on a new document: choose another code for the " +
        "line, and add the amount as a line of its own.",
    );
  });

  it("say what keeps Grev from closing for a new version", () => {
    const told = (what: string) => describeError(t, failure("update.busy", { with: what }));
    const then = "so Grev cannot close yet. Wait until that is done, then try again.";
    expect(told("making")).toBe(`A book or a copy of one is being made, ${then}`);
    expect(told("moving")).toBe(`The book is being moved, ${then}`);
    expect(told("taking_out")).toBe(`Everything is being taken out of the book, ${then}`);
    expect(told("checking")).toBe(`The book is being checked, ${then}`);
  });

  it("say that an installer did not start, in Windows’ own words", () => {
    const why = "Access is denied. (os error 5)";
    expect(describeError(t, failure("update.not_started", { why }))).toBe(
      `The installer did not start, so you still have the version you had. Windows says: ${why}`,
    );
  });
});
