// How a register's two figure columns are named and shown for each kind of account.
//
// The columns are always debit then credit, as in GnuCash, so a GnuCash user's habits
// carry over. Their names follow the kind of account, so a person reads money in and out
// of a bank account, payments and charges on a card, income and refunds on a salary.

import type { AccountKind } from "../../engine";
import type { MessageId } from "../../i18n";

export const COLUMN_NAMES: Record<AccountKind, { debit: MessageId; credit: MessageId }> = {
  asset: { debit: "register.debit.asset", credit: "register.credit.asset" },
  liability: { debit: "register.debit.liability", credit: "register.credit.liability" },
  equity: { debit: "register.debit.equity", credit: "register.credit.equity" },
  income: { debit: "register.debit.income", credit: "register.credit.income" },
  expense: { debit: "register.debit.expense", credit: "register.credit.expense" },
};

/**
 * Whether the account holds or owes money, so that its credits are money going out. Those
 * are shown in the negative colour, as the design system shows outflows; the column's
 * name says the same in words. The figures stay unsigned, because the column already
 * gives the direction. In other accounts both columns are plain ink.
 */
export function holdsMoney(kind: AccountKind): boolean {
  return kind === "asset" || kind === "liability";
}

/** Whether a number is longer than a cheque's, as a document's is: INV-2027-0012. */
export function isLongNumber(number: string | null | undefined): boolean {
  return (number?.length ?? 0) > (/^\d+$/.test(number ?? "") ? 5 : 4);
}
