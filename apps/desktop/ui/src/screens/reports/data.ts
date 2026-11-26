// What a report's address can say, the query it makes, and its dates in words.
//
// Everything a report shows by (its dates, columns, comparison, levels, filter) is kept in
// its address, so a report can be reloaded, returned to with Back, and later saved by name.

import type {
  DatePreset,
  Drill,
  ReportColumn,
  ReportQuery,
  ReportRow,
  ReportView,
  TaxLineInput,
} from "../../engine";
import { formatDate } from "../../format/entry";
import type { Translate } from "../../i18n";
import { isMessageId } from "../../i18n/en";

const PRESETS: readonly DatePreset[] = [
  "today",
  "this_month",
  "last_month",
  "this_quarter",
  "last_quarter",
  "this_year",
  "last_year",
  "year_to_date",
  "last_12_months",
];

export interface ReportSearch {
  preset?: DatePreset;
  from?: string;
  to?: string;
  by?: "month" | "quarter" | "year";
  compare?: "previous" | "year";
  depth?: number;
  zero?: 1;
  /** A filter in the register's language. */
  q?: string;
  /** The budget report's budget, by id. */
  budget?: string;
  /** The cash flow's cash accounts, by id, comma between. */
  cash?: string;
  /** The figures as a chart, rather than the table. */
  view?: "chart";
  /** The saved report shown, by id. */
  saved?: string;
  /** For sales tax: the accounts each role counts, by id, comma between. */
  sales?: string;
  purchases?: string;
  tax?: string;
  /** For tax lines: each line's name, and the accounts it adds up by id. */
  lines?: TaxLineInput[];
  /** The currency the figures are in, by code; the book's when left out. */
  currency?: string;
}

/** Tax lines as an address holds them, checked. */
function readLines(value: unknown): TaxLineInput[] | undefined {
  if (!Array.isArray(value)) {
    return undefined;
  }
  const lines = value.flatMap((line): TaxLineInput[] => {
    if (line === null || typeof line !== "object") {
      return [];
    }
    const { name, accounts } = line as Record<string, unknown>;
    if (typeof name !== "string" || !Array.isArray(accounts)) {
      return [];
    }
    return [
      {
        name,
        accounts: accounts.filter((account): account is string => typeof account === "string"),
      },
    ];
  });
  return lines.length > 0 ? lines : undefined;
}

const isDate = (value: unknown): value is string =>
  typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value);

export function readReportSearch(search: Record<string, unknown>): ReportSearch {
  const text = (value: unknown) => (typeof value === "string" && value !== "" ? value : undefined);
  const depth = Number(search.depth);
  const preset = PRESETS.find((known) => known === search.preset);
  const by = (["month", "quarter", "year"] as const).find((known) => known === search.by);
  const compare = (["previous", "year"] as const).find((known) => known === search.compare);
  const q = text(search.q);
  const budget = text(search.budget);
  const cash = text(search.cash);
  const saved = text(search.saved);
  const sales = text(search.sales);
  const purchases = text(search.purchases);
  const tax = text(search.tax);
  const lines = readLines(search.lines);
  const currency = text(search.currency);
  return {
    ...(preset ? { preset } : {}),
    ...(isDate(search.from) ? { from: search.from } : {}),
    ...(isDate(search.to) ? { to: search.to } : {}),
    ...(by ? { by } : {}),
    ...(compare ? { compare } : {}),
    ...(Number.isInteger(depth) && depth > 0 ? { depth } : {}),
    ...(search.zero === 1 || search.zero === "1" || search.zero === true
      ? { zero: 1 as const }
      : {}),
    ...(q ? { q } : {}),
    ...(budget ? { budget } : {}),
    ...(cash ? { cash } : {}),
    ...(search.view === "chart" ? { view: "chart" as const } : {}),
    ...(saved ? { saved } : {}),
    ...(sales ? { sales } : {}),
    ...(purchases ? { purchases } : {}),
    ...(tax ? { tax } : {}),
    ...(lines ? { lines } : {}),
    ...(currency && /^[A-Za-z]{3}$/.test(currency) ? { currency: currency.toUpperCase() } : {}),
  };
}

/** The address that shows a saved statement with the options it was saved with. */
export function reportSearchOf(query: ReportQuery): ReportSearch {
  return {
    ...(query.preset ? { preset: query.preset } : {}),
    ...(query.from ? { from: query.from } : {}),
    ...(query.to ? { to: query.to } : {}),
    ...(query.by !== "one" ? { by: query.by } : {}),
    ...(query.compare !== "nothing" ? { compare: query.compare } : {}),
    ...(query.depth ? { depth: query.depth } : {}),
    ...(query.zero ? { zero: 1 as const } : {}),
    ...(query.filter ? { q: query.filter } : {}),
    ...(query.budget ? { budget: query.budget } : {}),
    ...(query.cash.length > 0 ? { cash: query.cash.join(",") } : {}),
    ...(query.sales.length > 0 ? { sales: query.sales.join(",") } : {}),
    ...(query.purchases.length > 0 ? { purchases: query.purchases.join(",") } : {}),
    ...(query.tax.length > 0 ? { tax: query.tax.join(",") } : {}),
    ...(query.lines.length > 0 ? { lines: query.lines } : {}),
    ...(query.currency ? { currency: query.currency } : {}),
  };
}

/** The engine's query for a report as its address asks for it. */
export function queryOf(report: string, search: ReportSearch, day: string): ReportQuery {
  return {
    report,
    ...(search.preset ? { preset: search.preset } : {}),
    ...(search.from ? { from: search.from } : {}),
    ...(search.to ? { to: search.to } : {}),
    by: search.by ?? "one",
    compare: search.compare ?? "nothing",
    ...(search.depth ? { depth: search.depth } : {}),
    zero: search.zero === 1,
    filter: search.q?.trim() ?? "",
    cash: search.cash ? search.cash.split(",") : [],
    ...(search.budget ? { budget: search.budget } : {}),
    sales: search.sales ? search.sales.split(",") : [],
    purchases: search.purchases ? search.purchases.split(",") : [],
    tax: search.tax ? search.tax.split(",") : [],
    lines: search.lines ?? [],
    ...(search.currency ? { currency: search.currency } : {}),
    today: day,
  };
}

/** A report's dates in words: "On 31 December 2025", or "1 January 2025 to 31 December 2025". */
export function datesOf(t: Translate, view: ReportView, locale: string): string {
  if (view.from === null) {
    return t("report.dates.on", { date: formatDate(view.to, locale) });
  }
  return t("report.dates.range", {
    from: formatDate(view.from, locale),
    to: formatDate(view.to, locale),
  });
}

/** A row's name: a section's, a line's, a total's, or an account's own. */
export function rowName(t: Translate, view: ReportView, row: ReportRow): string {
  if (row.account) {
    return view.layout === "debit_credit" || view.layout === "lines"
      ? row.account.path
      : (row.account.path.split(":").pop() ?? row.account.path);
  }
  const prefix =
    row.kind === "section"
      ? "report.section."
      : row.kind === "line"
        ? "report.line."
        : row.kind === "check"
          ? "report.check."
          : "report.total.";
  const id = `${prefix}${row.key}`;
  return isMessageId(id) ? t(id) : row.key;
}

/** A column's heading. */
export function columnHead(
  t: Translate,
  view: ReportView,
  column: ReportColumn,
  locale: string,
): string {
  switch (column.kind) {
    case "total":
      return t("report.column.total");
    case "change":
      return t("report.column.change");
    case "debit":
      return t("report.column.debit");
    case "credit":
      return t("report.column.credit");
    case "planned":
      return t("report.column.planned");
    case "actual":
      return t("report.column.actual");
    case "difference":
      return t("report.column.difference");
    default:
      return view.measure === "balance"
        ? formatDate(column.to, locale)
        : rangeLabel(t, column.from, column.to, locale);
  }
}

/**
 * Dates in words, as short as they allow: March 2026; Jan – Mar 2026; 2026; or day to day.
 */
export function rangeLabel(t: Translate, from: string, to: string, locale: string): string {
  const [fromYear = 2000, fromMonth = 1, fromDay = 1] = from.split("-").map(Number);
  const [toYear = 2000, toMonth = 1, toDay = 1] = to.split("-").map(Number);
  const lastDay = new Date(Date.UTC(toYear, toMonth, 0)).getUTCDate();
  const wholeMonths = fromDay === 1 && toDay === lastDay;
  const at = (year: number, month: number) => new Date(Date.UTC(year, month - 1, 1));
  const format = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(locale, { ...options, timeZone: "UTC" });
  if (!wholeMonths) {
    if (from === to) {
      return formatDate(from, locale);
    }
    return t("report.dates.range", { from: formatDate(from, locale), to: formatDate(to, locale) });
  }
  if (fromYear === toYear && fromMonth === toMonth) {
    return format({ month: "short", year: "numeric" }).format(at(fromYear, fromMonth));
  }
  const year = format({ year: "numeric" });
  if (fromYear === toYear && fromMonth === 1 && toMonth === 12) {
    return year.format(at(fromYear, 1));
  }
  const month = format({ month: "short" });
  if (fromYear === toYear) {
    return t("budgets.spanInYear", {
      from: month.format(at(fromYear, fromMonth)),
      to: month.format(at(toYear, toMonth)),
      year: year.format(at(toYear, 1)),
    });
  }
  const monthYear = format({ month: "short", year: "numeric" });
  return t("budgets.span", {
    from: monthYear.format(at(fromYear, fromMonth)),
    to: monthYear.format(at(toYear, toMonth)),
  });
}

/** Where the transactions behind one of a row's figures are, if anywhere. */
export type FigureTarget =
  | {
      kind: "register";
      account: string;
      search: { q?: string; sub?: 1; with?: string; report: string; in?: string; on?: string };
    }
  | { kind: "report"; report: string; search: { from: string; to: string } }
  | { kind: "plan"; search: { budget: string; period: number } }
  | { kind: "investments"; search: { asOf: string } };

export function targetOf(
  view: ReportView,
  row: ReportRow,
  column: ReportColumn,
): FigureTarget | null {
  if (column.kind === "planned" && view.budget && column.period !== null) {
    return { kind: "plan", search: { budget: view.budget.id, period: column.period } };
  }
  if (column.terms === "" || row.drill === null) {
    return null;
  }
  return drillTarget(view, row.drill, column);
}

function drillTarget(view: ReportView, drill: Drill, column: ReportColumn): FigureTarget {
  if (drill.type === "report") {
    return { kind: "report", report: drill.report, search: { from: drill.from, to: column.to } };
  }
  if (drill.type === "investments") {
    return { kind: "investments", search: { asOf: column.to } };
  }
  const q = [column.terms, view.filter].filter((part) => part !== "").join(" ");
  // Where the report converted anything, its rows are shown in its currency too, and a
  // balance at the rate on its date.
  const converting = view.notes.converted.length > 0;
  return {
    kind: "register",
    account: drill.account,
    search: {
      ...(q ? { q } : {}),
      ...(drill.subaccounts ? { sub: 1 as const } : {}),
      ...(drill.with.length > 0 ? { with: drill.with.join(",") } : {}),
      report: view.report,
      ...(converting ? { in: view.currency.code, on: column.to } : {}),
    },
  };
}

/** A day as YYYY-MM-DD, moved by whole months, holding to the month's end where it was there. */
export function addMonths(date: string, months: number): string {
  const [year = 2000, month = 1, day = 1] = date.split("-").map(Number);
  const lastDay = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const targetLast = new Date(Date.UTC(year, month - 1 + months + 1, 0)).getUTCDate();
  const next = new Date(
    Date.UTC(year, month - 1 + months, day === lastDay ? targetLast : Math.min(day, targetLast)),
  );
  return next.toISOString().slice(0, 10);
}

/**
 * The dates just before or after a report's: as many whole months when they are whole months
 * counted from a day, else as many days.
 */
export function shifted(from: string, to: string, direction: -1 | 1): { from: string; to: string } {
  const start = new Date(`${from}T00:00:00Z`);
  const end = new Date(`${to}T00:00:00Z`);
  const dayAfter = new Date(end.getTime() + 86_400_000).toISOString().slice(0, 10);
  // Whole months: the day after the end is the start's day of a later month.
  const months =
    (Number(dayAfter.slice(0, 4)) - Number(from.slice(0, 4))) * 12 +
    (Number(dayAfter.slice(5, 7)) - Number(from.slice(5, 7)));
  if (dayAfter.slice(8) === from.slice(8) && months > 0) {
    return {
      from: addMonths(from, direction * months),
      to: new Date(
        new Date(`${addMonths(from, direction * months + months)}T00:00:00Z`).getTime() -
          86_400_000,
      )
        .toISOString()
        .slice(0, 10),
    };
  }
  const days = Math.round((end.getTime() - start.getTime()) / 86_400_000) + 1;
  const move = (date: Date) =>
    new Date(date.getTime() + direction * days * 86_400_000).toISOString().slice(0, 10);
  return { from: move(start), to: move(end) };
}
