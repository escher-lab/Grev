// A tile's small trend: the same figure over the last months as a 2px line, the latest point
// marked. The tile's figure and words say what it shows, so the line itself is a picture.

import { line } from "d3-shape";

const WIDTH = 120;
const HEIGHT = 32;
const PAD = 5;

export function Sparkline(props: { values: readonly number[] }) {
  const values = props.values;
  if (values.length < 2) {
    return null;
  }
  const least = Math.min(...values);
  const most = Math.max(...values);
  const spread = most - least || 1;
  const x = (index: number) => PAD + (index * (WIDTH - 2 * PAD)) / (values.length - 1);
  const y = (value: number) => PAD + ((most - value) * (HEIGHT - 2 * PAD)) / spread;
  const path =
    line<number>()
      .x((_, index) => x(index))
      .y((value) => y(value))(values as number[]) ?? "";
  const lastIndex = values.length - 1;
  return (
    <svg
      className="spark"
      width={WIDTH}
      height={HEIGHT}
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      aria-hidden="true"
      focusable="false"
    >
      <path className="chart-line spark-line" d={path} />
      <circle
        className="chart-dot spark-dot"
        cx={x(lastIndex)}
        cy={y(values[lastIndex] ?? 0)}
        r={4}
      />
    </svg>
  );
}
