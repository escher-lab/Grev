// What an investment report's address can say, the query it makes, and its name in words.
//
// As with the statements, everything a report shows by is kept in its address, so it can be
// reloaded, returned to with Back, and saved by name.

import type { DatePreset, InvestmentReportKind, InvestmentReportQuery } from "../../engine";
import type { MessageId, Translate } from "../../i18n";

/** Every investment report, in the order the Reports screen lists them. */
export const INVESTMENT_REPORTS: readonly InvestmentReportKind[] = [
  "portfolio",
  "lots",
  "realized-gains",
  "price-history",
  "cost-basis",
  "performance",
];

export function isInvestmentReport(value: string): value is InvestmentReportKind {
  return INVESTMENT_REPORTS.some((known) => known === value);
}

/** The reports that show one day, rather than a span of dates. */
export function isAsOf(report: InvestmentReportKind): boolean {
  return report === "lots" || report === "performance";
}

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

export interface InvestmentSearch {
  preset?: DatePreset;
  from?: string;
  to?: string;
  /** For the realized gains: the tax year, by the year it begins in. */
  year?: number;
  /** One account, by id. */
  account?: string;
  /** One security, or for a price history a currency too, by id. */
  security?: string;
  /** For a price history: the currency its prices are in, by code. */
  currency?: string;
  /** Holdings sold in full, and lots used up, shown too. */
  sold?: 1;
  /** For the realized gains: accounts outside tax counted too. */
  untaxed?: 1;
  /** The saved report shown, by id. */
  saved?: string;
}

const isDate = (value: unknown): value is string =>
  typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value);

export function readInvestmentSearch(search: Record<string, unknown>): InvestmentSearch {
  const text = (value: unknown) => (typeof value === "string" && value !== "" ? value : undefined);
  const flag = (value: unknown) => value === 1 || value === "1" || value === true;
  const preset = PRESETS.find((known) => known === search.preset);
  const year = Number(search.year);
  const account = text(search.account);
  const security = text(search.security);
  const currency = text(search.currency);
  const saved = text(search.saved);
  return {
    ...(preset ? { preset } : {}),
    ...(isDate(search.from) ? { from: search.from } : {}),
    ...(isDate(search.to) ? { to: search.to } : {}),
    ...(Number.isInteger(year) && year > 1900 && year < 3000 ? { year } : {}),
    ...(account ? { account } : {}),
    ...(security ? { security } : {}),
    ...(currency && /^[A-Za-z]{3}$/.test(currency) ? { currency: currency.toUpperCase() } : {}),
    ...(flag(search.sold) ? { sold: 1 as const } : {}),
    ...(flag(search.untaxed) ? { untaxed: 1 as const } : {}),
    ...(saved ? { saved } : {}),
  };
}

/** The engine's query for a report as its address asks for it. */
export function investmentQueryOf(
  report: InvestmentReportKind,
  search: InvestmentSearch,
  day: string,
): InvestmentReportQuery {
  return {
    report,
    ...(search.preset ? { preset: search.preset } : {}),
    ...(search.from ? { from: search.from } : {}),
    ...(search.to ? { to: search.to } : {}),
    ...(search.year ? { year: search.year } : {}),
    ...(search.account ? { account: search.account } : {}),
    ...(search.security ? { security: search.security } : {}),
    ...(search.currency ? { currency: search.currency } : {}),
    sold: search.sold === 1,
    untaxed: search.untaxed === 1,
    today: day,
  };
}

/** What is kept of a query when it is saved: everything but the day it was made on. */
export function keptInvestment(query: InvestmentReportQuery): InvestmentReportQuery {
  const { today: _today, ...kept } = query;
  return kept;
}

/** The address that shows a saved investment report with the choices it was saved with. */
export function investmentSearchOf(query: InvestmentReportQuery): InvestmentSearch {
  return {
    ...(query.preset ? { preset: query.preset } : {}),
    ...(query.from ? { from: query.from } : {}),
    ...(query.to ? { to: query.to } : {}),
    ...(query.year ? { year: query.year } : {}),
    ...(query.account ? { account: query.account } : {}),
    ...(query.security ? { security: query.security } : {}),
    ...(query.currency ? { currency: query.currency } : {}),
    ...(query.sold ? { sold: 1 as const } : {}),
    ...(query.untaxed ? { untaxed: 1 as const } : {}),
  };
}

/** An investment report's name. */
export function investmentTitle(t: Translate, report: InvestmentReportKind): string {
  return t(`investmentReport.${report}.title` as MessageId);
}

/** A line about an investment report, as the Reports screen lists it. */
export function investmentAbout(t: Translate, report: InvestmentReportKind): string {
  return t(`investmentReport.${report}.about` as MessageId);
}
