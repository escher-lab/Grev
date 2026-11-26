// One figure over time as a line: 2px, its latest value labelled at its end beside an 8px dot
// ringed in the surface colour. A line need not start from nought, so its one axis spans the
// figures. A crosshair finds the point the pointer or the keyboard is on, and a link over each
// point carries its figure in words and opens what lies behind it.

import { scalePoint } from "d3-scale";
import { line } from "d3-shape";
import { type ReactNode, useState } from "react";
import { drawn, textWidth, tickWords, useWidth, valueAxis } from "./axis";
import { ChartTip } from "./ChartTip";
import { type HitAttributes, hitAttributes } from "./hits";

export interface LinePoint {
  key: string;
  /** Under the axis, short: Nov. */
  label: string;
  /** In full, for the tooltip: 30 November 2026. */
  words: string;
  /** The figure as decimal text, and as the screen writes it. */
  value: string;
  shown: string;
}

const PLOT = 240;
const UNDER = 32;
/** Room above the plot for the label at the line's end. */
const TOP = 28;

export function LineChart(props: {
  name: string;
  color: string;
  points: readonly LinePoint[];
  locale: string;
  /**
   * `spaced`, the default: every few labels, as many as fit. `given`: every label that is not
   * empty, for points labelled only where a month or a year begins.
   */
  labels?: "spaced" | "given";
  describe: (point: LinePoint) => string;
  renderHit: (point: LinePoint, attributes: HitAttributes) => ReactNode;
}) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const [active, setActive] = useState<number | null>(null);
  const [chosen, setTabbable] = useState(props.points.length - 1);
  // The mark Tab reaches: the one last moved to, or the latest where there are fewer now.
  const tabbable = Math.min(chosen, props.points.length - 1);

  const bottom = TOP + PLOT;
  const { scale: y, ticks } = valueAxis(
    props.points.map((point) => drawn(point.value)),
    TOP,
    bottom,
    false,
  );
  const words = tickWords(ticks, props.locale);
  const left = Math.max(...ticks.map((tick) => textWidth(words(tick)))) + 12;
  const right = Math.max(left + 1, width - 8);
  const x = scalePoint<string>()
    .domain(props.points.map((point) => point.key))
    .range([left, right])
    .padding(0.5);
  const step = x.step();
  const at = (key: string) => x(key) ?? left;
  const yOf = (point: LinePoint) => y(drawn(point.value));
  const path =
    line<LinePoint>()
      .x((point) => at(point.key))
      .y(yOf)(props.points as LinePoint[]) ?? "";
  const widest = Math.max(...props.points.map((point) => textWidth(point.label)));
  const every = Math.max(1, Math.ceil((widest + 8) / Math.max(1, step)));
  const lastIndex = props.points.length - 1;
  const last = props.points[lastIndex];
  const shown = active === null ? undefined : props.points[active];

  return (
    <div className="chart-plot" ref={ref}>
      <svg width={width} height={bottom + UNDER} aria-hidden="true" focusable="false">
        {ticks.map((tick) => (
          <g key={tick}>
            <line
              className={tick === 0 ? "chart-baseline" : "chart-grid"}
              x1={left}
              x2={right}
              y1={Math.round(y(tick)) + 0.5}
              y2={Math.round(y(tick)) + 0.5}
            />
            <text className="chart-axis-text" x={left - 8} y={y(tick)} dy="0.32em" textAnchor="end">
              {words(tick)}
            </text>
          </g>
        ))}
        {props.points.map(
          (point, index) =>
            point.label !== "" &&
            (props.labels === "given" || (lastIndex - index) % every === 0) && (
              <text
                key={point.key}
                className="chart-axis-text"
                x={at(point.key)}
                y={bottom + 22}
                textAnchor="middle"
              >
                {point.label}
              </text>
            ),
        )}
        {shown && (
          <line
            className="chart-cross"
            x1={Math.round(at(shown.key)) + 0.5}
            x2={Math.round(at(shown.key)) + 0.5}
            y1={TOP}
            y2={bottom}
          />
        )}
        <path className="chart-line" d={path} stroke={props.color} />
        {shown && shown !== last && (
          <circle
            className="chart-dot"
            cx={at(shown.key)}
            cy={yOf(shown)}
            r={4}
            fill={props.color}
          />
        )}
        {last && (
          <>
            <circle
              className="chart-dot"
              cx={at(last.key)}
              cy={yOf(last)}
              r={4}
              fill={props.color}
            />
            <text className="chart-end-label" x={at(last.key)} y={yOf(last) - 12} textAnchor="end">
              {last.shown}
            </text>
          </>
        )}
      </svg>
      <div className="chart-hits">
        {props.points.map((point, index) =>
          props.renderHit(
            point,
            hitAttributes({
              index,
              count: props.points.length,
              label: props.describe(point),
              style: {
                left: at(point.key) - step / 2,
                top: TOP,
                width: Math.max(24, step),
                height: PLOT,
              },
              tabbable: index === tabbable,
              onActive: setActive,
              onTabbable: setTabbable,
            }),
          ),
        )}
      </div>
      {shown && (
        <ChartTip
          from={at(shown.key) - 6}
          to={at(shown.key) + 6}
          width={width}
          top={TOP}
          title={shown.words}
          rows={[{ name: props.name, color: props.color, shown: shown.shown }]}
        />
      )}
    </div>
  );
}
