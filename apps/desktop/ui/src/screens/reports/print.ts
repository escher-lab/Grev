// A report as a file shows it: the screen's own words, its figures as the screen writes them
// for the reader's locale, and each figure as the book keeps it, for a spreadsheet to hold as
// a number. The engine makes the file from this, so the file says what the screen said.

import type {
  CommodityView,
  Paper,
  PrintedCell,
  PrintedColumn,
  PrintedReport,
  PrintedRow,
  PrintedRowStyle,
  ReportRow,
  ReportView,
} from "../../engine";
import { formatAmount } from "../../format/amount";
import { formatDate } from "../../format/entry";
import type { Translate } from "../../i18n";
import { columnHead, datesOf, rangeLabel, rowName } from "./data";
import { reportTitle } from "./ReportsScreen";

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
function notesOf(t: Translate, view: ReportView): string[] {
  const notes = view.notes.leftOut.map((leftOut) =>
    t("report.note.leftOut", { count: leftOut.accounts, code: leftOut.commodity.code }),
  );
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
    const commodity = row.account?.commodity ?? view.currency;
    const other = commodity.id !== view.currency.id;
    let name = rowName(t, view, row);
    if (other) {
      name = `${name} · ${commodity.code}`;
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
  return {
    title: reportTitle(t, view.report),
    lines,
    columns,
    rows,
    notes: notesOf(t, view),
    footer: t("report.print.footer", {
      date: formatDate(day, locale),
      page: "{page}",
      pages: "{pages}",
    }),
    paper: paperFor(locale),
  };
}
