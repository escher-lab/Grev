// A region that scrolls is worked with the arrow keys while something in it has the focus. One that
// holds nothing to press, such as a drawer that only says something or a table of figures, has to take
// the focus itself. It does so while there is more of it than shows, and then has a name to be read out.

import { useCallback, useState } from "react";

/** What takes the focus as Tab is pressed. */
const STOPS =
  'a[href], button:enabled, input:enabled, select:enabled, textarea:enabled, summary, [tabindex="0"]';

/**
 * To be spread over the region. `name` says what is in it; a region without one is named after the
 * table that it holds.
 */
export function useScrollStop(name?: string) {
  // What the table in it is called, or null while the region is no stop.
  const [table, setTable] = useState<string | null>(null);
  const ref = useCallback((region: HTMLElement | null) => {
    if (region === null || typeof ResizeObserver === "undefined") {
      return undefined;
    }
    const look = () => {
      // It would lose the focus with the stop.
      if (document.activeElement === region) {
        return;
      }
      const isMore =
        region.scrollHeight > region.clientHeight + 1 ||
        region.scrollWidth > region.clientWidth + 1;
      setTable(isMore && region.querySelector(STOPS) === null ? nameOfTable(region) : null);
    };
    // The first is told of the region's size at once.
    const sizes = new ResizeObserver(look);
    sizes.observe(region);
    const contents = new MutationObserver(look);
    contents.observe(region, { childList: true, subtree: true });
    return () => {
      sizes.disconnect();
      contents.disconnect();
    };
  }, []);
  return table === null
    ? { ref }
    : { ref, tabIndex: 0, role: "group", "aria-label": name ?? table };
}

function nameOfTable(region: HTMLElement): string {
  const table = region.querySelector("table");
  return table?.caption?.textContent ?? table?.getAttribute("aria-label") ?? "";
}
