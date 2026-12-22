// Shows a list from its top when it becomes another list. A list that scrolls in a region of its
// own keeps how far it was scrolled when what it lists changes. A search made from the end of a
// long list would then open at the end of what it found, with the newest out of sight above.
//
// `list` is everything that says what is listed: the search, the kind, the state. While those
// stay the same the list stays where it is, as when another page of it arrives, or a change to
// the book adds a row or takes one away.

import { hashKey } from "@tanstack/react-query";
import { useLayoutEffect, useRef } from "react";

export function useNewListFromTop(list: readonly unknown[], toTop: () => void): void {
  const name = hashKey(list);
  const shown = useRef(name);
  useLayoutEffect(() => {
    if (shown.current !== name) {
      shown.current = name;
      toTop();
    }
  });
}
