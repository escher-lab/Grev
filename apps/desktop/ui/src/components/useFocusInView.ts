// Shows whole what the keyboard reaches. The browser scrolls only as far as it has to for some of it to
// be in sight, and not at all sideways for a button that the edge of a table's region cuts through. Of
// a field for several lines it shows the one that is typed in.

import { useEffect } from "react";

/** Used once, at the top of the app. */
export function useFocusInView(): void {
  useEffect(() => {
    // What the pointer has pressed must not move from under it.
    let isByKey = false;
    const onKeyDown = () => {
      isByKey = true;
    };
    const onPointerDown = () => {
      isByKey = false;
    };
    const onFocusIn = ({ target }: FocusEvent) => {
      // The rows of a long list are brought into sight by the list.
      if (isByKey && target instanceof HTMLElement && !target.matches("tr")) {
        target.scrollIntoView?.({ block: "nearest", inline: "nearest" });
      }
    };
    document.addEventListener("keydown", onKeyDown, true);
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("focusin", onFocusIn);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("focusin", onFocusIn);
    };
  }, []);
}
