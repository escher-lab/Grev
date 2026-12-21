// What an exploration's address can say, the query it makes, its groups in words, and where
// each figure's rows are.
//
// Everything the Explorer shows by is kept in its address, as a statement's is, so an
// exploration can be reloaded, returned to with Back, and saved by name.

import type {
  AccountsView,
  DatePreset,
  ExploreKey,
  ExploreMeasure,
  ExploreQuery,
  ExploreView,
} from "../../engine";
import type { Translate } from "../../i18n";
import type { RegisterSearch } from "../register/data";
import { rangeLabel } from "./data";

/** What entries can be grouped by, in the order a person is offered them. */
export const DIMENSIONS = [
  "account:1",
  "account:2",
  "account:3",
  "account",
  "other",
  "description",
  "year",
  "quarter",
  "month",
  "state",
  "document",
  "contact",
] as const;
export type Dimension = (typeof DIMENSIONS)[number];

export const MEASURES: readonly ExploreMeasure[] = [
  "total",
  "money_in",
  "money_out",
  "transactions",
  "average",
];

const PRESETS: readonly DatePreset[] = [
  "this_month",
  "last_month",
  "this_quarter",
  "last_quarter",
  "this_year",
  "last_year",
  "year_to_date",
  "last_12_months",
];

/** Rows and columns when the address names none: spending by category, month by month. */
export const DEFAULT_ROWS = "account:2";
export const DEFAULT_COLUMNS = "month";

export interface ExploreSearch {
  /** One or two dimensions, comma between. */
  rows?: string;
  /** A dimension, or `none` for a single column. */
  columns?: string;
  measure?: ExploreMeasure;
  /** The accounts explored, by id, comma between; `all` for every account. */
  accounts?: string;
  preset?: DatePreset;
  from?: string;
  to?: string;
  /** A filter in the register's language. */
  q?: string;
  /** The currency the figures are in, by code. */
  currency?: string;
  /** Each entry in its own currency: only those in `currency` counted, the rest left out. */
  own?: 1;
  /** The figures as a chart, rather than the table. */
  view?: "chart";
  /** The saved report shown, by id. */
  saved?: string;
}

const isDimension = (value: string): value is Dimension =>
  (DIMENSIONS as readonly string[]).includes(value);
const isDate = (value: unknown): value is string =>
  typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value);

export function readExploreSearch(search: Record<string, unknown>): ExploreSearch {
  const text = (value: unknown) => (typeof value === "string" && value !== "" ? value : undefined);
  const rows = text(search.rows)?.split(",").filter(isDimension).slice(0, 2).join(",");
  const columns = text(search.columns);
  const measure = MEASURES.find((known) => known === search.measure);
  const preset = PRESETS.find((known) => known === search.preset);
  const accounts = text(search.accounts);
  const q = text(search.q);
  const currency = text(search.currency);
  const saved = text(search.saved);
  return {
    ...(rows ? { rows } : {}),
    ...(columns && (columns === "none" || isDimension(columns)) ? { columns } : {}),
    ...(measure && measure !== "total" ? { measure } : {}),
    ...(accounts ? { accounts } : {}),
    ...(preset ? { preset } : {}),
    ...(isDate(search.from) ? { from: search.from } : {}),
    ...(isDate(search.to) ? { to: search.to } : {}),
    ...(q ? { q } : {}),
    ...(currency ? { currency } : {}),
    ...(search.own === 1 || search.own === "1" || search.own === true ? { own: 1 as const } : {}),
    ...(search.view === "chart" ? { view: "chart" as const } : {}),
    ...(saved ? { saved } : {}),
  };
}

/** The account spending goes to, where the book has just one at the top: what is explored first. */
export function spendingAccount(accounts: AccountsView | undefined): string | undefined {
  const tops = accounts?.accounts.filter((account) => account.depth === 0) ?? [];
  const spending = tops.filter((account) => account.kind === "expense");
  return spending.length === 1 ? spending[0]?.id : undefined;
}

/** The engine's query for an exploration as its address asks for it. */
export function exploreQueryOf(
  search: ExploreSearch,
  day: string,
  spending: string | undefined,
): ExploreQuery {
  const accounts =
    search.accounts === "all"
      ? []
      : search.accounts
        ? search.accounts.split(",")
        : spending
          ? [spending]
          : [];
  const columns = search.columns ?? DEFAULT_COLUMNS;
  return {
    rows: (search.rows ?? DEFAULT_ROWS).split(",").filter((row) => row !== ""),
    ...(columns !== "none" ? { columns } : {}),
    measure: search.measure ?? "total",
    accounts,
    ...(search.preset ? { preset: search.preset } : {}),
    ...(search.from ? { from: search.from } : {}),
    ...(search.to ? { to: search.to } : {}),
    filter: search.q?.trim() ?? "",
    ...(search.currency ? { currency: search.currency } : {}),
    own: search.own === 1,
    today: day,
  };
}

/** The address that shows a saved exploration as it was saved. */
export function exploreSearchOf(query: ExploreQuery): ExploreSearch {
  return {
    rows: query.rows.join(","),
    columns: query.columns ?? "none",
    ...(query.measure !== "total" ? { measure: query.measure } : {}),
    accounts: query.accounts.length > 0 ? query.accounts.join(",") : "all",
    ...(query.preset ? { preset: query.preset } : {}),
    ...(query.from ? { from: query.from } : {}),
    ...(query.to ? { to: query.to } : {}),
    ...(query.filter ? { q: query.filter } : {}),
    ...(query.currency ? { currency: query.currency } : {}),
    ...(query.own ? { own: 1 as const } : {}),
  };
}

/** A query as it is kept: without the day, so a saved report counts from the day it is opened. */
export function kept<T extends { today?: string }>(query: T): Omit<T, "today"> {
  const { today: _today, ...rest } = query;
  return rest;
}

/** A group's name in words: an account's path below the account explored, a month, a state. */
export function keyWords(t: Translate, view: ExploreView, key: ExploreKey, locale: string): string {
  const value = key.value;
  switch (value.type) {
    case "account": {
      const root = view.accounts.length === 1 ? view.accounts[0]?.path : undefined;
      const path = value.account.path;
      return root && path.startsWith(`${root}:`) ? path.slice(root.length + 1) : path;
    }
    case "other":
      return value.path;
    case "several":
      return t("explore.key.several");
    case "noOther":
      return t("explore.key.noOther");
    case "description":
      return value.text === "" ? t("explore.key.noDescription") : value.text;
    case "period":
      return rangeLabel(t, value.from, value.to, locale);
    case "state":
      return t(`explore.state.${value.state}` as never);
    case "document":
      return t(value.linked ? "explore.key.withDocument" : "explore.key.withoutDocument");
    case "contact":
      return value.name;
    case "noContact":
      return t("explore.key.noContact");
    case "rest":
      return t("explore.key.rest", { count: value.count });
  }
}

/** A dimension's name. */
export function dimensionWords(t: Translate, dimension: string): string {
  return t(`explore.dimension.${dimension.replace(":", "_")}` as never);
}

/**
 * Where the rows behind a figure are: the narrowest register its row and column name, or the
 * account explored; with every group's terms, the dates', the measure's and the filter's; and
 * the accounts their transactions must also touch. None where a group cannot be opened.
 */
export function figureTarget(
  view: ExploreView,
  keys: readonly ExploreKey[],
): { account: string; search: RegisterSearch } | null {
  if (keys.some((key) => !key.opens)) {
    return null;
  }
  let best: { account: string; subaccounts: boolean; depth: number } | null = null;
  for (const key of keys) {
    if (!key.register) {
      continue;
    }
    const depth = key.value.type === "account" ? key.value.account.path.split(":").length : 0;
    const narrower =
      best === null ||
      depth > best.depth ||
      (depth === best.depth && best.subaccounts && !key.register.subaccounts);
    if (narrower) {
      best = { account: key.register.account, subaccounts: key.register.subaccounts, depth };
    }
  }
  const register = best ?? view.register;
  if (!register) {
    return null;
  }
  const q = [view.terms, ...keys.map((key) => key.terms), view.measureTerms, view.filter]
    .filter((term) => term !== "")
    .join(" ");
  const withAccounts = keys.flatMap((key) => key.with);
  return {
    account: register.account,
    search: {
      ...(q ? { q } : {}),
      ...(register.subaccounts ? { sub: 1 as const } : {}),
      ...(withAccounts.length > 0 ? { with: withAccounts.join(",") } : {}),
      report: "explore",
      // Entries converted are shown converted too.
      ...(!view.own && view.notes.converted.length > 0 ? { in: view.currency.code } : {}),
    },
  };
}

/** Whether the figures are counts rather than money. */
export const counts = (view: ExploreView): boolean => view.measure === "transactions";
