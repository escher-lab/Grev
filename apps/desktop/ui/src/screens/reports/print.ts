// A report as a file shows it: the screen's own words, its figures as the screen writes them
// for the reader's locale, and each figure as the book keeps it, for a spreadsheet to hold as
// a number. The engine makes the file from this, so the file says what the screen said.

import type {
  CommodityView,
  ExploreLine,
  ExploreView,
  Paper,
  PrintedCell,
  PrintedColumn,
  PrintedReport,
  PrintedRow,
  PrintedRowStyle,
  ReconciliationReportView,
  ReportRow,
  ReportView,
} from "../../engine";
import { formatAmount } from "../../format/amount";
import { convertedOf, dayOf, formatDate } from "../../format/entry";
import type { Translate } from "../../i18n";
import { columnHead, datesOf, rangeLabel, rowName } from "./data";
import { counts, dimensionWords, keyWords } from "./explore";
import { reportTitle } from "./ReportsScreen";
import { movementWords, summaryLines } from "./reconciliation";

/** The countries that set their papers on US Letter. Everywhere else uses A4. */
const LETTER = new Set(["US", "CA", "MX", "PH", "CL", "CO", "VE", "PR", "GT", "CR", "PA", "DO"]);

/** The paper a PDF is set on, by the reader's country. */
export function paperFor(locale: string): Paper {
  try {
    const region = new Intl.Locale(locale).maximize().region;
    return region !== undefined && LETTER.has(region) ? "us_letter" : "a4";
  } catch {
    return "a4";
  }
}

/** A name for a file, free of what file systems forbid, with its dates as YYYY-MM-DD. */
export function fileName(title: string, from: string | null, to: string): string {
  const dates = from === null || from === to ? to : `${from} – ${to}`;
  return `${title} ${dates}`
    .replace(/[<>:"/\\|?*]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

export function text(words: string): PrintedCell {
  return { text: words, negative: false, amount: null, date: null };
}

/** A figure as the screen writes it, and as the book keeps it. */
export function figureCell(
  amount: string,
  commodity: CommodityView,
  locale: string,
  unit: string | null,
): PrintedCell {
  const shown = formatAmount(amount, commodity, { locale });
  return {
    text: shown.text,
    negative: shown.negative,
    amount: { value: amount, places: commodity.scale, unit },
    date: null,
  };
}

function styleOf(row: ReportRow): PrintedRowStyle {
  switch (row.kind) {
    case "section":
      return "section";
    case "total":
      return "total";
    case "line":
      return "line";
    case "check":
      return "check";
    default:
      return row.hasChildren ? "group" : "plain";
  }
}

/** Whether a figure that must be nought is, in words. The notes say why one differs. */
function checkCell(t: Translate, view: ReportView, figure: string, locale: string): PrintedCell {
  if (/^-?0*\.?0*$/.test(figure)) {
    return text(t("report.check.balanced"));
  }
  const amount = formatAmount(figure, view.currency, { locale }).magnitude;
  if (view.notes.leftOut.length > 0) {
    return text(t("report.print.differs", { amount }));
  }
  return { ...text(t("report.check.out", { amount })), negative: true };
}

/** What the reader should know about the figures, as the screen's notes say it. */
function notesOf(t: Translate, view: ReportView, locale: string): string[] {
  const notes: string[] = [];
  if (view.notes.converted.length > 0) {
    notes.push(
      t(view.measure === "balance" ? "report.note.converted.balance" : "report.note.converted", {
        ...convertedOf(view.notes.converted, locale),
        currency: view.currency.code,
      }),
    );
  }
  for (const leftOut of view.notes.leftOut) {
    notes.push(
      leftOut.on === null
        ? t("report.note.leftOut", { count: leftOut.accounts, code: leftOut.commodity.code })
        : t("report.note.noRate", {
            count: leftOut.accounts,
            code: leftOut.commodity.code,
            date: formatDate(leftOut.on, locale),
          }),
    );
  }
  if (view.notes.closingLeftOut) {
    notes.push(t("report.note.closing"));
  }
  if (view.notes.cashLinesLeftOut) {
    notes.push(t("report.note.cashLines"));
  }
  if (view.cash.length > 0) {
    notes.push(t("report.cash", { accounts: view.cash.map((account) => account.path).join(", ") }));
  }
  if (view.notes.ignored.length > 0) {
    notes.push(t("register.ignored", { terms: view.notes.ignored.join(", ") }));
  }
  return notes;
}

/** A statement as a file shows it, made on `day`. Every row is in it, folded or not. */
export function printedStatement(
  t: Translate,
  view: ReportView,
  locale: string,
  day: string,
  name?: string,
): PrintedReport {
  const lines = [datesOf(t, view, locale)];
  if (view.budget) {
    lines.push(view.budget.name);
  }
  if (view.filter.trim() !== "") {
    lines.push(t("report.print.filter", { filter: view.filter.trim() }));
  }
  const columns: PrintedColumn[] = [
    { head: t("report.column.account"), group: null, kind: "text" },
    ...view.columns.map(
      (column): PrintedColumn => ({
        head: columnHead(t, view, column, locale),
        group: view.layout === "budget" ? rangeLabel(t, column.from, column.to, locale) : null,
        kind: "figure",
      }),
    ),
  ];
  const rows = view.rows.map((row): PrintedRow => {
    const holds = row.account?.commodity ?? view.currency;
    // An account converted into the report's currency shows it; one left out, its own.
    const commodity = row.converted ? view.currency : holds;
    const other = commodity.id !== view.currency.id;
    let name = rowName(t, view, row);
    if (holds.id !== view.currency.id && name !== holds.code) {
      name = `${name} · ${holds.code}`;
    }
    if (row.leftOut > 0) {
      name = `${name} (${t("report.row.leftOut", { count: row.leftOut })})`;
    }
    const cells: PrintedCell[] = [text(name)];
    for (let column = 0; column < view.columns.length; column++) {
      const figure = row.figures[column] ?? null;
      if (figure === null) {
        cells.push(text(""));
      } else if (row.kind === "check") {
        cells.push(checkCell(t, view, figure, locale));
      } else {
        cells.push(figureCell(figure, commodity, locale, other ? commodity.code : null));
      }
    }
    return {
      style: styleOf(row),
      depth: row.depth,
      account: row.account?.path ?? null,
      cells,
    };
  });
  if (name !== undefined) {
    lines.unshift(reportTitle(t, view.report));
  }
  return {
    title: name ?? reportTitle(t, view.report),
    lines,
    columns,
    rows,
    notes: notesOf(t, view, locale),
    footer: t("report.print.footer", {
      date: formatDate(day, locale),
      page: "{page}",
      pages: "{pages}",
    }),
    paper: paperFor(locale),
  };
}

/** The account a line of an exploration is about, if one of its groups is an account. */
function accountOf(line: ExploreLine): string | null {
  for (const key of line.keys) {
    if (key.value.type === "account") {
      return key.value.account.path;
    }
  }
  return null;
}

/** What an exploration should say beside its figures, as the screen's notes say it. */
function exploreNotes(t: Translate, view: ExploreView, locale: string): string[] {
  const notes: string[] = [];
  if (view.notes.converted.length > 0) {
    notes.push(
      t("explore.note.converted", {
        ...convertedOf(view.notes.converted, locale),
        currency: view.currency.code,
      }),
    );
  }
  for (const leftOut of view.notes.leftOut) {
    notes.push(
      leftOut.on === null
        ? t("explore.note.leftOut", {
            count: leftOut.entries,
            code: leftOut.commodity.code,
            currency: view.currency.code,
          })
        : t("explore.note.noRate", {
            count: leftOut.entries,
            code: leftOut.commodity.code,
            date: formatDate(leftOut.on, locale),
          }),
    );
  }
  if (view.notes.closingLeftOut > 0) {
    notes.push(t("explore.note.closing"));
  }
  if (view.notes.rowsTogether > 0) {
    notes.push(t("explore.note.rowsTogether", { count: view.notes.rowsTogether }));
  }
  if (view.notes.columnsTogether > 0) {
    notes.push(t("explore.note.columnsTogether", { count: view.notes.columnsTogether }));
  }
  if (view.notes.ignored.length > 0) {
    notes.push(t("register.ignored", { terms: view.notes.ignored.join(", ") }));
  }
  return notes;
}

/**
 * An exploration as a file shows it, made on `day`: a column for each grouping of its rows,
 * one for each of its columns, and the total. Counts are whole numbers, money as the book keeps it.
 */
export function printedExploration(
  t: Translate,
  view: ExploreView,
  locale: string,
  day: string,
  title: string,
): PrintedReport {
  const lines = [
    rangeLabel(t, view.from, view.to, locale),
    t("explore.print.measure", {
      measure: t(`explore.measure.${view.measure}` as never),
      accounts:
        view.accounts.length === 0
          ? t("explore.accounts.all")
          : view.accounts.map((account) => account.path).join(", "),
      currency: view.currency.code,
    }),
  ];
  if (view.filter.trim() !== "") {
    lines.push(t("report.print.filter", { filter: view.filter.trim() }));
  }
  const count = counts(view);
  const number: CommodityView = { ...view.currency, scale: 0 };
  const figure = (value: string | null): PrintedCell => {
    if (value === null) {
      return text("");
    }
    if (count) {
      return {
        text: new Intl.NumberFormat(locale).format(Number(value)),
        negative: false,
        amount: { value, places: number.scale, unit: null },
        date: null,
      };
    }
    return figureCell(value, view.currency, locale, null);
  };
  const columns: PrintedColumn[] = [
    ...view.rows.map(
      (row): PrintedColumn => ({ head: dimensionWords(t, row), group: null, kind: "text" }),
    ),
    ...view.heads.map(
      (head): PrintedColumn => ({
        head: keyWords(t, view, head, locale),
        group: null,
        kind: "figure",
      }),
    ),
    {
      head:
        view.heads.length > 0
          ? t("report.column.total")
          : t(`explore.measure.${view.measure}` as never),
      group: null,
      kind: "figure",
    },
  ];
  const rows: PrintedRow[] = view.lines.map((line) => ({
    style: "plain",
    depth: 0,
    account: accountOf(line),
    cells: [
      ...line.keys.map((key) => text(keyWords(t, view, key, locale))),
      ...line.figures.map(figure),
    ],
  }));
  rows.push({
    style: "total",
    depth: 0,
    account: null,
    cells: [
      text(t("report.column.total")),
      ...view.rows.slice(1).map(() => text("")),
      ...view.totals.map(figure),
    ],
  });
  return {
    title,
    lines,
    columns,
    rows,
    notes: exploreNotes(t, view, locale),
    footer: t("report.print.footer", {
      date: formatDate(day, locale),
      page: "{page}",
      pages: "{pages}",
    }),
    paper: paperFor(locale),
  };
}

/**
 * A reconciliation as a file shows it, made on `day`: how the statement's balance comes to the
 * book's, then the lines the statement covered and those not yet on it.
 */
export function printedReconciliation(
  t: Translate,
  view: ReconciliationReportView,
  locale: string,
  day: string,
): PrintedReport {
  const account = view.account;
  const report = view.report;
  const commodity = account?.commodity;
  if (!account || !report || !commodity) {
    throw new Error("Only a reconciliation that exists is printed.");
  }
  const date = formatDate(report.statementDate, locale);
  const columns: PrintedColumn[] = [
    { head: t("register.column.date"), group: null, kind: "text" },
    { head: t("register.column.description"), group: null, kind: "text" },
    { head: t("reconciliation.amount"), group: null, kind: "figure" },
  ];
  const row = (
    style: PrintedRowStyle,
    when: string,
    words: string,
    figure: string | null,
  ): PrintedRow => ({
    style,
    depth: 0,
    account: null,
    // A section's heading is its first cell, which the page sets across the table.
    cells: [
      text(style === "section" ? words : when),
      text(style === "section" ? "" : words),
      figure === null ? text("") : figureCell(figure, commodity, locale, null),
    ],
  });
  const rows: PrintedRow[] = [row("section", "", t("reconciliation.summary"), null)];
  for (const line of summaryLines(t, report, account.kind, locale)) {
    rows.push(row(line.balance ? "total" : "plain", "", line.words, line.figure));
  }
  const agrees = /^-?0*\.?0*$/.test(report.difference);
  rows.push({
    style: "check",
    depth: 0,
    account: null,
    cells: [
      text(""),
      text(t("reconciliation.tile.check")),
      agrees
        ? text(t("reconciliation.agree"))
        : {
            ...text(
              t("reconciliation.differ", {
                amount: formatAmount(report.difference, commodity, { locale }).magnitude,
              }),
            ),
            negative: true,
          },
    ],
  });
  const listed = (title: string, lines: typeof report.covered, later: boolean) => {
    rows.push(row("section", "", title, null));
    for (const line of lines) {
      const reached =
        later && line.reconciledOn
          ? ` (${t("reconciliation.reachedOn", { date: formatDate(line.reconciledOn, locale) })})`
          : "";
      rows.push(
        row("plain", formatDate(line.date, locale), `${line.description}${reached}`, line.amount),
      );
    }
  };
  listed(t("reconciliation.covered", { count: report.covered.length }), report.covered, false);
  listed(t("reconciliation.outstanding", { date }), report.outstanding, true);
  const { added, takenOff } = movementWords(t, account.kind);
  const notes = [t("reconciliation.print.amounts", { added, takenOff })];
  if (report.changed) {
    notes.unshift(t("reconciliation.changed"));
  }
  notes.push(
    t("reconciliation.finished", {
      who: report.finishedBy,
      when: formatDate(dayOf(report.finishedAt), locale),
    }),
  );
  return {
    title: t("reconciliation.file", { account: account.path }),
    lines: [t("reconciliation.line", { account: account.path, date })],
    columns,
    rows,
    notes,
    footer: t("report.print.footer", {
      date: formatDate(day, locale),
      page: "{page}",
      pages: "{pages}",
    }),
    paper: paperFor(locale),
  };
}
