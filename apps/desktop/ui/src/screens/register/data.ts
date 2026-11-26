// What the register asks the engine for: the account's figures and how many transactions
// the filter keeps, then the rows themselves, a page at a time, only for the part of the
// list on screen. A book of 100,000 transactions is never sent whole.

import { useQueries, useQuery } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";
import { keys, useEngine } from "../../app/context";
import type { RegisterRow } from "../../engine";

/** Rows per request. A screenful is a few dozen, so one or two pages cover what is shown. */
export const PAGE_SIZE = 200;

/**
 * What the register's address can say: a filter, in the filter language; whether the
 * accounts below come too; only the transactions that also touch some accounts, by id, comma
 * between; the report whose figure led here; and the currency that report was in, by code,
 * with the day its balance was on, to show the rows in it too.
 */
export interface RegisterSearch {
  q?: string;
  sub?: 1;
  with?: string;
  report?: string;
  in?: string;
  on?: string;
}

export function readRegisterSearch(search: Record<string, unknown>): RegisterSearch {
  const text = (value: unknown) => (typeof value === "string" && value !== "" ? value : undefined);
  const q = text(search.q);
  const withAccounts = text(search.with);
  const report = text(search.report);
  const currency = text(search.in);
  const on = text(search.on);
  return {
    ...(q ? { q } : {}),
    ...(search.sub === 1 || search.sub === "1" || search.sub === true ? { sub: 1 as const } : {}),
    ...(withAccounts ? { with: withAccounts } : {}),
    ...(report ? { report } : {}),
    ...(currency && /^[A-Za-z]{3}$/.test(currency) ? { in: currency.toUpperCase() } : {}),
    ...(on && /^\d{4}-\d{2}-\d{2}$/.test(on) ? { on } : {}),
  };
}

/** Which rows a register holds, beyond its filter, and the currency they are shown in too. */
export interface RegisterScope {
  subaccounts: boolean;
  /** Ids, comma between; empty for no limit. */
  withAccounts: string;
  /** A currency's code to show each row in besides its own; empty for none. */
  currency?: string;
  /** The day the balance in that currency is on, as YYYY-MM-DD; empty for today. */
  on?: string;
}

export const ALONE: RegisterScope = { subaccounts: false, withAccounts: "" };

function scopeQuery(scope: RegisterScope) {
  return {
    subaccounts: scope.subaccounts,
    with: scope.withAccounts === "" ? [] : scope.withAccounts.split(","),
    ...(scope.currency ? { currency: scope.currency } : {}),
    ...(scope.currency && scope.on ? { on: scope.on } : {}),
  };
}

/** The cache's key for a register under a filter and scope. */
function registerKey(account: string, filter: string, scope: RegisterScope) {
  return keys.register(
    account,
    filter,
    scope.subaccounts,
    scope.withAccounts,
    scope.currency ?? "",
    scope.on ?? "",
  );
}

/**
 * The account's figures and the filter's count, without rows, together with the filter
 * they were worked out for.
 */
export function useRegisterSummary(account: string, filter: string, scope: RegisterScope = ALONE) {
  const engine = useEngine();
  return useQuery({
    queryKey: [...registerKey(account, filter, scope), "summary"],
    queryFn: async () => ({
      filter,
      view: await engine.register({
        account,
        filter,
        offset: 0,
        limit: 0,
        ...scopeQuery(scope),
      }),
    }),
    // While a new filter is worked out, keep showing this account's last answer rather
    // than emptying the screen.
    placeholderData: (previous) => (previous?.view.account.id === account ? previous : undefined),
  });
}

/**
 * The rows at `indexes`, fetched by the page, of `count` rows in all. The page on either
 * side of those is fetched too, so a fast scroll finds its rows already there. Returns a
 * lookup that gives undefined for a row whose page has not arrived yet.
 */
export function useRegisterRows(
  account: string,
  filter: string,
  indexes: readonly number[],
  count: number,
  scope: RegisterScope = ALONE,
): (index: number) => RegisterRow | undefined {
  const engine = useEngine();
  const wanted = new Set(indexes.map((index) => Math.floor(index / PAGE_SIZE)));
  if (wanted.size > 0) {
    const first = Math.min(...wanted);
    const last = Math.max(...wanted);
    if (first > 0) {
      wanted.add(first - 1);
    }
    if ((last + 1) * PAGE_SIZE < count) {
      wanted.add(last + 1);
    }
  }
  // The same pages are wanted on every frame of a scroll; only a change matters.
  const signature = [...wanted].sort((a, b) => a - b).join(",");
  const pages = useMemo(
    () => (signature === "" ? [] : signature.split(",").map(Number)),
    [signature],
  );

  const results = useQueries({
    queries: pages.map((page) => ({
      queryKey: [...registerKey(account, filter, scope), "page", page],
      queryFn: () =>
        engine.register({
          account,
          filter,
          offset: page * PAGE_SIZE,
          limit: PAGE_SIZE,
          ...scopeQuery(scope),
        }),
      // Pages scrolled past are let go after a minute.
      gcTime: 60_000,
    })),
  });

  return (index) => {
    const page = Math.floor(index / PAGE_SIZE);
    const found = results[pages.indexOf(page)];
    return found?.data?.rows[index - page * PAGE_SIZE];
  };
}

/**
 * `value`, once it has stayed the same for `delay` milliseconds. An empty value comes
 * through at once: clearing a search should not wait.
 */
export function useDebounced<T>(value: T, delay: number): T {
  const [settled, setSettled] = useState(value);
  useEffect(() => {
    if (value === "" || delay <= 0) {
      setSettled(value);
      return;
    }
    const timer = setTimeout(() => setSettled(value), delay);
    return () => clearTimeout(timer);
  }, [value, delay]);
  return settled;
}
