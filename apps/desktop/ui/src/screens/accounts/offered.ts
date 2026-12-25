// Which accounts a field or a list offers to choose from: one rule for every screen, so that a
// closed account is offered nowhere.

import type { AccountKind, AccountView } from "../../engine";

/** What narrows the accounts offered. */
export interface Wanted {
  /** Only accounts of these types. */
  kinds?: readonly AccountKind[] | undefined;
  /** Only accounts holding this currency or security, by its id. */
  commodity?: string | undefined;
  /** Accounts that only group others too. */
  groups?: boolean;
  /**
   * What is chosen already, by id or path. It is offered whatever it is, a closed account too: it
   * stays until something else is chosen, and a list without it would show another in its place.
   */
  chosen?: readonly string[];
}

/** The accounts to offer: those that are open and fit, and what is chosen already. */
export function offeredAccounts(
  accounts: readonly AccountView[],
  wanted: Wanted = {},
): AccountView[] {
  const { kinds, commodity, groups = false, chosen = [] } = wanted;
  return accounts.filter(
    (account) =>
      chosen.includes(account.id) ||
      chosen.includes(account.path) ||
      (!account.hidden &&
        (groups || !account.placeholder) &&
        (kinds === undefined || kinds.includes(account.kind)) &&
        (commodity === undefined || account.commodity.id === commodity)),
  );
}

/** The types an account that holds or owes money can be. */
export const MONEY_KINDS: readonly AccountKind[] = ["asset", "liability"];
