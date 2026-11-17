import { describe, expect, it } from "vitest";
import { ACCOUNTS } from "../../test/fakeEngine";
import { countByKind, readAccountsSearch, visibleAccounts } from "./tree";

const all = ACCOUNTS.accounts;
const none: ReadonlySet<string> = new Set();
const paths = (accounts: { path: string }[]) => accounts.map((account) => account.path);

describe("visibleAccounts", () => {
  it("lists every account when nothing is chosen", () => {
    expect(visibleAccounts(all, { collapsed: none })).toEqual(all);
  });

  it("lists one kind when that kind is chosen", () => {
    expect(paths(visibleAccounts(all, { kind: "liability", collapsed: none }))).toEqual([
      "Liabilities",
      "Liabilities:Credit card",
    ]);
  });

  it("hides everything under a folded group and nothing else", () => {
    const folded = visibleAccounts(all, { collapsed: new Set(["Assets"]) });
    expect(paths(folded)).toEqual([
      "Assets",
      "Liabilities",
      "Liabilities:Credit card",
      "Expenses",
      "Expenses:Groceries",
      "Expenses:Dining out",
    ]);
  });

  it("shows each match with the group above it, whatever its case", () => {
    expect(paths(visibleAccounts(all, { query: "GROC", collapsed: none }))).toEqual([
      "Expenses",
      "Expenses:Groceries",
    ]);
  });

  it("finds an account by its number", () => {
    expect(paths(visibleAccounts(all, { query: "1010", collapsed: none }))).toEqual([
      "Assets",
      "Assets:Checking",
    ]);
  });

  it("ignores folding while searching, so a match is never hidden", () => {
    const found = visibleAccounts(all, { query: "cash", collapsed: new Set(["Assets"]) });
    expect(paths(found)).toEqual(["Assets", "Assets:Cash"]);
  });

  it("searches within the chosen kind only", () => {
    expect(visibleAccounts(all, { kind: "asset", query: "groceries", collapsed: none })).toEqual(
      [],
    );
  });
});

describe("countByKind", () => {
  it("counts the accounts that can be posted to, not the groups", () => {
    expect(countByKind(all)).toEqual({ asset: 3, liability: 1, equity: 0, income: 0, expense: 2 });
  });
});

describe("readAccountsSearch", () => {
  it("keeps what the screen understands and drops the rest", () => {
    expect(readAccountsSearch({ kind: "asset", q: "cash", page: 4 })).toEqual({
      kind: "asset",
      q: "cash",
    });
    expect(readAccountsSearch({ kind: "bank", q: "" })).toEqual({});
    expect(readAccountsSearch({ kind: 7, q: ["x"] })).toEqual({});
  });
});
