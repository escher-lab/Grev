// The rows of a long list, each as tall as its words need, so that nothing in it is cut short.
// Only those near the screen are drawn, so ten thousand scroll as easily as ten: the inbox, a
// register, a reconciliation, the documents and those to review.
//
// What rows of different heights bring with them is worked out here, once for every list: how far
// Page Up and Page Down go, and that the row last gone to stays whole in sight as words arrive.

import {
  defaultRangeExtractor,
  elementScroll,
  measureElement,
  type Range,
  useVirtualizer,
  type Virtualizer,
} from "@tanstack/react-virtual";
import {
  type RefObject,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
} from "react";

/** The height of a row of one line, in rem. */
const ROW = 2.75;

export interface GrowingRows<Row extends Element> {
  virtualizer: Virtualizer<HTMLDivElement, Row>;
  /** How tall the headings over the rows are. */
  headHeight: number;
  /** Brings a row into sight. It stays there as it and the rows around it grow, until the list is
   * scrolled by hand or another row is held. */
  show(index: number, align?: "auto" | "end"): void;
  /** Brings a row into sight, as `show` does, and gives it the focus once it is drawn. */
  goTo(index: number): void;
  /** Keeps a row in sight where it is, as when it is clicked. Null lets go of the one held. */
  hold(index: number | null): void;
  /** Whether a row is about to have the focus. */
  isGoing(): boolean;
  /** The furthest row that fits on screen with another, down or up from it. */
  screenfulFrom(index: number, step: 1 | -1): number;
}

export function useGrowingRows<Row extends Element>(list: {
  count: number;
  /** The region the rows scroll in. */
  scrollRef: RefObject<HTMLDivElement | null>;
  /** The headings over the rows, if there are any. They stay in sight. */
  headRef?: RefObject<HTMLTableSectionElement | null>;
  /** The least height a row has, in rem, if not a line's. */
  least?: number;
  /** Rows that stay drawn however far the list is scrolled: the one with the cursor, so focus
   * never falls out of the list, and any being changed. */
  kept: readonly (number | null)[];
  /** What tells a row apart, if not its place. Give a function that stays the same from one
   * drawing to the next. */
  getItemKey?: (index: number) => string | number;
  /** Whether a row brings itself into sight as it grows, as an editor does. */
  minds?: (index: number) => boolean;
}): GrowingRows<Row> {
  const { count, scrollRef, headRef } = list;
  const [rowHeight] = useState(() => remInPixels(list.least ?? ROW));
  const [headHeight, setHeadHeight] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: the headings are drawn once.
  useLayoutEffect(() => {
    setHeadHeight(headRef?.current?.offsetHeight ?? 0);
  }, []);

  // A screenful more is drawn on each side, so that Page Up and Page Down know how tall the rows
  // they pass are.
  const kept = list.kept.filter((index): index is number => index !== null);
  const keptKey = kept.join(",");
  // biome-ignore lint/correctness/useExhaustiveDependencies: keptKey stands for kept.
  const rangeExtractor = useCallback(
    (range: Range) => {
      const overscan = Math.ceil((scrollRef.current?.clientHeight ?? 0) / rowHeight);
      const indexes = new Set(defaultRangeExtractor({ ...range, overscan }));
      for (const index of kept) {
        if (index >= 0 && index < range.count) {
          indexes.add(index);
        }
      }
      return [...indexes].sort((a, b) => a - b);
    },
    [keptKey, rowHeight],
  );
  // Where the list last scrolled itself, to show a row or as those above it grew.
  const wentTo = useRef<number | null>(null);
  const scrollToFn = useCallback(
    (
      offset: number,
      options: Parameters<typeof elementScroll>[1],
      instance: Virtualizer<HTMLDivElement, Row>,
    ) => {
      elementScroll(offset, options, instance);
      wentTo.current = instance.scrollElement?.scrollTop ?? null;
    },
    [],
  );
  const virtualizer = useVirtualizer<HTMLDivElement, Row>({
    count,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    measureElement: exactHeight,
    scrollMargin: headHeight,
    scrollPaddingStart: headHeight,
    scrollToFn,
    rangeExtractor,
    ...(list.getItemKey ? { getItemKey: list.getItemKey } : {}),
  });

  // --- the row held in sight ------------------------------------------------------------

  const held = useRef<{ index: number; start: number; end: number } | null>(null);
  const going = useRef<number | null>(null);
  const minds = useRef(list.minds);
  minds.current = list.minds;

  // Another hand on the list lets the row go: a wheel, a finger, a press on the scroll bar (which
  // is the region's own, and no row's) or the wheel's own button.
  useEffect(() => {
    const region = scrollRef.current;
    const letGo = () => {
      held.current = null;
    };
    const press = (event: PointerEvent) => {
      if (event.target === region || event.button === 1) {
        letGo();
      }
    };
    // A key, a search of the page and a screen reader scroll it with none of those. It is then
    // where it did not go by itself, and the row is out of sight.
    const scrolled = () => {
      const row = held.current && virtualizer.measurementsCache[held.current.index];
      if (!region || !row || Math.abs(region.scrollTop - (wentTo.current ?? 0)) < 1) {
        return;
      }
      const top = region.scrollTop + virtualizer.options.scrollMargin;
      const bottom = region.scrollTop + region.clientHeight;
      if (row.start < top - 1 || row.end > bottom + 1) {
        letGo();
      }
    };
    region?.addEventListener("wheel", letGo, { passive: true });
    region?.addEventListener("touchmove", letGo, { passive: true });
    region?.addEventListener("pointerdown", press);
    region?.addEventListener("scroll", scrolled, { passive: true });
    return () => {
      region?.removeEventListener("wheel", letGo);
      region?.removeEventListener("touchmove", letGo);
      region?.removeEventListener("pointerdown", press);
      region?.removeEventListener("scroll", scrolled);
    };
  }, [virtualizer, scrollRef]);

  // The row gone to may be drawn already, with nothing else to draw.
  const [, drawAgain] = useReducer((times: number) => times + 1, 0);
  const moves = useMemo(() => {
    const hold = (index: number | null) => {
      const row = index === null ? undefined : virtualizer.measurementsCache[index];
      held.current = row ? { index: row.index, start: row.start, end: row.end } : null;
    };
    const show = (index: number, align: "auto" | "end" = "auto") => {
      virtualizer.scrollToIndex(index, { align });
      hold(index);
    };
    return {
      hold,
      show,
      goTo: (index: number) => {
        going.current = index;
        show(index);
        drawAgain();
      },
      isGoing: () => going.current !== null,
      screenfulFrom: (index: number, step: 1 | -1) => {
        const room = (scrollRef.current?.clientHeight ?? 0) - virtualizer.options.scrollMargin;
        const rows = virtualizer.measurementsCache;
        const fits = (other: number) => {
          const first = rows[Math.min(index, other)];
          const last = rows[Math.max(index, other)];
          return first !== undefined && last !== undefined && last.end - first.start <= room;
        };
        let furthest = index + step;
        while (fits(furthest + step)) {
          furthest += step;
        }
        return furthest;
      },
    };
  }, [virtualizer, scrollRef]);

  // After every drawing: the row held follows its place, and one asked for takes the focus once
  // it is there.
  useLayoutEffect(() => {
    const before = held.current;
    const row = before ? virtualizer.measurementsCache[before.index] : undefined;
    if (before && row) {
      const moved = row.start !== before.start;
      const grew = row.end - row.start !== before.end - before.start;
      if (moved || (grew && !minds.current?.(row.index))) {
        moves.show(row.index);
      } else if (grew) {
        moves.hold(row.index);
      }
    }
    const wanted =
      going.current === null
        ? null
        : scrollRef.current?.querySelector<HTMLElement>(`tr[data-row-index="${going.current}"]`);
    if (wanted) {
      going.current = null;
      wanted.focus({ preventScroll: true });
    }
  });

  return { virtualizer, headHeight, ...moves };
}

/**
 * A row's height, with the fraction of a pixel that wrapped words give it. Were it rounded, as
 * the list does by itself, the fractions would add up over many rows, and a row scrolled to would
 * stop a little out of sight.
 */
const exactHeight: typeof measureElement = (element, entry, instance) =>
  entry?.borderBoxSize[0]?.blockSize ?? measureElement(element, entry, instance);

/** A length in pixels, at whatever size the reader has set. */
export function remInPixels(rem: number): number {
  const root = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  return Math.round((Number.isFinite(root) && root > 0 ? root : 16) * rem);
}
