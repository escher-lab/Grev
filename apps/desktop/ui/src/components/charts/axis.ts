// What charts share: the room they are given, their one value axis and its ticks.
//
// Figures reach a chart as decimal text and are drawn from numbers; what is read (labels,
// tooltips, tables) is always the text, so nothing shown is rounded by the drawing.

import { scaleLinear } from "d3-scale";
import { type RefObject, useLayoutEffect, useRef, useState } from "react";

/** The width an element is given, kept up to date as the window changes. */
export function useWidth<T extends HTMLElement>(fallback = 640): [RefObject<T | null>, number] {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(fallback);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) {
      return;
    }
    // Measured at once, so the first drawing fits; then kept up to date.
    const now = Math.floor(element.getBoundingClientRect().width);
    if (now > 0) {
      setWidth(now);
    }
    if (typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver((entries) => {
      const seen = entries[0]?.contentRect.width ?? 0;
      if (seen > 0) {
        setWidth(Math.floor(seen));
      }
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return [ref, width];
}

/**
 * One value axis over the values, with three to five clean ticks. Bars grow from nought, so
 * their axis always holds it; a line's need not.
 */
export function valueAxis(
  values: readonly number[],
  top: number,
  bottom: number,
  fromNought: boolean,
) {
  let least = values.length > 0 ? Math.min(...values) : 0;
  let most = values.length > 0 ? Math.max(...values) : 0;
  if (fromNought) {
    least = Math.min(0, least);
    most = Math.max(0, most);
  }
  if (least === most) {
    // A flat line or no figures: an axis around the one value.
    least -= least === 0 ? 0 : Math.abs(least) * 0.1;
    most += most === 0 ? 1 : Math.abs(most) * 0.1;
  }
  const scale = scaleLinear().domain([least, most]).range([bottom, top]).nice(4);
  // Where there is nothing but nought, as in a new book, a line for any other figure says nothing.
  const ticks = values.every((value) => value === 0) ? [0] : scale.ticks(4);
  return { scale, ticks };
}

/**
 * A tick's words, one way for the whole axis: in full below ten thousand, and short from there (10K,
 * 1.65M) where two decimals say it all. A tick is never rounded, or lines apart would read alike.
 */
export function tickWords(ticks: readonly number[], locale: string): (value: number) => string {
  const written = (options: Intl.NumberFormatOptions) => new Intl.NumberFormat(locale, options);
  const short = written({ notation: "compact", maximumFractionDigits: 2 });
  const exact = written({ notation: "compact", maximumFractionDigits: 9 });
  if (
    ticks.some((tick) => Math.abs(tick) >= 10_000) &&
    ticks.every((tick) => short.format(tick) === exact.format(tick))
  ) {
    return (value) => short.format(value);
  }
  const inParts = ticks.some((tick) => !Number.isInteger(tick));
  const full = written({ minimumFractionDigits: inParts ? 2 : 0, maximumFractionDigits: 9 });
  return (value) => full.format(value);
}

/** How wide text comes out at the axis's 14px, near enough to leave it room. */
export function textWidth(text: string): number {
  return Math.ceil(text.length * 8.2);
}

/** A name under the axis, and where its middle goes. */
export interface NameBelow {
  index: number;
  label: string;
  x: number;
}

/**
 * The names under the axis: every one where they fit side by side, otherwise every second or third,
 * always keeping the latest. One that would run past the edge of the chart is moved in. With `all`,
 * every name there is, for points named only where a month or a year begins.
 */
export function namesBelow(
  labels: readonly string[],
  middleOf: (index: number) => number,
  width: number,
  all = false,
): NameBelow[] {
  const last = labels.length - 1;
  const names = labels.map((label, index) => {
    const half = textWidth(label) / 2;
    return { index, label, x: Math.max(half, Math.min(middleOf(index), width - half)) };
  });
  // The latest moves towards the one before it, which needs that much more room.
  const moved = middleOf(last) - (names[last]?.x ?? 0);
  const widest = Math.max(0, ...labels.map(textWidth));
  const step = last > 0 ? (middleOf(last) - middleOf(0)) / last : width;
  const every = all ? 1 : Math.max(1, Math.ceil((widest + 8 + moved) / Math.max(0.01, step)));
  return names.filter(({ index, label }) => label !== "" && (last - index) % every === 0);
}

/** Decimal text as a number, for drawing only. */
export function drawn(figure: string): number {
  const value = Number(figure);
  return Number.isFinite(value) ? value : 0;
}

/** Moves the keyboard between a chart's marks: arrows step, Home and End jump. */
export function stepped(key: string, at: number, count: number): number | null {
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
      return Math.min(count - 1, at + 1);
    case "ArrowLeft":
    case "ArrowUp":
      return Math.max(0, at - 1);
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}
