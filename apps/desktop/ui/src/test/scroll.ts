// The test browser lays nothing out, so a list there does not scroll by itself.

import { fireEvent } from "@testing-library/react";

/** The height the test browser gives each row, as `setup.ts` says. */
const ROW_HEIGHT = 44;

/**
 * Lets the region a list scrolls in keep how far it was scrolled, whether a person or the list
 * itself scrolled it. Gives what scrolls it past so many rows, as a person would.
 */
export function letScroll(region: HTMLElement): (rows: number) => void {
  Object.assign(region, {
    scrollTo: ({ top = 0 }: ScrollToOptions) => {
      region.scrollTop = top;
    },
  });
  return (rows) => {
    region.scrollTop = ROW_HEIGHT * rows;
    fireEvent.scroll(region);
  };
}
