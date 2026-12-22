// A tile: one headline figure, its name, a line about it, and perhaps its small trend. Tiles
// sit in `.tiles`, where they share their dividing lines.

import type { CommodityView } from "../engine";
import { Sparkline } from "./charts/Sparkline";
import { Figure } from "./Figure";

export function Tile(props: {
  label: string;
  amount: string;
  commodity: CommodityView;
  note?: string;
  /** What the amount leaves out, such as documents in other currencies, on a line of its own. */
  leftOut?: string;
  /** The same figure over the last months, oldest first, drawn small under it. */
  trend?: readonly number[];
}) {
  return (
    <div className="tile">
      <span className="label">{props.label}</span>
      <span className="value">
        <Figure amount={props.amount} commodity={props.commodity} withSymbol />
      </span>
      {props.note && <span className="sub">{props.note}</span>}
      {props.leftOut && <span className="sub">{props.leftOut}</span>}
      {props.trend && <Sparkline values={props.trend} />}
    </div>
  );
}
