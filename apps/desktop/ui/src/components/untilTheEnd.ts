// A button that goes on until there is no further to go, such as the one for a document's next page.

import { oneAtATime } from "./oneAtATime";

/**
 * What to give such a button. At the end it looks switched off and does nothing, but it keeps the
 * focus: whoever got there by keyboard is still at their place.
 */
export function untilTheEnd(isAtEnd: boolean, go: () => void) {
  return { ...oneAtATime(isAtEnd, go), "data-end": isAtEnd || undefined } as const;
}
