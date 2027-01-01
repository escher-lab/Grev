// Showing amounts.
//
// The engine sends every amount as decimal text such as "-54.20", never as a number: a
// JavaScript number cannot hold every amount exactly. This module never converts one to
// a number either. `Intl.NumberFormat` formats decimal text exactly as written, so the
// reader's own grouping and decimal marks are applied without any arithmetic.

import type { CommodityView } from "../engine";

/** An amount ready to show. */
export interface ShownAmount {
  /** As printed: `2,445.80`, or `(54.20)` for a negative figure. */
  text: string;
  negative: boolean;
  /** The figure without sign or brackets, for a screen reader to say after "minus". */
  magnitude: string;
}

export interface AmountStyle {
  /** The reader's locale, such as `en-GB`. */
  locale: string;
  /** Show a currency with its symbol. Otherwise the bare figure is shown. */
  withSymbol?: boolean;
}

const formatters = new Map<string, Intl.NumberFormat>();

function formatter(
  locale: string,
  commodity: CommodityView,
  withSymbol: boolean,
): Intl.NumberFormat {
  // `Intl` knows three-letter ISO currencies only. Shares and the like get plain figures.
  const asCurrency =
    withSymbol && commodity.kind === "currency" && /^[A-Z]{3}$/.test(commodity.code);
  const key = `${locale}|${commodity.scale}|${asCurrency ? commodity.code : ""}`;
  let found = formatters.get(key);
  if (!found) {
    found = new Intl.NumberFormat(locale, {
      ...(asCurrency ? { style: "currency", currency: commodity.code } : {}),
      minimumFractionDigits: commodity.scale,
      maximumFractionDigits: commodity.scale,
    });
    formatters.set(key, found);
  }
  return found;
}

/**
 * Formats an amount of a commodity for the reader's locale. A negative figure is put in
 * brackets, the accountant's convention, which reads at a glance down a column.
 */
export function formatAmount(
  amount: string,
  commodity: CommodityView,
  style: AmountStyle,
): ShownAmount {
  const negative = amount.startsWith("-");
  const unsigned = negative ? amount.slice(1) : amount;
  const magnitude = formatter(style.locale, commodity, style.withSymbol ?? false).format(
    unsigned as Intl.StringNumericLiteral,
  );
  return { text: negative ? `(${magnitude})` : magnitude, negative, magnitude };
}

/**
 * Decimal text in the reader's own marks, with as many places as it was written with:
 * for a figure whose commodity is known only by its code, as in a record of changes.
 */
export function formatDecimal(amount: string, locale: string): ShownAmount {
  const places = amount.split(".")[1]?.length ?? 0;
  return formatAmount(
    amount,
    { id: "", kind: "other", code: "", name: "", scale: places },
    {
      locale,
    },
  );
}

/** How many there are of something, in the reader's own marks: `-1` for one given back. */
export function formatQuantity(quantity: string, locale: string): string {
  const shown = formatDecimal(quantity, locale);
  return shown.negative ? `-${shown.magnitude}` : shown.text;
}

/** A figure with what it counts or is in, such as 3.5 hours or 25.02 EUR, kept on one line. */
export function withUnit(figure: string, unit: string): string {
  return unit === "" ? figure : `${figure}\u00a0${unit}`;
}

/** A moment, such as when a change was made, in the reader's own way of writing it. */
export function formatMoment(at: string, locale: string): string {
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" }).format(
    new Date(at),
  );
}

/** The locale to format figures and dates for: the one the reader's system is set to. */
export function readerLocale(): string {
  return typeof navigator === "undefined" ? "en" : navigator.language;
}
