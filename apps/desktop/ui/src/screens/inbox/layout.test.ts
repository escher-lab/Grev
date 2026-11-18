import { describe, expect, it } from "vitest";
import type { CsvLayoutView } from "../../engine";
import { assignRole, fromRoles, reshapes, rolesOf, toBase64, withRole } from "./layout";

const layout: CsvLayoutView = {
  version: 1,
  encoding: "",
  delimiter: ",",
  skip: 0,
  header: true,
  date: 0,
  dateOrder: "ymd",
  amount: { type: "signed", column: 2 },
  decimal: "point",
  negate: false,
  payee: [1],
  memo: [],
  number: null,
  reference: null,
  balance: 3,
};

describe("a CSV layout, column by column", () => {
  it("gives each column its role", () => {
    expect(rolesOf(layout, 5)).toEqual(["date", "payee", "amount", "balance", "ignore"]);
  });

  it("moves a role only one column can hold", () => {
    const moved = withRole(layout, 5, 4, "date");
    expect(moved.date).toBe(4);
    expect(rolesOf(moved, 5)[0]).toBe("ignore");
  });

  it("keeps several columns for the description", () => {
    const both = withRole(layout, 5, 4, "payee");
    expect(both.payee).toEqual([1, 4]);
  });

  it("turns an amount column into money in and out, and back", () => {
    // Money out alone is half a pair: kept as a role, with no amount in the layout yet.
    const out = assignRole(rolesOf(layout, 5), 2, "moneyOut");
    expect(out[2]).toBe("moneyOut");
    expect(fromRoles(layout, out).amount).toEqual({ type: "missing" });
    const both = assignRole(out, 4, "moneyIn");
    expect(fromRoles(layout, both).amount).toEqual({ type: "inOut", moneyIn: 4, moneyOut: 2 });
    const back = assignRole(both, 2, "amount");
    expect(back[4]).toBe("ignore");
    expect(fromRoles(layout, back).amount).toEqual({ type: "signed", column: 2 });
  });

  it("knows which changes read the file into other columns", () => {
    expect(reshapes({ delimiter: ";" })).toBe(true);
    expect(reshapes({ skip: 2 })).toBe(true);
    expect(reshapes({ decimal: "comma" })).toBe(false);
  });

  it("pairs an amount with a column saying which way it went", () => {
    const marked = withRole(layout, 5, 4, "direction");
    expect(marked.amount).toEqual({
      type: "marked",
      column: 2,
      marker: 4,
      out: ["D", "DR", "DB", "Debit", "S", "Soll"],
    });
    expect(fromRoles(marked, rolesOf(marked, 5))).toEqual(marked);
  });

  it("writes bytes as base64", () => {
    expect(toBase64(new TextEncoder().encode("Date,Amount\n"))).toBe("RGF0ZSxBbW91bnQK");
  });
});
