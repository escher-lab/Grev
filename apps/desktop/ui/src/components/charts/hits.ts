// The links laid over a chart, one for each mark or group of marks: the keyboard's way in,
// and the pointer's. The drawing beneath is only a picture; these say what each mark is.

import type { CSSProperties, KeyboardEvent } from "react";
import { stepped } from "./axis";

export interface HitAttributes {
  className: string;
  style: CSSProperties;
  tabIndex: number;
  "aria-label": string;
  "data-hit": number;
  onFocus: () => void;
  onBlur: () => void;
  onMouseEnter: () => void;
  onMouseLeave: () => void;
  onKeyDown: (event: KeyboardEvent<HTMLElement>) => void;
}

/**
 * The attributes for the link over mark `index` of `count`. One of them is reached with Tab;
 * the arrow keys, Home and End move between them, as in a data grid.
 */
export function hitAttributes(options: {
  index: number;
  count: number;
  label: string;
  style: CSSProperties;
  tabbable: boolean;
  onActive: (index: number | null) => void;
  onTabbable: (index: number) => void;
}): HitAttributes {
  const { index, count } = options;
  return {
    className: "chart-hit",
    style: options.style,
    tabIndex: options.tabbable ? 0 : -1,
    "aria-label": options.label,
    "data-hit": index,
    onFocus: () => {
      options.onActive(index);
      options.onTabbable(index);
    },
    onBlur: () => options.onActive(null),
    onMouseEnter: () => options.onActive(index),
    onMouseLeave: () => options.onActive(null),
    onKeyDown: (event) => {
      const next = stepped(event.key, index, count);
      if (next === null || next === index) {
        return;
      }
      event.preventDefault();
      options.onTabbable(next);
      event.currentTarget.parentElement
        ?.querySelector<HTMLElement>(`[data-hit="${next}"]`)
        ?.focus();
    },
  };
}
