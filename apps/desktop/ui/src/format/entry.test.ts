import { describe, expect, it } from "vitest";
import {
  addDays,
  canonical,
  dateLayout,
  dayOf,
  evaluateFigure,
  formatDate,
  parseDate,
  toMinor,
  tooLarge,
} from "./entry";

describe("figures", () => {
  it("reads numbers in the reader's own marks", () => {
    expect(evaluateFigure("54.2", 2, "en-US")).toBe("54.20");
    expect(evaluateFigure("1,234.56", 2, "en-US")).toBe("1234.56");
    expect(evaluateFigure("1.234,56", 2, "de-DE")).toBe("1234.56");
    expect(evaluateFigure("1 234,56", 2, "fr-FR")).toBe("1234.56");
    expect(evaluateFigure("1 234,56", 2, "fr-FR")).toBe("1234.56");
    expect(evaluateFigure(".5", 2, "en-US")).toBe("0.50");
    expect(evaluateFigure("1200", 0, "ja-JP")).toBe("1200");
  });

  it("works sums exactly", () => {
    expect(evaluateFigure("12.50+3.20", 2, "en-US")).toBe("15.70");
    expect(evaluateFigure("0.1+0.2", 2, "en-US")).toBe("0.30");
    expect(evaluateFigure("(100-20)/4", 2, "en-US")).toBe("20.00");
    expect(evaluateFigure("3*19.99", 2, "en-US")).toBe("59.97");
    expect(evaluateFigure("-5+2", 2, "en-US")).toBe("-3.00");
    expect(evaluateFigure("12,50+3,20", 2, "de-DE")).toBe("15.70");
  });

  it("rounds a division half away from zero", () => {
    expect(evaluateFigure("100/3", 2, "en-US")).toBe("33.33");
    expect(evaluateFigure("2/3", 2, "en-US")).toBe("0.67");
    expect(evaluateFigure("-2/3", 2, "en-US")).toBe("-0.67");
    expect(evaluateFigure("0.125", 2, "en-US")).toBe("0.13");
  });

  it("refuses what it cannot read", () => {
    for (const text of ["", "abc", "1/0", "(1+2", "1++", "5$", "1..2", "*3"]) {
      expect(evaluateFigure(text, 2, "en-US"), text).toBeNull();
    }
  });

  it("converts canonical text to and from whole units without losing a digit", () => {
    expect(toMinor("54.20", 2)).toBe(5420n);
    expect(toMinor("-0.05", 2)).toBe(-5n);
    expect(toMinor("92233720368547758.07", 2)).toBe(9223372036854775807n);
    expect(toMinor("1.005", 2)).toBeNull();
    expect(toMinor("abc", 2)).toBeNull();
    expect(canonical(5420n, 2)).toBe("54.20");
    expect(canonical(-5n, 2)).toBe("-0.05");
    expect(canonical(1200n, 0)).toBe("1200");
  });
});

describe("figures too large to keep", () => {
  it("are those past the last the engine can, at the places of their currency", () => {
    expect(tooLarge("92233720368547758.07", 2)).toBe(false);
    expect(tooLarge("92233720368547758.08", 2)).toBe(true);
    expect(tooLarge("-92233720368547758.07", 2)).toBe(false);
    expect(tooLarge("-92233720368547758.08", 2)).toBe(true);
    expect(tooLarge("92233720368547759", 2)).toBe(true);
    expect(tooLarge("92233720368547759", 0)).toBe(false);
    expect(tooLarge("", 2)).toBe(false);
  });
});

describe("dates", () => {
  it("learns each locale's order", () => {
    expect(dateLayout("en-US").order).toEqual(["month", "day", "year"]);
    expect(dateLayout("en-GB").order).toEqual(["day", "month", "year"]);
    expect(dateLayout("sv-SE").order).toEqual(["year", "month", "day"]);
  });

  it("shows a date the reader's way", () => {
    expect(formatDate("2026-11-07", "en-US")).toBe("11/07/2026");
    expect(formatDate("2026-11-07", "en-GB")).toBe("07/11/2026");
  });

  it("reads a whole date, in the locale's order or as ISO", () => {
    expect(parseDate("11/17/2026", "en-US", "2026-01-01")).toBe("2026-11-17");
    expect(parseDate("17/11/2026", "en-GB", "2026-01-01")).toBe("2026-11-17");
    expect(parseDate("17.11.26", "de-DE", "2026-01-01")).toBe("2026-11-17");
    expect(parseDate("2026-11-17", "en-GB", "2020-01-01")).toBe("2026-11-17");
  });

  it("fills what was left off from the date it is replacing", () => {
    expect(parseDate("17", "en-GB", "2026-03-05")).toBe("2026-03-17");
    expect(parseDate("17/11", "en-GB", "2025-03-05")).toBe("2025-11-17");
    expect(parseDate("11/17", "en-US", "2025-03-05")).toBe("2025-11-17");
  });

  it("refuses a day that does not exist", () => {
    expect(parseDate("31/02/2026", "en-GB", "2026-01-01")).toBeNull();
    expect(parseDate("tomorrow", "en-GB", "2026-01-01")).toBeNull();
  });

  it("steps by days across months and years", () => {
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
    expect(addDays("2026-03-01", -1)).toBe("2026-02-28");
  });

  it("gives the day a moment was where the reader is", () => {
    // Tests are in New York: five hours behind UTC in winter, and four in summer.
    expect(dayOf("2026-12-23T00:08:53.6526314Z")).toBe("2026-12-22");
    expect(dayOf("2026-12-23T04:59:59Z")).toBe("2026-12-22");
    expect(dayOf("2026-12-23T05:00:00Z")).toBe("2026-12-23");
    expect(dayOf("2026-07-01T03:59:59Z")).toBe("2026-06-30");
    expect(dayOf("2027-01-01T01:00:00Z")).toBe("2026-12-31");
  });
});
