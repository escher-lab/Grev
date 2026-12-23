// The test browser lays nothing out, so a list there does not scroll by itself, and no row's
// words make it taller.

import { act, fireEvent } from "@testing-library/react";
import { onTestFinished, vi } from "vitest";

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

/**
 * Lets every list scroll itself from its first drawing on, and be told so a moment later, as a
 * browser tells it, until the test ends. `height` gives how tall all of a list's rows are.
 */
export function letListsScroll(height: () => number) {
  Object.defineProperties(HTMLElement.prototype, {
    scrollTo: {
      configurable: true,
      value(this: HTMLElement, { top = 0 }: ScrollToOptions) {
        this.scrollTop = top;
        setTimeout(() => fireEvent.scroll(this));
      },
    },
    scrollHeight: {
      configurable: true,
      get(this: HTMLElement) {
        return this.hasAttribute("data-scroll-root") ? height() : 0;
      },
    },
  });
  onTestFinished(() => {
    Reflect.deleteProperty(HTMLElement.prototype, "scrollTo");
    Reflect.deleteProperty(HTMLElement.prototype, "scrollHeight");
  });
}

/**
 * Lets a list be told of its rows' new heights, until the test ends. Gives what makes a row as
 * tall as its words would. Call it before the list is drawn.
 */
export function letRowsGrow(): (row: Element, height: number) => void {
  const told = new Map<Element, ResizeObserverCallback>();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      #callback: ResizeObserverCallback;
      constructor(callback: ResizeObserverCallback) {
        this.#callback = callback;
      }
      observe(element: Element) {
        told.set(element, this.#callback);
      }
      unobserve() {}
      disconnect() {}
    },
  );
  onTestFinished(() => {
    vi.unstubAllGlobals();
  });
  return (row, height) =>
    act(() => {
      const entry = { target: row, borderBoxSize: [{ blockSize: height, inlineSize: 0 }] };
      told.get(row)?.([entry as unknown as ResizeObserverEntry], {} as ResizeObserver);
    });
}
