// A register's rows as a file shows them: every row the filter keeps, not only those on
// screen, with the register's own columns and words, dates and figures written the reader's
// way, and each kept as the book keeps it for a spreadsheet.

import type {
  Engine,
  FileFormat,
  PrintedColumn,
  PrintedReport,
  PrintedRow,
  RegisterQuery,
  RegisterRow,
  RegisterView,
} from "../../engine";
import { EngineError } from "../../engine";
import { formatAmount } from "../../format/amount";
import { formatDate } from "../../format/entry";
import type { Translate } from "../../i18n";
import { figureCell, paperFor, text } from "../reports/print";
import { COLUMN_NAMES, holdsMoney } from "./kinds";

/** The most rows a PDF holds, as the engine counts them. */
export const MOST_PRINTED_ROWS = 5_000;

/** How many rows are asked for at a time, the most the engine gives in one answer. */
const BATCH = 1_000;

function otherSide(t: Translate, row: RegisterRow): string {
  switch (row.other.type) {
    case "account":
      return row.other.path;
    case "split":
      return t("register.other.split", { count: row.other.count });
    case "none":
      return t("register.other.none");
  }
}

/** An account's path below the register's own: Fresh for Expenses:Food:Fresh. */
function ownName(path: string, root: string): string {
  return path.startsWith(`${root}:`) ? path.slice(root.length + 1) : path;
}

/**
 * Every row a register's filter keeps, as a file of `format` shows them, made on `day`. A
 * PDF is refused before any row is asked for when it would hold more than it can.
 */
export async function printedRegister(
  engine: Engine,
  t: Translate,
  locale: string,
  query: Omit<RegisterQuery, "offset" | "limit">,
  view: RegisterView,
  format: FileFormat,
  day: string,
): Promise<PrintedReport> {
  if (format === "pdf" && view.matchCount > MOST_PRINTED_ROWS) {
    throw new EngineError({
      code: "report.too_long_to_print",
      message: "too many rows for a PDF",
      details: { rows: String(view.matchCount), most: String(MOST_PRINTED_ROWS) },
    });
  }
  const rows: RegisterRow[] = [];
  for (let offset = 0; offset < view.matchCount; offset += BATCH) {
    const page = await engine.register({ ...query, offset, limit: BATCH });
    rows.push(...page.rows);
  }

  const account = view.account;
  const sub = view.subaccounts;
  const names = COLUMN_NAMES[account.kind];
  const money = holdsMoney(account.kind);
  const columns: PrintedColumn[] = [
    { head: t("register.column.date"), group: null, kind: "text" },
    { head: t("register.column.number"), group: null, kind: "text" },
    { head: t("register.column.description"), group: null, kind: "text" },
    ...(sub ? [{ head: t("register.column.own"), group: null, kind: "text" } as const] : []),
    { head: t("register.column.account"), group: null, kind: "text" },
    { head: t("register.column.status"), group: null, kind: "text" },
    { head: t(names.debit), group: null, kind: "figure" },
    { head: t(names.credit), group: null, kind: "figure" },
    { head: t("register.column.balance"), group: null, kind: "figure" },
  ];

  const printed = rows.map((row): PrintedRow => {
    const commodity = row.commodity ?? account.commodity;
    const unit = row.commodity ? row.commodity.code : null;
    const shown = formatAmount(row.amount, commodity, { locale });
    const zero = /^-?0*\.?0*$/.test(row.amount);
    const magnitude = row.amount.replace(/^-/, "");
    const description = row.memo ? `${row.description} · ${row.memo}` : row.description;
    return {
      style: "plain",
      depth: 0,
      account: null,
      cells: [
        { ...text(formatDate(row.date, locale)), date: row.date },
        text(row.number ?? ""),
        text(description),
        ...(sub ? [text(row.account ? ownName(row.account.path, account.path) : "")] : []),
        text(otherSide(t, row)),
        text(
          row.state === "reconciled"
            ? t("register.state.reconciled")
            : row.state === "cleared"
              ? t("register.state.cleared")
              : "",
        ),
        !zero && !shown.negative
          ? { ...figureCell(magnitude, commodity, locale, unit), negative: false }
          : text(""),
        !zero && shown.negative
          ? { ...figureCell(magnitude, commodity, locale, unit), negative: money }
          : text(""),
        figureCell(row.balance, account.commodity, locale, null),
      ],
    };
  });

  const lines = [
    sub
      ? t("register.sub.title", { account: account.path })
      : t("register.subtitle", { path: account.path, commodity: account.commodity.code }),
  ];
  if (query.filter.trim() !== "") {
    lines.push(t("report.print.filter", { filter: query.filter.trim() }));
  }
  if (view.with.length > 0) {
    lines.push(t("register.with", { accounts: view.with.map((other) => other.path).join(", ") }));
  }
  return {
    title: account.name,
    lines,
    columns,
    rows: printed,
    notes:
      view.ignored.length > 0 ? [t("register.ignored", { terms: view.ignored.join(", ") })] : [],
    footer: t("report.print.footer", {
      date: formatDate(day, locale),
      page: "{page}",
      pages: "{pages}",
    }),
    paper: paperFor(locale),
  };
}
