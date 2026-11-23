// Columns over time: for each period, a column for each series side by side, growing from one
// baseline on one value axis. Columns are at most 24px wide with a 2px gap of the surface
// between neighbours, square at the baseline and rounded 4px at their data end. A link over
// each period carries its figures in words and opens what lies behind them.

import { scaleBand } from "d3-scale";
import { type ReactNode, useState } from "react";
import { drawn, textWidth, tickWords, useWidth, valueAxis } from "./axis";
import { ChartTip } from "./ChartTip";
import { type HitAttributes, hitAttributes } from "./hits";

export interface ColumnSeries {
  name: string;
  /** Its colour, as a CSS value. */
  color: string;
}

export interface ColumnGroup {
  key: string;
  /** Under the axis, short: Nov. */
  label: string;
  /** In full, for the tooltip: November 2026. */
  words: string;
  /** One figure for each series: as decimal text, and as the screen writes it. */
  figures: readonly { value: string; shown: string }[];
}

/** The plot's height, the room under it for the periods' names, and above it. */
const PLOT = 240;
const UNDER = 32;
const TOP = 12;
const WIDEST = 24;
const GAP = 2;
const ROUND = 4;

/** A column's outline: square at the baseline, its data end rounded. */
function columnPath(x: number, width: number, base: number, end: number): string {
  const height = Math.abs(base - end);
  if (height < 0.5) {
    return "";
  }
  const r = Math.min(ROUND, width / 2, height);
  const turn = end < base ? r : -r;
  return [
    `M${x},${base}`,
    `V${end + turn}`,
    `Q${x},${end} ${x + r},${end}`,
    `H${x + width - r}`,
    `Q${x + width},${end} ${x + width},${end + turn}`,
    `V${base}`,
    "Z",
  ].join("");
}

export function ColumnChart(props: {
  series: readonly ColumnSeries[];
  groups: readonly ColumnGroup[];
  locale: string;
  /** A period's figures in words, for its link: "November 2026: income 3,000.00…". */
  describe: (group: ColumnGroup) => string;
  /** Draws a period's link over the chart, with the attributes given. */
  renderHit: (group: ColumnGroup, attributes: HitAttributes) => ReactNode;
}) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const [active, setActive] = useState<number | null>(null);
  const [chosen, setTabbable] = useState(props.groups.length - 1);
  // The mark Tab reaches: the one last moved to, or the latest where there are fewer now.
  const tabbable = Math.min(chosen, props.groups.length - 1);

  const bottom = TOP + PLOT;
  const values = props.groups.flatMap((group) => group.figures.map((f) => drawn(f.value)));
  const { scale: y, ticks } = valueAxis(values, TOP, bottom, true);
  const words = tickWords(ticks, props.locale);
  const left = Math.max(...ticks.map((tick) => textWidth(words(tick)))) + 12;
  const right = Math.max(left + 1, width - 4);
  const x = scaleBand<string>()
    .domain(props.groups.map((group) => group.key))
    .range([left, right])
    .paddingInner(0.25)
    .paddingOuter(0.1);
  const band = x.bandwidth();
  const count = Math.max(1, props.series.length);
  const column = Math.max(2, Math.min(WIDEST, (band - GAP * (count - 1)) / count));
  const span = column * count + GAP * (count - 1);
  // Every period's name where they fit side by side, otherwise every second or third, always
  // keeping the latest.
  const widest = Math.max(...props.groups.map((group) => textWidth(group.label)));
  const every = Math.max(1, Math.ceil((widest + 8) / Math.max(1, x.step())));
  const last = props.groups.length - 1;
  const base = Math.round(y(0)) + 0.5;
  const at = (key: string) => x(key) ?? left;

  const shown = active === null ? undefined : props.groups[active];
  return (
    <div className="chart-plot" ref={ref}>
      <svg width={width} height={bottom + UNDER} aria-hidden="true" focusable="false">
        {ticks.map((tick) => (
          <g key={tick}>
            {tick !== 0 && (
              <line
                className="chart-grid"
                x1={left}
                x2={right}
                y1={Math.round(y(tick)) + 0.5}
                y2={Math.round(y(tick)) + 0.5}
              />
            )}
            <text className="chart-axis-text" x={left - 8} y={y(tick)} dy="0.32em" textAnchor="end">
              {words(tick)}
            </text>
          </g>
        ))}
        {props.groups.map((group, index) => {
          const start = at(group.key) + (band - span) / 2;
          return (
            <g key={group.key}>
              {active === index && (
                <rect className="chart-band" x={at(group.key)} y={TOP} width={band} height={PLOT} />
              )}
              {group.figures.map((figure, series) => {
                const path = columnPath(
                  start + series * (column + GAP),
                  column,
                  base,
                  y(drawn(figure.value)),
                );
                return (
                  path && (
                    <path
                      key={props.series[series]?.name ?? series}
                      d={path}
                      fill={props.series[series]?.color}
                    />
                  )
                );
              })}
              {(last - index) % every === 0 && (
                <text
                  className="chart-axis-text"
                  x={at(group.key) + band / 2}
                  y={bottom + 22}
                  textAnchor="middle"
                >
                  {group.label}
                </text>
              )}
            </g>
          );
        })}
        <line className="chart-baseline" x1={left} x2={right} y1={base} y2={base} />
      </svg>
      <div className="chart-hits">
        {props.groups.map((group, index) =>
          props.renderHit(
            group,
            hitAttributes({
              index,
              count: props.groups.length,
              label: props.describe(group),
              style: { left: at(group.key), top: TOP, width: band, height: PLOT },
              tabbable: index === tabbable,
              onActive: setActive,
              onTabbable: setTabbable,
            }),
          ),
        )}
      </div>
      {shown && (
        <ChartTip
          from={at(shown.key)}
          to={at(shown.key) + band}
          width={width}
          top={TOP}
          title={shown.words}
          rows={props.series.map((series, index) => ({
            name: series.name,
            color: series.color,
            shown: shown.figures[index]?.shown ?? "",
          }))}
        />
      )}
    </div>
  );
}
