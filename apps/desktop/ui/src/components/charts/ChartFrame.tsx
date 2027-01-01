// A chart's frame: its heading and a line under it, a switch between the chart and the same
// figures as a table, and, for two or more series, a legend. The table is the chart's twin,
// so no figure is only to be had by hovering. A chart that prints every figure itself, such
// as ranked bars, is its own table and needs no switch.

import { type ReactNode, useId, useState } from "react";
import { useT } from "../../i18n";
import { TableScroll } from "../TableScroll";

export interface LegendEntry {
  name: string;
  /** The series colour, as a CSS value. */
  color: string;
  /** Bars are keyed with a square, lines with a stroke, as each mark is drawn. */
  mark: "bar" | "line";
}

export function ChartFrame(props: {
  title: string;
  note?: string;
  legend?: readonly LegendEntry[];
  /** The same figures as a table, where the chart does not print them all. */
  table?: ReactNode;
  children: ReactNode;
}) {
  const t = useT();
  const titleId = useId();
  const [asTable, setAsTable] = useState(false);
  return (
    <figure className="chart" aria-labelledby={titleId}>
      <div className="chart-head">
        <div>
          <h2 id={titleId} className="chart-title">
            {props.title}
          </h2>
          {props.note && <p className="chart-note">{props.note}</p>}
        </div>
        {props.table !== undefined && (
          <fieldset className="segmented chart-switch">
            <legend className="sr-only">{t("chart.show", { chart: props.title })}</legend>
            <button type="button" aria-pressed={!asTable} onClick={() => setAsTable(false)}>
              {t("chart.chart")}
            </button>
            <button type="button" aria-pressed={asTable} onClick={() => setAsTable(true)}>
              {t("chart.table")}
            </button>
          </fieldset>
        )}
      </div>
      {!asTable && props.legend && props.legend.length >= 2 && (
        <ul className="chart-legend">
          {props.legend.map((entry) => (
            <li key={entry.name}>
              <span
                className={entry.mark === "bar" ? "chart-swatch" : "chart-key-line"}
                style={
                  entry.mark === "bar"
                    ? { background: entry.color }
                    : { borderTopColor: entry.color }
                }
                aria-hidden="true"
              />
              {entry.name}
            </li>
          ))}
        </ul>
      )}
      {asTable && props.table !== undefined ? (
        <TableScroll className="chart-table">{props.table}</TableScroll>
      ) : (
        props.children
      )}
    </figure>
  );
}
