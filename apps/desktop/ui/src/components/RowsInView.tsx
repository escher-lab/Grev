// A table whose rows scroll in a region of their own, beneath a page's figures and controls,
// with only those near the screen drawn: a list of tens of thousands then opens at once. Each
// row is a body of its own, measured as it is drawn, so a row of two lines takes the room it
// needs. Screen readers are told how many rows there are in all.
//
// A long list need not be held whole. Given as pages, it comes with its first page, and the
// others are asked for as their rows near the screen, with the page on either side of those,
// so a scroll or the keyboard finds its rows already there. A row whose page is still on its
// way says so. Another search's answer is another list, and is shown from its top.
//
// The page holding it lays its parts out as `.list-page` does, so the region takes the height
// the window leaves.

import { useQueries } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { type ReactNode, useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useT } from "../i18n";
import { remInPixels } from "./useGrowingRows";
import { useNewListFromTop } from "./useNewListFromTop";
import { useNextPlace } from "./useNextPlace";

/** How many items a page of a long list holds. */
export const PAGE_SIZE = 200;

/** A list sent a page at a time. */
export interface Pages<Item> {
  /** What its pages are kept under: the key of the query its first page answered. Another key
   * is another list. */
  key: readonly unknown[];
  /** How many items the list holds. */
  count: number;
  /** Its first page, as it came with what the list leads with. */
  first: readonly Item[];
  /** Asks for the `PAGE_SIZE` items from `offset`. */
  page(offset: number): Promise<readonly Item[]>;
}

/** Every item, held at once; or a list sent a page at a time. */
type Source<Item> =
  | { items: readonly Item[]; pages?: undefined }
  | { items?: undefined; pages: Pages<Item> };

export function RowsInView<Item>(
  props: Source<Item> & {
    /** What tells an item apart, so its row keeps what it holds as others come and go. Give a
     * function that stays the same from one drawing to the next. */
    keyOf(item: Item): string;
    /** How many columns a row has, for the room kept for the rows not drawn. */
    columns: number;
    /** The table's own classes. */
    className: string;
    caption: string;
    /** The row of headings, as a `tr` whose `aria-rowindex` is 1. */
    head: ReactNode;
    /** An item's row, as a `tr` whose `aria-rowindex` is its place plus two. */
    row(item: Item, index: number): ReactNode;
  },
) {
  const { items, pages, keyOf } = props;
  const t = useT();
  const count = pages ? pages.count : items.length;
  const scrollRef = useRef<HTMLDivElement>(null);
  const headRef = useRef<HTMLTableSectionElement>(null);
  const [headHeight, setHeadHeight] = useState(0);
  const [rowHeight] = useState(() => remInPixels(2.75));
  useLayoutEffect(() => {
    setHeadHeight(headRef.current?.offsetHeight ?? 0);
  }, []);
  // Held whole, a row's room is kept under its item, and goes with it as the list changes. Sent
  // by the page, it is kept under its place, as an item not yet come has nothing else.
  const getItemKey = useCallback(
    (index: number) => {
      const item = items?.[index];
      return item === undefined ? index : keyOf(item);
    },
    [items, keyOf],
  );
  const virtualizer = useVirtualizer<HTMLDivElement, HTMLTableSectionElement>({
    count,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    getItemKey,
    overscan: 10,
    scrollMargin: headHeight,
    scrollPaddingStart: headHeight,
  });
  useNewListFromTop(pages?.key ?? [], () => virtualizer.scrollToOffset(0));
  const drawn = virtualizer.getVirtualItems();
  const itemAt = useItemAt(
    items,
    pages,
    drawn.map((virtual) => virtual.index),
  );

  const bodies: ReactNode[] = [];
  // An item sent twice, as a list changes between the answers its pages came in, is drawn the
  // second time under its place.
  const keys = new Set<string>();
  let reached = headHeight;
  for (const virtual of drawn) {
    if (virtual.start > reached) {
      bodies.push(
        <Spacer
          key={`gap-${virtual.key}`}
          height={virtual.start - reached}
          columns={props.columns}
        />,
      );
    }
    const item = itemAt(virtual.index);
    let key = item === undefined ? `at-${virtual.index}` : keyOf(item);
    if (keys.has(key)) {
      key = `at-${virtual.index}`;
    }
    keys.add(key);
    bodies.push(
      <tbody key={key} ref={virtualizer.measureElement} data-index={virtual.index}>
        {item === undefined ? (
          <tr className="table-row-h" aria-rowindex={virtual.index + 2} aria-busy="true">
            <td colSpan={props.columns} className="muted">
              {t("list.loadingRow")}
            </td>
          </tr>
        ) : (
          props.row(item, virtual.index)
        )}
      </tbody>,
    );
    reached = virtual.end;
  }
  const rest = virtualizer.getTotalSize() + headHeight - reached;
  if (rest > 0) {
    bodies.push(<Spacer key="rest" height={rest} columns={props.columns} />);
  }

  // A row goes as the list is scrolled away from it, and whoever scrolls is not to be taken elsewhere.
  // One that is no longer in the list has left the keyboard without a place.
  const countAtFocus = useRef(count);
  const nextPlace = useNextPlace(() => countAtFocus.current === count);

  return (
    <div
      className="rows-in-view"
      ref={scrollRef}
      data-scroll-root=""
      // A link reached by the keyboard is scrolled clear of the headings over the rows.
      style={{ scrollPaddingBlockStart: headHeight }}
    >
      <table
        ref={nextPlace}
        className={props.className}
        aria-rowcount={count + 1}
        onFocus={() => {
          countAtFocus.current = count;
        }}
      >
        <caption className="sr-only">{props.caption}</caption>
        <thead ref={headRef}>{props.head}</thead>
        {bodies}
      </table>
    </div>
  );
}

/**
 * The item at each place of the list. Sent by the page, an item comes from the first page, or
 * from the page it is on, asked for while any of its places are drawn; the page on either side
 * of those drawn is asked for too. A place whose page has not come gives undefined.
 */
function useItemAt<Item>(
  items: readonly Item[] | undefined,
  pages: Pages<Item> | undefined,
  drawn: readonly number[],
): (index: number) => Item | undefined {
  const held = pages?.first.length ?? 0;
  const count = pages?.count ?? 0;
  const wanted: number[] = [];
  if (pages !== undefined && drawn.length > 0) {
    const first = Math.floor(Math.min(...drawn) / PAGE_SIZE) - 1;
    const last = Math.floor(Math.max(...drawn) / PAGE_SIZE) + 1;
    for (let page = Math.max(first, 0); page <= last && page * PAGE_SIZE < count; page += 1) {
      // The first page came with the list.
      if (Math.min((page + 1) * PAGE_SIZE, count) > held) {
        wanted.push(page);
      }
    }
  }
  // The same pages are wanted on every frame of a scroll; only a change matters.
  const signature = wanted.join(",");
  const asked = useMemo(
    () => (signature === "" ? [] : signature.split(",").map(Number)),
    [signature],
  );
  const results = useQueries({
    queries: asked.map((page) => ({
      queryKey: [...(pages?.key ?? []), "page", page],
      queryFn: () => (pages ? pages.page(page * PAGE_SIZE) : Promise.resolve([])),
      // Pages scrolled past are let go after a minute.
      gcTime: 60_000,
    })),
  });

  if (pages === undefined) {
    return (index) => items?.[index];
  }
  return (index) => {
    if (index < held) {
      return pages.first[index];
    }
    const page = Math.floor(index / PAGE_SIZE);
    return results[asked.indexOf(page)]?.data?.[index - page * PAGE_SIZE];
  };
}

/** Stands in for rows not drawn. */
function Spacer(props: { height: number; columns: number }) {
  return (
    <tbody className="register-spacer" aria-hidden="true">
      <tr style={{ height: props.height }}>
        <td colSpan={props.columns} />
      </tr>
    </tbody>
  );
}
