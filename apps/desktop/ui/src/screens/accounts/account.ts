// What the account drawer works out for itself: which accounts can be inside which, where one
// stands among those beside it, what words typed elsewhere say of a new one, and which saved
// reports would no longer find an account under another name.

import type { AccountKind, AccountView, CommodityView, ReportNaming } from "../../engine";
import { offeredAccounts } from "./offered";

/** What a new account starts as, until it is told otherwise. */
export interface AccountStart {
  name: string;
  /** The account it goes inside, by id, or nothing for the top level. */
  parent: string;
  kind: AccountKind;
}

const FAMILY: Record<AccountKind, string> = {
  asset: "money",
  liability: "money",
  income: "flow",
  expense: "flow",
  equity: "equity",
};

/** Whether accounts of two types can be one inside the other, as the engine has it. */
export function goTogether(one: AccountKind, other: AccountKind): boolean {
  return FAMILY[one] === FAMILY[other];
}

/** An account with everything inside it, by id. The accounts come parents before children. */
export function withThoseInside(accounts: readonly AccountView[], id: string): ReadonlySet<string> {
  const inside = new Set([id]);
  for (const account of accounts) {
    if (account.parentId !== null && inside.has(account.parentId)) {
      inside.add(account.id);
    }
  }
  return inside;
}

/** The accounts directly inside one, or at the top level for none, in the order they show. */
export function childrenOf(accounts: readonly AccountView[], parent: string): AccountView[] {
  return accounts.filter((account) => (account.parentId ?? "") === parent);
}

/** The account that one added at the end of these stands after, by id, or nothing where it is
 * first: the last of those the lists show, since a closed one could not be seen there. */
export function lastShown(beside: readonly AccountView[]): string {
  return beside.filter((account) => account.listed).at(-1)?.id ?? "";
}

/** What an account stands after among those beside it that the lists show, by id, or nothing
 * where it is first. */
export function standsAfter(account: AccountView, accounts: readonly AccountView[]): string {
  const beside = childrenOf(accounts, account.parentId ?? "");
  return lastShown(
    beside.slice(
      0,
      beside.findIndex((one) => one.id === account.id),
    ),
  );
}

/** How the engine is told what an account holds: a currency by its code, and a security by its
 * id, since two of those can share a code. */
export function heldAs(commodity: CommodityView): string {
  return commodity.kind === "currency" ? commodity.code : commodity.id;
}

/**
 * What a new account of a type goes inside unless told otherwise: the book's own group for that
 * type, where there is just the one, as in a chart with “Expenses” at its head. Nothing stands
 * for the top level.
 */
export function usualParent(kind: AccountKind, accounts: readonly AccountView[]): string {
  const heads = offeredAccounts(accounts, { kinds: [kind], groups: true }).filter(
    (account) => account.depth === 0 && (account.placeholder || account.hasChildren),
  );
  return heads.length === 1 ? (heads[0]?.id ?? "") : "";
}

/**
 * The type a new account probably has, wanted as the other side of an entry in an account of the
 * type given. Money that leaves an asset was spent, and money that comes into one was earned; what
 * a debt is paid off with is an asset, and so is what stands beside income, spending or equity.
 */
export function likelyKind(beside: AccountKind, comesIn: boolean): AccountKind {
  switch (beside) {
    case "asset":
      return comesIn ? "income" : "expense";
    case "liability":
      return comesIn ? "asset" : "expense";
    default:
      return "asset";
  }
}

const namesIn = (typed: string) =>
  typed
    .split(":")
    .map((name) => name.trim())
    .filter((name) => name !== "");

/** The name in words typed where an account was wanted: what follows the last colon. */
export function nameIn(typed: string): string {
  const names = namesIn(typed);
  return names[names.length - 1] ?? "";
}

/**
 * What a new account starts as, from words typed where no account was found. `Expenses:Pets`
 * says what it goes inside too, each name before the last as the pickers read them: by how it
 * begins. Words with no colon are the name alone, and `likely` is the type the money suggests.
 */
export function startFrom(
  typed: string,
  likely: AccountKind,
  accounts: readonly AccountView[],
): AccountStart {
  const above = named(namesIn(typed).slice(0, -1), offeredAccounts(accounts, { groups: true }));
  const name = nameIn(typed);
  return above
    ? { name, parent: above.id, kind: above.kind }
    : { name, parent: usualParent(likely, accounts), kind: likely };
}

/** The account that names typed one inside the other stand for: exactly those before one whose
 * names only begin so, and one nearer the top before one further in. */
function named(typed: readonly string[], accounts: readonly AccountView[]): AccountView | null {
  if (typed.length === 0) {
    return null;
  }
  const wanted = typed.map((name) => name.toLowerCase());
  let found: { account: AccountView; exact: boolean } | null = null;
  for (const account of accounts) {
    const names = account.path.toLowerCase().split(":").slice(-wanted.length);
    if (
      names.length < wanted.length ||
      !wanted.every((name, index) => names[index]?.startsWith(name))
    ) {
      continue;
    }
    const exact = wanted.every((name, index) => names[index] === name);
    if (
      found === null ||
      (exact && !found.exact) ||
      (exact === found.exact && account.depth < found.account.depth)
    ) {
      found = { account, exact };
    }
  }
  return found?.account ?? null;
}

/**
 * The saved reports that find an account by its name and would no longer do so once its path is
 * `after`. `paths` are the account's own as it is, and those of the accounts inside it.
 */
export function reportsLosing(
  reports: readonly ReportNaming[],
  paths: readonly string[],
  before: string,
  after: string,
): ReportNaming[] {
  const renamed = paths.map((path) => `${after}${path.slice(before.length)}`.toLowerCase());
  return reports.filter((report) =>
    report.terms.some(
      ({ text, whole }) =>
        !renamed.some((path) =>
          whole ? path === text || path.endsWith(`:${text}`) : path.includes(text),
        ),
    ),
  );
}
