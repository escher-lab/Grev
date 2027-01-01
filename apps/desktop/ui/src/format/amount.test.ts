import { describe, expect, it } from "vitest";
import type { CommodityView } from "../engine";
import { formatAmount, withUnit } from "./amount";
import { currencyName, likelyCurrency } from "./currency";

const commodity = (code: string, scale: number, kind: CommodityView["kind"] = "currency") =>
  ({ id: code, kind, code, name: code, scale }) satisfies CommodityView;

const USD = commodity("USD", 2);
const en = { locale: "en-US" };

describe("formatAmount", () => {
  it("groups thousands and keeps every decimal place", () => {
    expect(formatAmount("2445.80", USD, en).text).toBe("2,445.80");
    expect(formatAmount("0.00", USD, en).text).toBe("0.00");
    expect(formatAmount("1200", commodity("JPY", 0), en).text).toBe("1,200");
    expect(formatAmount("0.125", commodity("KWD", 3), en).text).toBe("0.125");
  });

  it("puts a negative figure in brackets and keeps the bare figure for reading aloud", () => {
    expect(formatAmount("-54.20", USD, en)).toEqual({
      text: "(54.20)",
      negative: true,
      magnitude: "54.20",
    });
    expect(formatAmount("54.20", USD, en).negative).toBe(false);
  });

  it("shows a currency symbol only when asked", () => {
    expect(formatAmount("2445.80", USD, { ...en, withSymbol: true }).text).toBe("$2,445.80");
    expect(formatAmount("-80.00", USD, { ...en, withSymbol: true }).text).toBe("($80.00)");
  });

  it("uses the reader's own marks for thousands and decimals", () => {
    expect(formatAmount("2445.80", commodity("EUR", 2), { locale: "de-DE" }).text).toBe("2.445,80");
  });

  it("formats a figure too large for a JavaScript number without losing a digit", () => {
    // Above 2^53, where a number would silently round.
    expect(formatAmount("90071992547409.93", USD, en).text).toBe("90,071,992,547,409.93");
    expect(formatAmount("92233720368547758.07", USD, en).text).toBe("92,233,720,368,547,758.07");
  });

  it("gives shares and other non-currencies plain figures even when a symbol is asked for", () => {
    const shares = commodity("ACME", 4, "security");
    expect(formatAmount("10.5000", shares, { ...en, withSymbol: true }).text).toBe("10.5000");
  });
});

describe("a figure with its unit", () => {
  it("keeps to one line, and stands alone where there is none", () => {
    expect(withUnit("3.5", "hours")).toBe("3.5\u00a0hours");
    expect(withUnit("40", "")).toBe("40");
  });
});

describe("choosing a currency", () => {
  const choices = [
    { code: "EUR", name: "Euro", scale: 2 },
    { code: "GBP", name: "Pound sterling", scale: 2 },
    { code: "USD", name: "US dollar", scale: 2 },
  ];

  it("suggests the currency of the reader's region", () => {
    expect(likelyCurrency("en-GB", choices)).toBe("GBP");
    expect(likelyCurrency("de-DE", choices)).toBe("EUR");
    expect(likelyCurrency("fr", choices)).toBe("EUR");
    expect(likelyCurrency("en-US", choices)).toBe("USD");
  });

  it("falls back to the dollar, then to whatever is on offer", () => {
    expect(likelyCurrency("ja-JP", choices)).toBe("USD");
    expect(likelyCurrency("not a locale", choices)).toBe("USD");
    expect(likelyCurrency("ja-JP", [{ code: "EUR", name: "Euro", scale: 2 }])).toBe("EUR");
  });

  it("names a currency in the reader's language", () => {
    expect(currencyName("de", { code: "USD", name: "US dollar", scale: 2 })).toBe("US-Dollar");
  });
});
