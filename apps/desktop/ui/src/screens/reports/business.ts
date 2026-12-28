// What a business report's address can say, the query it makes, and its name in words.
//
// As with the statements, everything a report shows by is kept in its address, so it can be
// reloaded, returned to with Back, saved by name, and opened from another report's row: an
// ageing row opens the contact's statement, a customer's sales open the journal of them, a tax
// code's or a jurisdiction's figures open the journal of what they taxed, and what was not
// taxed the journal of it, by why.

import type {
  BusinessReportKind,
  BusinessReportQuery,
  BusinessReportView,
  BusinessSort,
  DatePreset,
  InvoiceSide,
  UntaxedReason,
  UntaxedRef,
} from "../../engine";
import { formatDate } from "../../format/entry";
import type { MessageId, Translate } from "../../i18n";
import { isMessageId } from "../../i18n/en";
import { percentText } from "../investments/HoldingsScreen";
import { rangeLabel } from "./data";

/** Every business report, in the order the Reports screen lists them. */
export const BUSINESS_REPORTS: readonly BusinessReportKind[] = [
  "receivables-ageing",
  "payables-ageing",
  "contact-statement",
  "sales-by-customer",
  "purchases-by-supplier",
  "sales-tax-by-jurisdiction",
  "tax-by-code",
  "job-profit",
  "invoice-journal",
];

export function isBusinessReport(value: string): value is BusinessReportKind {
  return BUSINESS_REPORTS.some((known) => known === value);
}

/** The reports that show one day, rather than a span of dates. */
export function isAgeing(report: BusinessReportKind): boolean {
  return report === "receivables-ageing" || report === "payables-ageing";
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

export interface BusinessSearch {
  preset?: DatePreset;
  from?: string;
  to?: string;
  /** For ageing: days counted from each document's date, not from when it fell due. */
  issued?: 1;
  /** For ageing and the reports by contact: the order of the rows, other than by name. */
  sort?: "total" | "oldest";
  /** For the statement, whose it is; for the journal, only theirs. By id. */
  contact?: string;
  /** For the statement: which side of their account; for the journal, one side only. */
  side?: InvoiceSide;
  /** For the journal: only what was taxed under a code, or at a rate, or for a job. By id. */
  taxCode?: string;
  jurisdiction?: string;
  /** For the journal: only what was not taxed, by why, as `untaxedAddress` writes it. */
  untaxed?: string;
  /** For the journal: only what is under no tax code, sales and purchases alike. */
  noTaxCode?: 1;
  job?: string;
  /** The saved report shown, by id. */
  saved?: string;
}

/** Why no tax was charged on what the journal lists, as its address has it. */
export function untaxedAddress(reason: UntaxedReason | UntaxedRef): string {
  switch (reason.type) {
    case "exemption":
      return `exempt:${reason.reason}`;
    case "code":
      return `code:${typeof reason.code === "string" ? reason.code : reason.code.id}`;
    default:
      return "none";
  }
}

function untaxedOf(address: string | undefined): UntaxedRef | undefined {
  if (address === "none") {
    return { type: "noCode" };
  }
  const [, kind, what] = /^(exempt|code):(.+)$/.exec(address ?? "") ?? [];
  if (what === undefined) {
    return undefined;
  }
  return kind === "code" ? { type: "code", code: what } : { type: "exemption", reason: what };
}

const isDate = (value: unknown): value is string =>
  typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value);

export function readBusinessSearch(search: Record<string, unknown>): BusinessSearch {
  const text = (value: unknown) =>
    typeof value === "string" && value.trim() !== "" ? value.trim() : undefined;
  const flag = (value: unknown) => value === 1 || value === "1" || value === true;
  const preset = PRESETS.find((known) => known === search.preset);
  const sort = search.sort === "total" || search.sort === "oldest" ? search.sort : undefined;
  const side = search.side === "sales" || search.side === "purchases" ? search.side : undefined;
  const contact = text(search.contact);
  const taxCode = text(search.taxCode);
  const jurisdiction = text(search.jurisdiction);
  const untaxed = text(search.untaxed);
  const job = text(search.job);
  const saved = text(search.saved);
  return {
    ...(preset ? { preset } : {}),
    ...(isDate(search.from) ? { from: search.from } : {}),
    ...(isDate(search.to) ? { to: search.to } : {}),
    ...(flag(search.issued) ? { issued: 1 as const } : {}),
    ...(sort ? { sort } : {}),
    ...(contact ? { contact } : {}),
    ...(side ? { side } : {}),
    ...(taxCode ? { taxCode } : {}),
    ...(jurisdiction ? { jurisdiction } : {}),
    ...(untaxed && untaxedOf(untaxed) ? { untaxed } : {}),
    ...(flag(search.noTaxCode) ? { noTaxCode: 1 as const } : {}),
    ...(job ? { job } : {}),
    ...(saved ? { saved } : {}),
  };
}

/** The engine's query for a report as its address asks for it. */
export function businessQueryOf(
  report: BusinessReportKind,
  search: BusinessSearch,
  day: string,
): BusinessReportQuery {
  const sort: BusinessSort = search.sort ?? "name";
  const untaxed = untaxedOf(search.untaxed);
  return {
    report,
    ...(search.preset ? { preset: search.preset } : {}),
    ...(search.from ? { from: search.from } : {}),
    ...(search.to ? { to: search.to } : {}),
    basis: search.issued === 1 ? "issued" : "due",
    sort,
    ...(search.contact ? { contact: search.contact } : {}),
    ...(search.side ? { side: search.side } : {}),
    ...(search.taxCode ? { taxCode: search.taxCode } : {}),
    ...(search.jurisdiction ? { jurisdiction: search.jurisdiction } : {}),
    ...(untaxed ? { untaxed } : {}),
    noTaxCode: search.noTaxCode === 1,
    ...(search.job ? { job: search.job } : {}),
    today: day,
  };
}

/** What is kept of a query when it is saved: everything but the day it was made on. */
export function keptBusiness(query: BusinessReportQuery): BusinessReportQuery {
  const { today: _today, ...kept } = query;
  return kept;
}

/** The address that shows a saved business report with the choices it was saved with. */
export function businessSearchOf(query: BusinessReportQuery): BusinessSearch {
  return {
    ...(query.preset ? { preset: query.preset } : {}),
    ...(query.from ? { from: query.from } : {}),
    ...(query.to ? { to: query.to } : {}),
    ...(query.basis === "issued" ? { issued: 1 as const } : {}),
    ...(query.sort !== "name" ? { sort: query.sort } : {}),
    ...(query.contact ? { contact: query.contact } : {}),
    ...(query.side ? { side: query.side } : {}),
    ...(query.taxCode ? { taxCode: query.taxCode } : {}),
    ...(query.jurisdiction ? { jurisdiction: query.jurisdiction } : {}),
    ...(query.untaxed ? { untaxed: untaxedAddress(query.untaxed) } : {}),
    ...(query.noTaxCode ? { noTaxCode: 1 as const } : {}),
    ...(query.job ? { job: query.job } : {}),
  };
}

/** A business report's name. */
export function businessTitle(t: Translate, report: BusinessReportKind): string {
  return t(`businessReport.${report}.title` as MessageId);
}

/** A line about a business report, as the Reports screen lists it. */
export function businessAbout(t: Translate, report: BusinessReportKind): string {
  return t(`businessReport.${report}.about` as MessageId);
}

/** A decimal figure as whole smallest units, so that figures of one currency add up exactly. */
function unitsOf(value: string, scale: number): bigint {
  const negative = value.startsWith("-");
  const [whole = "0", fraction = ""] = value.replace(/^[-+]/, "").split(".");
  const units = BigInt(`${whole}${fraction.padEnd(scale, "0").slice(0, scale)}`);
  return negative ? -units : units;
}

/** Figures of one currency added up, as decimal text with the currency's places. */
export function sumOf(values: readonly string[], scale: number): string {
  const total = values.reduce((sum, value) => sum + unitsOf(value, scale), 0n);
  const negative = total < 0n;
  const digits = (negative ? -total : total).toString().padStart(scale + 1, "0");
  const whole = digits.slice(0, digits.length - scale);
  const fraction = digits.slice(digits.length - scale);
  return `${negative ? "-" : ""}${whole}${scale > 0 ? `.${fraction}` : ""}`;
}

/** Ageing's buckets past the first, whose name says what the days are counted from. */
export const AGE_HEADS: readonly MessageId[] = [
  "businessReport.column.days1",
  "businessReport.column.days31",
  "businessReport.column.days61",
  "businessReport.column.days91",
];

/** A report's dates in words: "On 30 Nov 2026" for the ageing, a span for the rest. */
export function businessDates(t: Translate, view: BusinessReportView, locale: string): string {
  if (view.from === null) {
    // An ageing is of one day; job profit, asked for no dates, covers each job's whole life.
    const date = formatDate(view.to, locale);
    return isAgeing(view.report)
      ? t("report.dates.on", { date })
      : t("businessReport.dates.everything", { date });
  }
  return rangeLabel(t, view.from, view.to, locale);
}

/** Why something was sold with no tax, in words. */
export function untaxedWords(t: Translate, reason: UntaxedReason): string {
  switch (reason.type) {
    case "exemption": {
      const id = `businessReport.exemption.${reason.reason}`;
      return t("businessReport.untaxed.exemption", {
        reason: isMessageId(id) ? t(id) : reason.reason,
      });
    }
    case "code":
      return t("businessReport.untaxed.code", { code: reason.code.code });
    default:
      return t("businessReport.untaxed.noCode");
  }
}

/** Whether a journal lists only parts of documents that no tax was charged on: then its figures
 * are of what was not taxed, and there is no tax to show. */
export function isUntaxed(view: BusinessReportView): boolean {
  return view.untaxed !== null || view.noTaxCode;
}

/** The rates a jurisdiction charged over the dates, as percentages. */
export function ratesWords(t: Translate, percents: readonly string[], locale: string): string {
  return percents.map((percent) => percentText(t, percent, locale)).join(", ");
}

/** What a reader should know to read a report rightly, as the screen and its files say it. */
export function businessNotes(t: Translate, view: BusinessReportView, locale: string): string[] {
  const notes: string[] = [];
  const body = view.body;
  switch (body.type) {
    case "salesTax":
      if (body.groups.length > 0) {
        notes.push(t("businessReport.note.jurisdictions"));
      }
      break;
    case "taxByCode":
      if (body.groups.length > 0) {
        notes.push(t("businessReport.note.reclaimed"));
      }
      break;
    case "jobProfit":
      if (body.otherCurrencies > 0) {
        notes.push(t("businessReport.note.otherCurrencies", { count: body.otherCurrencies }));
      }
      if (body.rows.length > 0) {
        notes.push(t("businessReport.note.jobs"));
      }
      break;
    case "journal":
      if (body.groups.length === 0) {
        break;
      }
      if (body.byTax && view.untaxed) {
        notes.push(t("businessReport.note.untaxed"));
      } else if (body.byTax && view.noTaxCode) {
        notes.push(t("businessReport.note.noTaxCode"));
      } else if (body.byTax && view.taxCode) {
        notes.push(t("businessReport.note.byTaxCode", { code: view.taxCode.code }));
      } else if (body.byTax && view.jurisdiction) {
        notes.push(t("businessReport.note.byJurisdiction", { name: view.jurisdiction.name }));
      } else {
        notes.push(t("businessReport.note.settled", { date: formatDate(view.to, locale) }));
      }
      break;
    default:
      break;
  }
  return notes;
}
