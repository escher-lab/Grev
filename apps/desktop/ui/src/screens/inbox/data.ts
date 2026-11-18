// What the inbox asks the engine for: its figures and how many lines the choice and the
// filter keep, then the lines themselves, a page at a time, only for the part of the
// list on screen, as the register does.

import { useQueries, useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { keys, useEngine } from "../../app/context";
import type { InboxRow, InboxShow } from "../../engine";

/** Lines per request. */
export const PAGE_SIZE = 200;

export const SHOWS: readonly InboxShow[] = [
  "all",
  "ready",
  "check",
  "choose",
  "duplicates",
  "dismissed",
];

/** What the inbox's address can say: one account, which lines, and a filter. */
export interface InboxSearch {
  account?: string;
  show?: InboxShow;
  q?: string;
}

export function readInboxSearch(search: Record<string, unknown>): InboxSearch {
  const found: InboxSearch = {};
  if (typeof search.account === "string" && search.account !== "") {
    found.account = search.account;
  }
  if (typeof search.show === "string" && (SHOWS as readonly string[]).includes(search.show)) {
    found.show = search.show as InboxShow;
  }
  if (typeof search.q === "string" && search.q !== "") {
    found.q = search.q;
  }
  return found;
}

/** The inbox's figures and the count the choice and filter keep, without lines. */
export function useInboxSummary(account: string, show: InboxShow, filter: string) {
  const engine = useEngine();
  return useQuery({
    queryKey: [...keys.inboxRows(account, show, filter), "summary"],
    queryFn: async () => ({
      filter,
      show,
      view: await engine.inbox({
        ...(account ? { account } : {}),
        show,
        filter,
        offset: 0,
        limit: 0,
      }),
    }),
    // While a new filter is worked out, keep showing the last answer rather than emptying
    // the screen.
    placeholderData: (previous) => previous,
  });
}

/** How many lines wait in the inbox, from the book's own figures: no proposals worked out. */
export function useWaitingCount(): number {
  const engine = useEngine();
  const book = useQuery({ queryKey: keys.bookInfo, queryFn: () => engine.book() });
  return book.data?.waitingLines ?? 0;
}

/**
 * The lines at `indexes`, fetched by the page, of `count` in all, with the page either side
 * fetched too. Gives undefined for a line whose page has not arrived yet.
 */
export function useInboxRows(
  account: string,
  show: InboxShow,
  filter: string,
  indexes: readonly number[],
  count: number,
): (index: number) => InboxRow | undefined {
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
  const signature = [...wanted].sort((a, b) => a - b).join(",");
  const pages = useMemo(
    () => (signature === "" ? [] : signature.split(",").map(Number)),
    [signature],
  );
  const results = useQueries({
    queries: pages.map((page) => ({
      queryKey: [...keys.inboxRows(account, show, filter), "page", page],
      queryFn: () =>
        engine.inbox({
          ...(account ? { account } : {}),
          show,
          filter,
          offset: page * PAGE_SIZE,
          limit: PAGE_SIZE,
        }),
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
 * The words a rule made from a line looks for: its payee's, without numbers. Each must be
 * found, wherever it is, so punctuation between them does not matter.
 */
export function conditionFor(payee: string): string {
  return payee
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word.length >= 2 && !/^\d+$/.test(word))
    .map((word) => word.toLowerCase())
    .join(" ");
}
