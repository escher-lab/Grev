// The one rule for which accounts a field or a list offers.

import { describe, expect, it } from "vitest";
import type { AccountView } from "../../engine";
import { ACCOUNTS } from "../../test/fakeEngine";
import { MONEY_KINDS, offeredAccounts, type Wanted } from "./offered";

/** The chart, with its cash account closed. */
const accounts = ACCOUNTS.accounts.map(
  (account): AccountView => (account.name === "Cash" ? { ...account, hidden: true } : account),
);
const offered = (wanted?: Wanted) => offeredAccounts(accounts, wanted).map(({ path }) => path);

describe("offeredAccounts", () => {
  it("offers what is open and takes entries, in the chart's order", () => {
    expect(offered()).toEqual([
      "Assets:Checking",
      "Assets:Euro account",
      "Liabilities:Credit card",
      "Expenses:Groceries",
      "Expenses:Dining out",
    ]);
  });

  it("offers accounts that only group others where they are wanted too", () => {
    expect(offered({ groups: true, kinds: ["liability"] })).toEqual([
      "Liabilities",
      "Liabilities:Credit card",
    ]);
  });

  it("keeps to the types and the currency asked for", () => {
    expect(offered({ kinds: MONEY_KINDS })).toEqual([
      "Assets:Checking",
      "Assets:Euro account",
      "Liabilities:Credit card",
    ]);
    expect(offered({ kinds: MONEY_KINDS, commodity: "eur" })).toEqual(["Assets:Euro account"]);
  });

  it("keeps what is chosen already, closed or not, by its id or its path", () => {
    expect(offered({ kinds: ["expense"], chosen: ["Assets:Cash"] })).toEqual([
      "Assets:Cash",
      "Expenses:Groceries",
      "Expenses:Dining out",
    ]);
    const byId = accounts.map((account) => ({ ...account, id: `id of ${account.name}` }));
    for (const chosen of ["id of Cash", "Assets:Cash"]) {
      expect(offeredAccounts(byId, { chosen: [chosen] }).map(({ name }) => name)).toContain("Cash");
    }
  });
});
