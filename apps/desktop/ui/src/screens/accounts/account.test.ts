// What the account drawer works out for itself.

import { describe, expect, it } from "vitest";
import type { ReportNaming } from "../../engine";
import { ACCOUNTS } from "../../test/fakeEngine";
import {
  childrenOf,
  goTogether,
  lastShown,
  likelyKind,
  nameIn,
  reportsLosing,
  standsAfter,
  startFrom,
  usualParent,
  withThoseInside,
} from "./account";

const { accounts } = ACCOUNTS;
const find = (path: string) => {
  const found = accounts.find((account) => account.path === path);
  if (!found) {
    throw new Error(`The chart has no ${path}.`);
  }
  return found;
};

describe("where an account can be", () => {
  it("is with its own family of types", () => {
    expect(goTogether("asset", "liability")).toBe(true);
    expect(goTogether("income", "expense")).toBe(true);
    expect(goTogether("equity", "equity")).toBe(true);
    expect(goTogether("asset", "expense")).toBe(false);
    expect(goTogether("equity", "asset")).toBe(false);
  });

  it("is not in itself, or in what is in it", () => {
    expect([...withThoseInside(accounts, "Liabilities")]).toEqual([
      "Liabilities",
      "Liabilities:Credit card",
    ]);
  });

  it("is after one of those beside it, or first", () => {
    expect(childrenOf(accounts, "Expenses").map(({ name }) => name)).toEqual([
      "Groceries",
      "Dining out",
    ]);
    expect(childrenOf(accounts, "").map(({ name }) => name)).toEqual([
      "Assets",
      "Liabilities",
      "Expenses",
    ]);
    expect(standsAfter(find("Expenses:Dining out"), accounts)).toBe("Expenses:Groceries");
    expect(standsAfter(find("Expenses:Groceries"), accounts)).toBe("");
    expect(standsAfter(find("Expenses"), accounts)).toBe("Liabilities");
  });

  it("is named after one that the lists show, not one that is closed", () => {
    const closed = { ...find("Expenses:Dining out"), hidden: true, listed: false };
    const pets = {
      ...find("Expenses:Dining out"),
      id: "Pets",
      path: "Expenses:Pets",
      name: "Pets",
    };
    const chart = accounts
      .map((account) => (account.id === closed.id ? closed : account))
      .concat(pets);
    expect(standsAfter(pets, chart)).toBe("Expenses:Groceries");
    expect(lastShown([...childrenOf(accounts, "Expenses"), closed])).toBe("Expenses:Dining out");
    expect(lastShown([closed])).toBe("");
  });

  it("is usually the one group of its type at the top of the chart", () => {
    expect(usualParent("expense", accounts)).toBe("Expenses");
    // There is none for this type, and with two there would be no telling which.
    expect(usualParent("income", accounts)).toBe("");
    const second = { ...find("Expenses"), id: "Work", path: "Work", name: "Work" };
    expect(usualParent("expense", [...accounts, second])).toBe("");
  });
});

describe("a new account wanted elsewhere", () => {
  it("probably has the type that the money suggests", () => {
    expect(likelyKind("asset", false)).toBe("expense");
    expect(likelyKind("asset", true)).toBe("income");
    expect(likelyKind("liability", false)).toBe("expense");
    expect(likelyKind("liability", true)).toBe("asset");
    expect(likelyKind("expense", true)).toBe("asset");
  });

  it("takes its name from what follows the last colon", () => {
    expect(nameIn("  Pets ")).toBe("Pets");
    expect(nameIn("Expenses:Pets:Vet")).toBe("Vet");
    expect(nameIn("Expenses:")).toBe("Expenses");
    expect(nameIn(" : ")).toBe("");
  });

  it("goes inside what was typed before its name, by how that begins", () => {
    expect(startFrom("ex:Pets", "asset", accounts)).toEqual({
      name: "Pets",
      parent: "Expenses",
      kind: "expense",
    });
    // One named exactly so comes before one that only begins so.
    const also = [...accounts, { ...find("Expenses"), id: "Ex", path: "Ex", name: "Ex" }];
    expect(startFrom("ex:Pets", "asset", also).parent).toBe("Ex");
  });

  it("goes with the likely type's own group where nothing says otherwise", () => {
    expect(startFrom("Pets", "expense", accounts)).toEqual({
      name: "Pets",
      parent: "Expenses",
      kind: "expense",
    });
    expect(startFrom("Holidays:Pets", "income", accounts)).toEqual({
      name: "Pets",
      parent: "",
      kind: "income",
    });
  });
});

describe("saved reports that find an account by its name", () => {
  const report = (name: string, text: string, whole: boolean): ReportNaming => ({
    id: name,
    name,
    terms: [{ text, whole }],
  });
  const losing = (reports: ReportNaming[], after: string) =>
    reportsLosing(
      reports,
      ["Expenses", "Expenses:Groceries", "Expenses:Dining out"],
      "Expenses",
      after,
    ).map(({ name }) => name);

  it("lose it when nothing under the new name fits any more", () => {
    const reports = [
      report("Spending", "expenses", true),
      report("Food", "expenses:groceries", false),
      report("Eating out", "dining", false),
    ];
    expect(losing(reports, "Outgoings")).toEqual(["Spending", "Food"]);
    expect(losing(reports, "Home:Expenses")).toEqual([]);
    // A whole name must be one still, not only be found in one.
    expect(losing(reports, "Expenses 2027")).toEqual(["Spending", "Food"]);
  });
});
