// A table whose rows scroll in a region of their own, beneath a page's figures and controls,
// with only those near the screen drawn: a list of tens of thousands then opens at once. Each
// row is a body of its own, measured as it is drawn, so a row of two lines takes the room it
// needs. Screen readers are told how many rows there are in all.
//
// The page holding it lays its parts out as `.list-page` does, so the region takes the height
// the window leaves.

import { useVirtualizer } from "@tanstack/react-virtual";
import { type ReactNode, useCallback, useLayoutEffect, useRef, useState } from "react";

export function RowsInView<Item>(props: {
  items: readonly Item[];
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
}) {
  const { items, keyOf } = props;
  const scrollRef = useRef<HTMLDivElement>(null);
  const headRef = useRef<HTMLTableSectionElement>(null);
  const [headHeight, setHeadHeight] = useState(0);
  const [rowHeight] = useState(rowHeightInPixels);
  useLayoutEffect(() => {
    setHeadHeight(headRef.current?.offsetHeight ?? 0);
  }, []);
  const getItemKey = useCallback(
    (index: number) => {
      const item = items[index];
      return item === undefined ? index : keyOf(item);
    },
    [items, keyOf],
  );
  const virtualizer = useVirtualizer<HTMLDivElement, HTMLTableSectionElement>({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    getItemKey,
    overscan: 10,
    scrollMargin: headHeight,
    scrollPaddingStart: headHeight,
  });

  const bodies: ReactNode[] = [];
  let reached = headHeight;
  for (const virtual of virtualizer.getVirtualItems()) {
    const item = items[virtual.index];
    if (item === undefined) {
      continue;
    }
    if (virtual.start > reached) {
      bodies.push(
        <Spacer
          key={`gap-${virtual.key}`}
          height={virtual.start - reached}
          columns={props.columns}
        />,
      );
    }
    bodies.push(
      <tbody key={virtual.key} ref={virtualizer.measureElement} data-index={virtual.index}>
        {props.row(item, virtual.index)}
      </tbody>,
    );
    reached = virtual.end;
  }
  const rest = virtualizer.getTotalSize() + headHeight - reached;
  if (rest > 0) {
    bodies.push(<Spacer key="rest" height={rest} columns={props.columns} />);
  }

  return (
    <div
      className="rows-in-view"
      ref={scrollRef}
      data-scroll-root=""
      // A link reached by the keyboard is scrolled clear of the headings over the rows.
      style={{ scrollPaddingBlockStart: headHeight }}
    >
      <table className={props.className} aria-rowcount={items.length + 1}>
        <caption className="sr-only">{props.caption}</caption>
        <thead ref={headRef}>{props.head}</thead>
        {bodies}
      </table>
    </div>
  );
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

/** The height of a row in pixels: 2.75rem, at whatever size the reader has set. */
function rowHeightInPixels(): number {
  const root = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  return Math.round((Number.isFinite(root) && root > 0 ? root : 16) * 2.75);
}
