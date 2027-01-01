// Where the keyboard goes when what had the focus in a part of a page goes, and the part itself stays:
// to the row that takes a deleted one's place, or to the next document to review. The part says it
// here, and `useFocusKeeper` asks it before it falls back on a heading.

import { type RefCallback, useCallback, useRef } from "react";

const parts = new WeakMap<Element, () => boolean>();

/**
 * Gives the ref for the element that holds the part. `find` gives the focus its next place there and
 * says true, or says false and leaves it to go to a heading, as it does elsewhere.
 */
export function useNextPlace(find: () => boolean): RefCallback<Element> {
  const latest = useRef(find);
  latest.current = find;
  return useCallback((element: Element | null) => {
    if (element === null) {
      return;
    }
    parts.set(element, () => latest.current());
    return () => {
      parts.delete(element);
    };
  }, []);
}

/** The nearest part around something that says where the keyboard goes next. */
export function partAround(element: Element): Element | null {
  let at: Element | null = element;
  while (at !== null && !parts.has(at)) {
    at = at.parentElement;
  }
  return at;
}

/** Has a part give the focus its next place. False where it leaves that to others. */
export function findNextPlace(part: Element): boolean {
  return parts.get(part)?.() ?? false;
}
