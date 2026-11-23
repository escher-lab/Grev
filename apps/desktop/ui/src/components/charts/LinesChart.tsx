// Several figures over the same periods as lines, one hue each in the chart colours' order:
// 2px lines on one value axis, each ending in an 8px dot ringed in the surface colour. With
// several lines the legend names them, so no line carries a label of its own. A crosshair finds
// the period the pointer or the keyboard is on, and the tooltip gives every line's figure there,
// largest first. A link over each period carries its figures in words and opens what lies
// behind them.

import { scalePoint } from "d3-scale";
import { line } from "d3-shape";
import { type ReactNode, useState } from "react";
import { drawn, textWidth, tickWords, useWidth, valueAxis } from "./axis";
import { ChartTip } from "./ChartTip";
import { type HitAttributes, hitAttributes } from "./hits";

export interface LineStep {
  key: string;
  /** Under the axis, short: Nov. */
  label: string;
  /** In full, for the tooltip: November 2026. */
  words: string;
}

export interface LineSeries {
  name: string;
  /** Its colour, as a CSS value. */
  color: string;
  /** One for each period: the figure as decimal text, and as the screen writes it. */
  figures: readonly { value: string; shown: string }[];
}

const PLOT = 240;
const UNDER = 32;
const TOP = 16;

export function LinesChart(props: {
  steps: readonly LineStep[];
  series: readonly LineSeries[];
  locale: string;
  /** A period's figures in words, for its link. */
  describe: (step: LineStep, index: number) => string;
  /** Draws a period's link over the chart, with the attributes given. */
  renderHit: (step: LineStep, index: number, attributes: HitAttributes) => ReactNode;
}) {
  const [ref, width] = useWidth<HTMLDivElement>();
  const [active, setActive] = useState<number | null>(null);
  const [chosen, setTabbable] = useState(props.steps.length - 1);
  // The mark Tab reaches: the one last moved to, or the latest where there are fewer now.
  const tabbable = Math.min(chosen, props.steps.length - 1);

  const bottom = TOP + PLOT;
  const values = props.series.flatMap((series) =>
    series.figures.map((figure) => drawn(figure.value)),
  );
  const { scale: y, ticks } = valueAxis(values, TOP, bottom, true);
  const words = tickWords(ticks, props.locale);
  const left = Math.max(...ticks.map((tick) => textWidth(words(tick)))) + 12;
  const right = Math.max(left + 1, width - 12);
  const x = scalePoint<string>()
    .domain(props.steps.map((step) => step.key))
    .range([left, right])
    .padding(0.5);
  const step = x.step();
  const at = (index: number) => x(props.steps[index]?.key ?? "") ?? left;
  const widest = Math.max(...props.steps.map((one) => textWidth(one.label)));
  const every = Math.max(1, Math.ceil((widest + 8) / Math.max(1, step)));
  const lastIndex = props.steps.length - 1;
  const shown = active === null ? undefined : props.steps[active];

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
        {props.steps.map(
          (one, index) =>
            (lastIndex - index) % every === 0 && (
              <text
                key={one.key}
                className="chart-axis-text"
                x={at(index)}
                y={bottom + 22}
                textAnchor="middle"
              >
                {one.label}
              </text>
            ),
        )}
        {active !== null && (
          <line
            className="chart-cross"
            x1={Math.round(at(active)) + 0.5}
            x2={Math.round(at(active)) + 0.5}
            y1={TOP}
            y2={bottom}
          />
        )}
        {props.series.map((series) => {
          const path =
            line<{ value: string }>()
              .x((_, index) => at(index))
              .y((figure) => y(drawn(figure.value)))(
              series.figures as { value: string; shown: string }[],
            ) ?? "";
          const end = series.figures[lastIndex];
          const dotAt = active ?? lastIndex;
          const dot = series.figures[dotAt];
          return (
            <g key={series.name}>
              <path className="chart-line" d={path} stroke={series.color} />
              {end && (
                <circle
                  className="chart-dot"
                  cx={at(lastIndex)}
                  cy={y(drawn(end.value))}
                  r={4}
                  fill={series.color}
                />
              )}
              {active !== null && active !== lastIndex && dot && (
                <circle
                  className="chart-dot"
                  cx={at(dotAt)}
                  cy={y(drawn(dot.value))}
                  r={4}
                  fill={series.color}
                />
              )}
            </g>
          );
        })}
      </svg>
      <div className="chart-hits">
        {props.steps.map((one, index) =>
          props.renderHit(
            one,
            index,
            hitAttributes({
              index,
              count: props.steps.length,
              label: props.describe(one, index),
              style: {
                left: at(index) - step / 2,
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
      {shown && active !== null && (
        <ChartTip
          from={at(active) - 6}
          to={at(active) + 6}
          width={width}
          top={TOP}
          title={shown.words}
          rows={[...props.series]
            .map((series) => ({
              name: series.name,
              color: series.color,
              shown: series.figures[active]?.shown ?? "",
              value: drawn(series.figures[active]?.value ?? "0"),
            }))
            .sort((a, b) => b.value - a.value)
            .map(({ name, color, shown: figure }) => ({ name, color, shown: figure }))}
        />
      )}
    </div>
  );
}
