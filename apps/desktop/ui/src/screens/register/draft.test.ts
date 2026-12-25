import { describe, expect, it } from "vitest";
import type { AccountView, CommodityView, TransactionView } from "../../engine";
import {
  type Draft,
  type DraftSplit,
  draftFromView,
  emptyDraft,
  expand,
  imbalance,
  isBlank,
  matchAccounts,
  resolveAccount,
  settleAccounts,
  splitMinor,
  toCommand,
  withTrailingBlank,
} from "./draft";

const USD: CommodityView = {
  id: "usd",
  kind: "currency",
  code: "USD",
  name: "US dollar",
  scale: 2,
};
const en = { scale: 2, locale: "en-US" };

/** A draft's split by position, failing the test plainly if there is none. */
function split(draft: Draft, index: number): DraftSplit {
  const found = draft.splits[index];
  if (!found) {
    throw new Error(`The draft has no split ${index}.`);
  }
  return found;
}

function account(path: string): AccountView {
  const parts = path.split(":");
  return {
    id: path,
    parentId: null,
    name: parts[parts.length - 1] ?? path,
    path,
    code: null,
    kind: "asset",
    commodity: USD,
    placeholder: false,
    hidden: false,
    listed: true,
    depth: parts.length - 1,
    hasChildren: false,
    balance: "0.00",
    total: "0.00",
    worth: null,
  };
}

const checking = account("Assets:Checking");
const accounts = [
  checking,
  account("Assets:Savings"),
  account("Expenses:Groceries"),
  account("Expenses:Dining out"),
  account("Income:Salary"),
];

function view(splits: [string, string][], simple = true): TransactionView {
  return {
    id: "t1",
    date: "2026-11-14",
    number: "101",
    description: "Weekly shop",
    notes: "",
    currency: USD,
    enteredAt: "2026-11-14T10:00:00Z",
    simple,
    documents: [],
    trade: null,
    marked: false,
    held: null,
    contact: null,
    splits: splits.map(([path, quantity], index) => ({
      id: `s${index + 1}`,
      accountId: path,
      accountPath: path,
      commodity: USD,
      quantity,
      value: quantity,
      memo: "",
      action: "",
      state: "unreconciled",
    })),
  };
}

const shop = view([
  ["Expenses:Groceries", "1054.20"],
  ["Assets:Checking", "-1054.20"],
]);

describe("drafts from stored transactions", () => {
  it("puts this account's split first and collapses a two-split transaction", () => {
    const draft = draftFromView(shop, "Assets:Checking", "en-US");
    expect(draft.expanded).toBe(false);
    expect(draft.transactionId).toBe("t1");
    expect(draft.number).toBe("101");
    expect(draft.splits.map((split) => split.accountId)).toEqual([
      "Assets:Checking",
      "Expenses:Groceries",
    ]);
    // Money out of checking reads as a credit, in the reader's own marks.
    expect(draft.splits[0]).toMatchObject({ id: "s2", debit: "", credit: "1,054.20" });
  });

  it("opens every split of anything else", () => {
    const three = view([
      ["Assets:Checking", "-90.00"],
      ["Expenses:Groceries", "70.00"],
      ["Expenses:Dining out", "20.00"],
    ]);
    expect(draftFromView(three, "Assets:Checking", "en-US").expanded).toBe(true);
    const foreign = view(
      [
        ["Assets:Checking", "-108.50"],
        ["Assets:Savings", "100.00"],
      ],
      false,
    );
    expect(draftFromView(foreign, "Assets:Checking", "en-US").expanded).toBe(true);
  });

  it("copies a suggestion as a new transaction on the date being entered", () => {
    const draft = draftFromView(shop, "Assets:Checking", "en-US", { date: "2026-11-20" });
    expect(draft.transactionId).toBeUndefined();
    expect(draft.date).toBe("2026-11-20");
    expect(draft.number).toBe("");
    expect(draft.splits.every((split) => split.id === undefined)).toBe(true);
    expect(draft.splits[1]?.accountId).toBe("Expenses:Groceries");
  });
});

describe("commands from drafts", () => {
  it("saves a one-line edit with the other account taking the opposite", () => {
    const draft = draftFromView(shop, "Assets:Checking", "en-US");
    draft.splits[0] = { ...split(draft, 0), credit: "60" };
    draft.splits[1] = { ...split(draft, 1), accountId: "Expenses:Dining out" };

    const result = toCommand(draft, en);

    expect(result).toEqual({
      command: {
        type: "editTransaction",
        id: "t1",
        date: "2026-11-14",
        description: "Weekly shop",
        number: "101",
        confirmReconciled: false,
        splits: [
          { id: "s2", account: "Assets:Checking", quantity: "-60.00" },
          { id: "s1", account: "Expenses:Dining out", quantity: "60.00" },
        ],
      },
    });
  });

  it("posts a new line, working out a sum typed in a figure", () => {
    const draft = emptyDraft(checking, "2026-11-20");
    draft.description = "Market";
    draft.splits[0] = { ...split(draft, 0), credit: "12.50+3.20" };
    draft.splits[1] = { ...split(draft, 1), accountId: "Expenses:Groceries" };

    expect(toCommand(draft, en)).toEqual({
      command: {
        type: "postTransaction",
        date: "2026-11-20",
        description: "Market",
        currency: "USD",
        splits: [
          { account: "Assets:Checking", quantity: "-15.70" },
          { account: "Expenses:Groceries", quantity: "15.70" },
        ],
      },
    });
  });

  it("says what is missing rather than saving", () => {
    const draft = emptyDraft(checking, "2026-11-20");
    expect(toCommand(draft, en)).toEqual({ problem: { kind: "nothing" } });

    draft.splits[0] = { ...split(draft, 0), credit: "10" };
    expect(toCommand(draft, en)).toEqual({
      problem: { kind: "account", split: split(draft, 1).key },
    });

    draft.splits[0] = { ...split(draft, 0), credit: "ten" };
    expect(toCommand(draft, en)).toEqual({
      problem: { kind: "amount", split: split(draft, 0).key },
    });
  });

  it("will not save expanded splits that do not balance, and says by how much", () => {
    const draft = expand(draftFromView(shop, "Assets:Checking", "en-US"));
    draft.splits[1] = { ...split(draft, 1), debit: "1,050.00" };
    expect(imbalance(draft, 2, "en-US")).toBe(-420n);
    expect(toCommand(draft, en)).toEqual({ problem: { kind: "unbalanced", by: "4.20" } });

    draft.splits.push({
      key: "extra",
      accountId: "Expenses:Dining out",
      accountText: "Expenses:Dining out",
      memo: "Snacks",
      debit: "4.20",
      credit: "",
    });
    const result = toCommand(draft, en);
    expect(
      "command" in result && result.command.type === "editTransaction" && result.command.splits,
    ).toEqual([
      { id: "s2", account: "Assets:Checking", quantity: "-1054.20", memo: "" },
      { id: "s1", account: "Expenses:Groceries", quantity: "1050.00", memo: "" },
      { account: "Expenses:Dining out", quantity: "4.20", memo: "Snacks" },
    ]);
  });

  it("expanding shows the other split's figure on its own side", () => {
    const draft = expand(draftFromView(shop, "Assets:Checking", "en-US"));
    expect(draft.splits[1]).toMatchObject({ debit: "1,054.20", credit: "" });
    expect(imbalance(draft, 2, "en-US")).toBe(0n);
  });

  it("reads a figure as its debit less its credit", () => {
    const split = {
      key: "a",
      accountId: null,
      accountText: "",
      memo: "",
      debit: "10",
      credit: "2.5",
    };
    expect(splitMinor(split, 2, "en-US")).toBe(750n);
    expect(splitMinor({ ...split, debit: "", credit: "" }, 2, "en-US")).toBe(0n);
    expect(splitMinor({ ...split, debit: "x" }, 2, "en-US")).toBeNull();
  });
});

describe("account matching", () => {
  it("finds an account by the start of each part of its path", () => {
    expect(matchAccounts(accounts, "ex:gr").map((match) => match.path)).toEqual([
      "Expenses:Groceries",
    ]);
    expect(matchAccounts(accounts, "e:d").map((match) => match.path)).toEqual([
      "Expenses:Dining out",
    ]);
  });

  it("puts names that start with the text before paths that merely contain it", () => {
    expect(matchAccounts(accounts, "sa").map((match) => match.path)).toEqual([
      "Assets:Savings",
      "Income:Salary",
    ]);
    expect(matchAccounts(accounts, "out").map((match) => match.path)).toEqual([
      "Expenses:Dining out",
    ]);
    expect(matchAccounts(accounts, "zzz")).toEqual([]);
  });

  it("takes text left in a field only when it plainly names one account", () => {
    expect(resolveAccount(accounts, "expenses:groceries")?.path).toBe("Expenses:Groceries");
    expect(resolveAccount(accounts, "groc")?.path).toBe("Expenses:Groceries");
    expect(resolveAccount(accounts, "Salary")?.path).toBe("Income:Salary");
    // Savings and Salary both start with "sa": the person must choose.
    expect(resolveAccount(accounts, "sa")).toBeUndefined();
    expect(resolveAccount(accounts, "")).toBeUndefined();
  });

  it("settles every split whose text names an account, and leaves the rest", () => {
    const draft = emptyDraft(checking, "2026-11-20");
    draft.splits[1] = { ...split(draft, 1), accountText: "dining" };
    const settled = settleAccounts(draft, accounts);
    expect(settled.splits[1]).toMatchObject({
      accountId: "Expenses:Dining out",
      accountText: "Expenses:Dining out",
    });
    // Nothing to settle gives back the same draft, so nothing is redrawn.
    expect(settleAccounts(settled, accounts)).toBe(settled);
  });
});

describe("the expanded editor's empty split", () => {
  it("keeps one empty split at the end to type the next into", () => {
    const draft = withTrailingBlank(expand(draftFromView(shop, "Assets:Checking", "en-US")));
    expect(draft.splits).toHaveLength(3);
    expect(isBlank(split(draft, 2))).toBe(true);
    // One is enough.
    expect(withTrailingBlank(draft)).toBe(draft);
    // A one-line draft has none.
    const line = draftFromView(shop, "Assets:Checking", "en-US");
    expect(withTrailingBlank(line)).toBe(line);
  });
});
