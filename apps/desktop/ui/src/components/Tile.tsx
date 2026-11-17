// A tile: one headline figure, its name, and a line about it. Tiles sit in `.tiles`,
// where they share their dividing lines.

import type { CommodityView } from "../engine";
import { Figure } from "./Figure";

export function Tile(props: {
  label: string;
  amount: string;
  commodity: CommodityView;
  note?: string;
}) {
  return (
    <div className="tile">
      <span className="label">{props.label}</span>
      <span className="value">
        <Figure amount={props.amount} commodity={props.commodity} withSymbol />
      </span>
      {props.note && <span className="sub">{props.note}</span>}
    </div>
  );
}
