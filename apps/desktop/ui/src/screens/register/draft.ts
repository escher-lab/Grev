// A transaction being written or changed in the register, and turning it into a command.
//
// A transaction with two splits, one in this register's account and one elsewhere, is
// edited on one line, as GnuCash's basic ledger does: the figure is this account's, and the
// other account takes the opposite. Anything else is edited split by split.

import type { AccountView, Command, NewSplit, TransactionView } from "../../engine";
import { formatAmount } from "../../format/amount";
import { canonical, evaluateFigure } from "../../format/entry";

export interface DraftSplit {
  /** Stable while the editor is open, for React. */
  key: string;
  /** The split's id, for a split that already exists. */
  id?: string;
  accountId: string | null;
  /** What is in the account field, which may not yet name an account. */
  accountText: string;
  memo: string;
  /** What was typed in the debit and credit columns. */
  debit: string;
  credit: string;
}

export interface Draft {
  /** The transaction being changed, or undefined for a new one. */
  transactionId?: string;
  /**
   * The code of the currency a new transaction balances in. A change keeps the
   * transaction's own, so it is left out of edits.
   */
  currency?: string;
  /** `YYYY-MM-DD`. */
  date: string;
  number: string;
  description: string;
  /** Whether every split is shown. When not, there are exactly two: this account's first. */
  expanded: boolean;
  splits: DraftSplit[];
}

/** Why a draft cannot be saved yet, and where. */
export type Problem =
  | { kind: "amount"; split: string }
  | { kind: "account"; split: string }
  | { kind: "unbalanced"; by: string }
  | { kind: "nothing" };

let counter = 0;
export const newKey = () => `split-${++counter}`;

function blankSplit(): DraftSplit {
  return { key: newKey(), accountId: null, accountText: "", memo: "", debit: "", credit: "" };
}

/** A new transaction for this account's register, dated `date`. */
export function emptyDraft(account: AccountView, date: string): Draft {
  return {
    // A new line balances in the account's own currency, so its figure is taken as typed.
    ...(account.commodity.kind === "currency" ? { currency: account.commodity.code } : {}),
    date,
    number: "",
    description: "",
    expanded: false,
    splits: [{ ...blankSplit(), accountId: account.id, accountText: account.path }, blankSplit()],
  };
}

/** A figure as it shows in an entry field: the reader's own marks, without a sign. */
function entryText(quantity: string, view: TransactionView["splits"][number], locale: string) {
  return formatAmount(quantity, view.commodity, { locale }).magnitude;
}

/**
 * A stored transaction as a draft, seen from `accountId`'s register. With `asNew`, the
 * draft is a fresh transaction copied from it, as autocomplete makes: new splits, no id,
 * and today's date kept.
 */
export function draftFromView(
  view: TransactionView,
  accountId: string,
  locale: string,
  asNew?: { date: string },
): Draft {
  const splits: DraftSplit[] = view.splits.map((split) => {
    const negative = split.quantity.startsWith("-");
    const figure = entryText(split.quantity, split, locale);
    const zero = /^-?0*\.?0*$/.test(split.quantity);
    return {
      key: newKey(),
      ...(asNew ? {} : { id: split.id }),
      accountId: split.accountId,
      accountText: split.accountPath,
      memo: split.memo,
      debit: !zero && !negative ? figure : "",
      credit: !zero && negative ? figure : "",
    };
  });

  const here = view.splits.filter((split) => split.accountId === accountId).length;
  const collapsible = view.simple && view.splits.length === 2 && here === 1;
  if (collapsible) {
    const ownIndex = view.splits.findIndex((split) => split.accountId === accountId);
    const own = splits[ownIndex];
    const other = splits[1 - ownIndex];
    if (own && other) {
      splits.splice(0, splits.length, own, other);
    }
  }

  return {
    ...(asNew ? { currency: view.currency.code } : { transactionId: view.id }),
    date: asNew?.date ?? view.date,
    number: asNew ? "" : (view.number ?? ""),
    description: view.description,
    expanded: !collapsible,
    splits,
  };
}

/** Opens every split for editing. A collapsed draft's other split shows its figure. */
export function expand(draft: Draft): Draft {
  if (draft.expanded) {
    return draft;
  }
  const [own, other] = draft.splits;
  if (!own || !other) {
    return { ...draft, expanded: true };
  }
  return {
    ...draft,
    expanded: true,
    splits: [own, { ...other, debit: own.credit, credit: own.debit }],
  };
}

/**
 * A split's figure in whole units, debits positive: its debit less its credit. Null when
 * either cannot be read; zero when both are empty.
 */
export function splitMinor(split: DraftSplit, scale: number, locale: string): bigint | null {
  const read = (text: string) => {
    if (text.trim() === "") {
      return 0n;
    }
    const figure = evaluateFigure(text, scale, locale);
    if (figure === null) {
      return null;
    }
    const [whole = "0", fraction = ""] = figure.replace("-", "").split(".");
    const magnitude = BigInt(`${whole}${fraction}`);
    return figure.startsWith("-") ? -magnitude : magnitude;
  };
  const debit = read(split.debit);
  const credit = read(split.credit);
  return debit === null || credit === null ? null : debit - credit;
}

/** How far an expanded draft is out of balance, in whole units; null if a figure is unreadable. */
export function imbalance(draft: Draft, scale: number, locale: string): bigint | null {
  if (!draft.expanded) {
    return 0n;
  }
  let total = 0n;
  for (const split of draft.splits) {
    const minor = splitMinor(split, scale, locale);
    if (minor === null) {
      return null;
    }
    total += minor;
  }
  return total;
}

/** Whether a split row in the expanded editor has been left empty, and so is ignored. */
export function isBlank(split: DraftSplit): boolean {
  return (
    split.accountId === null &&
    split.accountText.trim() === "" &&
    split.memo.trim() === "" &&
    split.debit.trim() === "" &&
    split.credit.trim() === ""
  );
}

/** The command that saves a draft, or what stops it being saved. */
export function toCommand(
  draft: Draft,
  options: { scale: number; locale: string; confirmReconciled?: boolean },
): { command: Command } | { problem: Problem } {
  const { scale, locale } = options;
  const splits: NewSplit[] = [];

  if (!draft.expanded) {
    const [own, other] = draft.splits;
    if (!own || !other) {
      return { problem: { kind: "nothing" } };
    }
    const minor = splitMinor(own, scale, locale);
    if (minor === null) {
      return { problem: { kind: "amount", split: own.key } };
    }
    if (other.accountId === null) {
      // A new line with nothing in it is not a transaction yet.
      if (minor === 0n && !draft.transactionId && draft.description.trim() === "") {
        return { problem: { kind: "nothing" } };
      }
      return { problem: { kind: "account", split: other.key } };
    }
    if (own.accountId === null) {
      return { problem: { kind: "account", split: own.key } };
    }
    splits.push(
      {
        ...(own.id ? { id: own.id } : {}),
        account: own.accountId,
        quantity: canonical(minor, scale),
      },
      {
        ...(other.id ? { id: other.id } : {}),
        account: other.accountId,
        quantity: canonical(-minor, scale),
      },
    );
  } else {
    let total = 0n;
    for (const split of draft.splits) {
      if (isBlank(split)) {
        continue;
      }
      const minor = splitMinor(split, scale, locale);
      if (minor === null) {
        return { problem: { kind: "amount", split: split.key } };
      }
      if (split.accountId === null) {
        return { problem: { kind: "account", split: split.key } };
      }
      total += minor;
      splits.push({
        ...(split.id ? { id: split.id } : {}),
        account: split.accountId,
        quantity: canonical(minor, scale),
        memo: split.memo,
      });
    }
    if (splits.length === 0) {
      return { problem: { kind: "nothing" } };
    }
    if (total !== 0n) {
      return { problem: { kind: "unbalanced", by: canonical(total < 0n ? -total : total, scale) } };
    }
  }

  const description = draft.description.trim();
  if (draft.transactionId) {
    return {
      command: {
        type: "editTransaction",
        id: draft.transactionId,
        date: draft.date,
        description,
        number: draft.number.trim(),
        splits,
        confirmReconciled: options.confirmReconciled ?? false,
      },
    };
  }
  return {
    command: {
      type: "postTransaction",
      date: draft.date,
      description,
      ...(draft.number.trim() ? { number: draft.number.trim() } : {}),
      ...(draft.currency ? { currency: draft.currency } : {}),
      splits,
    },
  };
}

/**
 * The expanded editor always ends with an empty split to type the next one into, as
 * GnuCash's does. This adds one when the last has been filled in.
 */
export function withTrailingBlank(draft: Draft): Draft {
  if (!draft.expanded) {
    return draft;
  }
  const last = draft.splits[draft.splits.length - 1];
  if (last && isBlank(last)) {
    return draft;
  }
  return { ...draft, splits: [...draft.splits, blankSplit()] };
}

/** The account a field's text names exactly, by its full path, ignoring case. */
export function exactAccount(
  accounts: readonly AccountView[],
  typed: string,
): AccountView | undefined {
  const wanted = typed.trim().toLowerCase();
  return wanted === ""
    ? undefined
    : accounts.find((account) => account.path.toLowerCase() === wanted);
}

/**
 * The account to take for text left in an account field: the one it names exactly, or
 * the only one it fits, or the best fit when that is an exact name. Otherwise none, and
 * the person is asked to choose.
 */
export function resolveAccount(
  accounts: readonly AccountView[],
  typed: string,
): AccountView | undefined {
  if (typed.trim() === "") {
    return undefined;
  }
  const exact = exactAccount(accounts, typed);
  if (exact) {
    return exact;
  }
  const [best, next] = matchAccounts(accounts, typed, 2);
  if (best && (!next || best.name.toLowerCase() === typed.trim().toLowerCase())) {
    return best;
  }
  return undefined;
}

/** Takes an account for every split whose field holds text that names one. */
export function settleAccounts(draft: Draft, accounts: readonly AccountView[]): Draft {
  let changed = false;
  const splits = draft.splits.map((split) => {
    if (split.accountId !== null || split.accountText.trim() === "") {
      return split;
    }
    const found = resolveAccount(accounts, split.accountText);
    if (!found) {
      return split;
    }
    changed = true;
    return { ...split, accountId: found.id, accountText: found.path };
  });
  return changed ? { ...draft, splits } : draft;
}

/**
 * The accounts that fit what has been typed, best first. A path typed with colons
 * matches each of its parts against the start of each part of a path, as GnuCash's
 * account fields do: `ex:gr` finds Expenses:Groceries.
 */
export function matchAccounts(
  accounts: readonly AccountView[],
  typed: string,
  limit = 8,
): AccountView[] {
  const wanted = typed.trim().toLowerCase();
  if (wanted === "") {
    return accounts.slice(0, limit);
  }
  const wantedParts = wanted.split(":");
  const scored: { account: AccountView; score: number }[] = [];
  for (const account of accounts) {
    const path = account.path.toLowerCase();
    const name = account.name.toLowerCase();
    let score = 0;
    if (path === wanted || name === wanted) {
      score = 4;
    } else if (wantedParts.length > 1) {
      const parts = path.split(":");
      const fits =
        wantedParts.length <= parts.length &&
        wantedParts.every((part, index) => (parts[index] ?? "").startsWith(part));
      score = fits ? 3 : 0;
    } else if (name.startsWith(wanted)) {
      score = 3;
    } else if (path.split(":").some((part) => part.startsWith(wanted))) {
      score = 2;
    } else if (path.includes(wanted)) {
      score = 1;
    }
    if (score > 0) {
      scored.push({ account, score });
    }
  }
  scored.sort((a, b) => b.score - a.score || a.account.path.localeCompare(b.account.path));
  return scored.slice(0, limit).map((entry) => entry.account);
}
