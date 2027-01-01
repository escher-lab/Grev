// A table that may be wider than the window, in a region of its own that scrolls sideways. The
// keyboard reaches the region by what can be pressed in the table, or else by the region itself, which
// is then named after the table: so every table has a caption or a label.

import type { ReactNode } from "react";
import { useScrollStop } from "./useScrollStop";

export function TableScroll(props: { className?: string; children: ReactNode }) {
  const stop = useScrollStop();
  return (
    <div className={props.className ? `table-scroll ${props.className}` : "table-scroll"} {...stop}>
      {props.children}
    </div>
  );
}
