// What a reconciliation report's address says, and how its figures are put into words, for
// the screen and for its files alike.

import type { AccountKind, ReconciliationReport } from "../../engine";
import { formatDate } from "../../format/entry";
import type { Translate } from "../../i18n";

export interface ReconciliationSearch {
  /** The account, by id. */
  account?: string;
  /** Which of its reconciliations, by id. */
  reconciliation?: string;
}

export function readReconciliationSearch(search: Record<string, unknown>): ReconciliationSearch {
  const text = (value: unknown) => (typeof value === "string" && value !== "" ? value : undefined);
  const account = text(search.account);
  const reconciliation = text(search.reconciliation);
  return {
    ...(account ? { account } : {}),
    ...(reconciliation ? { reconciliation } : {}),
  };
}

/** What adds to an account's balance and what takes off it, in its statement's words. */
export function movementWords(
  t: Translate,
  kind: AccountKind,
): { added: string; takenOff: string } {
  const which = kind === "asset" || kind === "liability" ? kind : "other";
  return {
    added: t(`reconciliation.added.${which}` as never),
    takenOff: t(`reconciliation.takenOff.${which}` as never),
  };
}

/** How the statement's balance comes to the book's, line by line: words, figure, and whether it is a balance. */
export function summaryLines(
  t: Translate,
  report: ReconciliationReport,
  kind: AccountKind,
  locale: string,
): { words: string; figure: string; balance: boolean }[] {
  const date = formatDate(report.statementDate, locale);
  const { added, takenOff } = movementWords(t, kind);
  const lines = [
    { words: t("reconciliation.before"), figure: report.opening, balance: false },
    {
      words: t("reconciliation.onStatement", { what: added }),
      figure: report.added,
      balance: false,
    },
    {
      words: t("reconciliation.onStatement", { what: takenOff }),
      figure: report.takenOff,
      balance: false,
    },
    {
      words: t("reconciliation.statementBalance", { date }),
      figure: report.closing,
      balance: true,
    },
    {
      words: t("reconciliation.notYet", { what: added }),
      figure: report.outstandingAdded,
      balance: false,
    },
    {
      words: t("reconciliation.notYet", { what: takenOff }),
      figure: report.outstandingTakenOff,
      balance: false,
    },
  ];
  if (!/^-?0*\.?0*$/.test(report.bookedLater)) {
    lines.push({
      words: t("reconciliation.bookedLater"),
      figure: report.bookedLater,
      balance: false,
    });
  }
  lines.push({
    words: t("reconciliation.bookBalance", { date }),
    figure: report.bookBalance,
    balance: true,
  });
  return lines;
}

export const agrees = (report: ReconciliationReport): boolean =>
  /^-?0*\.?0*$/.test(report.difference);
