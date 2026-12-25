// Which accounts to list, given what the reader has chosen to see.
//
// The engine sends the chart already in display order: parents before their children,
// each with its depth. Everything here works on that flat list.

import type { AccountKind, AccountView } from "../../engine";

export const ACCOUNT_KINDS: readonly AccountKind[] = [
  "asset",
  "liability",
  "equity",
  "income",
  "expense",
];

export interface TreeFilter {
  /** Show accounts of this kind only. */
  kind?: AccountKind | undefined;
  /** Show accounts whose name, path or number contains this, and the groups above them. */
  query?: string | undefined;
  /** The groups the reader has folded away. Ignored while searching. */
  collapsed: ReadonlySet<string>;
}

/**
 * The accounts a list shows: those that are open, and those closed that its figures would not
 * add up without, which is for the engine to say. With `closed`, every one.
 */
export function listedAccounts(
  accounts: readonly AccountView[],
  closed: boolean,
): readonly AccountView[] {
  return closed ? accounts : accounts.filter((account) => account.listed);
}

export function visibleAccounts(
  accounts: readonly AccountView[],
  filter: TreeFilter,
): AccountView[] {
  const ofKind = filter.kind
    ? accounts.filter((account) => account.kind === filter.kind)
    : accounts;

  const query = filter.query?.trim().toLowerCase();
  if (query) {
    // A match is shown with every group above it, so the reader can see where it sits.
    const byId = new Map(ofKind.map((account) => [account.id, account]));
    const keep = new Set<string>();
    for (const account of ofKind) {
      if (!matches(account, query)) {
        continue;
      }
      let current: AccountView | undefined = account;
      while (current && !keep.has(current.id)) {
        keep.add(current.id);
        current = current.parentId === null ? undefined : byId.get(current.parentId);
      }
    }
    return ofKind.filter((account) => keep.has(account.id));
  }

  // Everything deeper than a folded group is hidden, until the list climbs back out.
  const shown: AccountView[] = [];
  let foldedAt: number | null = null;
  for (const account of ofKind) {
    if (foldedAt !== null) {
      if (account.depth > foldedAt) {
        continue;
      }
      foldedAt = null;
    }
    shown.push(account);
    if (filter.collapsed.has(account.id)) {
      foldedAt = account.depth;
    }
  }
  return shown;
}

/** How many of these a search finds by their own name, path or number. */
export function countMatches(accounts: readonly AccountView[], query: string): number {
  const wanted = query.trim().toLowerCase();
  return accounts.filter((account) => matches(account, wanted)).length;
}

function matches(account: AccountView, query: string): boolean {
  return (
    account.path.toLowerCase().includes(query) ||
    (account.code?.toLowerCase().includes(query) ?? false)
  );
}

/** How many accounts of each kind can be posted to. Groups are not counted. */
export function countByKind(accounts: readonly AccountView[]): Record<AccountKind, number> {
  const counts: Record<AccountKind, number> = {
    asset: 0,
    liability: 0,
    equity: 0,
    income: 0,
    expense: 0,
  };
  for (const account of accounts) {
    if (!account.placeholder) {
      counts[account.kind] += 1;
    }
  }
  return counts;
}

/** What the address bar says about this screen: the kind chosen, the search typed, and whether
 * closed accounts are shown too. */
export interface AccountsSearch {
  kind?: AccountKind;
  q?: string;
  closed?: 1;
}

/** Reads the screen's choices out of the address, ignoring anything it does not expect. */
export function readAccountsSearch(search: Record<string, unknown>): AccountsSearch {
  const result: AccountsSearch = {};
  if (
    typeof search.kind === "string" &&
    (ACCOUNT_KINDS as readonly string[]).includes(search.kind)
  ) {
    result.kind = search.kind as AccountKind;
  }
  if (typeof search.q === "string" && search.q !== "") {
    result.q = search.q;
  }
  if (search.closed === 1 || search.closed === "1" || search.closed === true) {
    result.closed = 1;
  }
  return result;
}
