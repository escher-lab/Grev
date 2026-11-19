// A budget's periods as dates and words, and how an account stands against what it plans.

import type { BudgetPeriodKind, BudgetRowView, BudgetSummary } from "../../engine";
import { canonical, toMinor } from "../../format/entry";
import type { Translate } from "../../i18n";

const MONTHS: Record<BudgetPeriodKind, number> = { month: 1, quarter: 3, year: 12 };

/** How many periods make a year. */
export const perYear = (period: BudgetPeriodKind): number => 12 / MONTHS[period];

function monthAfter(startsOn: string, months: number, day: 0 | 1): string {
  const [year = 2000, month = 1] = startsOn.split("-").map(Number);
  // Day 0 of a month is the last day of the month before it.
  return new Date(Date.UTC(year, month - 1 + months, day)).toISOString().slice(0, 10);
}

/** The first day of a period, counting from 0, as YYYY-MM-DD. */
export function periodStart(budget: BudgetSummary, index: number): string {
  return monthAfter(budget.startsOn, index * MONTHS[budget.period], 1);
}

/** The last day of a period, as YYYY-MM-DD. */
export function periodEnd(budget: BudgetSummary, index: number): string {
  return monthAfter(budget.startsOn, (index + 1) * MONTHS[budget.period], 0);
}

/** A period in words, such as November 2026, Oct – Dec 2026, or 2026. */
export function periodLabel(
  t: Translate,
  budget: BudgetSummary,
  index: number,
  locale: string,
): string {
  return spanLabel(t, periodStart(budget, index), periodEnd(budget, index), locale);
}

/**
 * A run of whole months in words: November 2026; 2026; Oct – Dec 2026; Apr 2026 – Mar 2027.
 */
export function spanLabel(t: Translate, from: string, to: string, locale: string): string {
  const [fromYear = 2000, fromMonth = 1] = from.split("-").map(Number);
  const [toYear = 2000, toMonth = 1] = to.split("-").map(Number);
  const at = (year: number, month: number) => new Date(Date.UTC(year, month - 1, 1));
  const format = (options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(locale, { ...options, timeZone: "UTC" });
  if (fromYear === toYear && fromMonth === toMonth) {
    return format({ month: "long", year: "numeric" }).format(at(fromYear, fromMonth));
  }
  const year = format({ year: "numeric" });
  if (fromYear === toYear && fromMonth === 1 && toMonth === 12) {
    return year.format(at(fromYear, 1));
  }
  if (fromYear === toYear) {
    const month = format({ month: "short" });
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

/** How an account stands against what is planned for it. */
export type Standing =
  /** Nothing planned and nothing happened, or figures that cannot be added up. */
  | { kind: "none" }
  /** Spending within what is planned. */
  | { kind: "onTrack" }
  | { kind: "over"; by: string }
  /** Income that has come in full. */
  | { kind: "reached" }
  | { kind: "toCome"; amount: string }
  /** Income that fell short once the dates shown have passed. */
  | { kind: "short"; by: string }
  /** Money moved where nothing was planned. */
  | { kind: "unplanned" };

export function standingOf(row: BudgetRowView, ended: boolean, scale: number): Standing {
  if (row.budget === null || row.actual === null || row.left === null) {
    return { kind: "none" };
  }
  const budget = toMinor(row.budget, scale) ?? 0n;
  const actual = toMinor(row.actual, scale) ?? 0n;
  const left = toMinor(row.left, scale) ?? 0n;
  if (budget <= 0n) {
    return actual === 0n ? { kind: "none" } : { kind: "unplanned" };
  }
  if (row.flow === "income") {
    if (left <= 0n) {
      return { kind: "reached" };
    }
    return ended ? { kind: "short", by: row.left } : { kind: "toCome", amount: row.left };
  }
  return left >= 0n ? { kind: "onTrack" } : { kind: "over", by: canonical(-left, scale) };
}

/** How much of what is planned has happened, from 0 to 1. */
export function shareOf(row: BudgetRowView, scale: number): number {
  const budget = toMinor(row.budget ?? "0", scale) ?? 0n;
  const actual = toMinor(row.actual ?? "0", scale) ?? 0n;
  if (budget <= 0n) {
    return actual > 0n ? 1 : 0;
  }
  if (actual <= 0n) {
    return 0;
  }
  return Math.min(1, Number(actual) / Number(budget));
}

/** Spending planned less spending so far, as canonical decimal text. */
export function leftToSpend(budget: string, actual: string, scale: number): string {
  return canonical((toMinor(budget, scale) ?? 0n) - (toMinor(actual, scale) ?? 0n), scale);
}
