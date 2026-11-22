// Ranked bars: the largest first, each a row with its name, a bar from the same baseline and
// its figure at the tip, in one hue. Past eight, the rest fold into one row, in the muted
// grey. Each row is a list item that can open what lies behind it, so the list is its own
// table: every figure is printed, none waits on a pointer.

import type { ReactNode } from "react";
import { drawn } from "./axis";

export interface RankedItem {
  key: string;
  name: string;
  /** The figure as decimal text, and as the screen writes it. */
  value: string;
  shown: string;
}

/** The most rows before the rest fold into one. */
export const MOST_RANKED = 8;

export function RankedBars(props: {
  label: string;
  items: readonly RankedItem[];
  /** The row for the rest, past the largest eight, if there are more. */
  rest?: RankedItem;
  /** Wraps a row's insides in its link. */
  renderLink: (item: RankedItem, inside: ReactNode) => ReactNode;
}) {
  const shownItems = props.rest ? [...props.items, props.rest] : props.items;
  const largest = Math.max(...shownItems.map((item) => drawn(item.value)), 0) || 1;
  const inside = (item: RankedItem) => (
    <>
      <span className="ranked-name">{item.name}</span>
      <span className="ranked-bar" aria-hidden="true">
        <span style={{ inlineSize: `${Math.max(0, (drawn(item.value) / largest) * 100)}%` }} />
      </span>
      <span className="ranked-figure num">{item.shown}</span>
    </>
  );
  return (
    <ol className="ranked" aria-label={props.label}>
      {props.items.map((item) => (
        <li key={item.key}>{props.renderLink(item, inside(item))}</li>
      ))}
      {props.rest && <li className="ranked-row ranked-rest">{inside(props.rest)}</li>}
    </ol>
  );
}
