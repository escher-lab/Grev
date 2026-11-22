// What a chart says about the mark the pointer or the keyboard is on: the figure first and
// strong, the series after it, keyed with a short stroke of the series colour. It repeats the
// mark's own words, which a screen reader hears from the mark, so it is hidden from one.

import type { CSSProperties } from "react";

export interface TipRow {
  name: string;
  color: string;
  shown: string;
}

export function ChartTip(props: {
  /** Where the mark is: its left and right edges within the plot, and the plot's width. */
  from: number;
  to: number;
  width: number;
  top: number;
  title: string;
  rows: readonly TipRow[];
}) {
  // Beside the mark, on whichever side has more room, so it never covers it.
  const onRight = (props.from + props.to) / 2 < props.width / 2;
  const style: CSSProperties = onRight
    ? { left: props.to + 8, top: props.top }
    : { right: props.width - props.from + 8, top: props.top };
  return (
    <div className="chart-tip" style={style} aria-hidden="true">
      <div className="chart-tip-head">{props.title}</div>
      {props.rows.map((row) => (
        <div key={row.name} className="chart-tip-row">
          <span className="chart-key-line" style={{ borderTopColor: row.color }} />
          <strong>{row.shown}</strong>
          <span className="chart-tip-name">{row.name}</span>
        </div>
      ))}
    </div>
  );
}
