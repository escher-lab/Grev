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
});
