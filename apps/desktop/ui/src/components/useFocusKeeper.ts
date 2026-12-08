// Keeps the keyboard's place on a page when the control that had focus goes away, as a button
// does once what it acted on is gone: Apply credit when no credit is left, Take apart once the
// pair is taken apart, Issue once the draft is issued. Without this, focus falls to the window
// and the next Tab starts again from the top. Focus goes instead to the heading of the section
// the control was in, or else to the page's own heading.
//
// It waits for the next frame before it acts, so a screen that moves focus itself, as the
// document editor does when its lines are drawn again, keeps the last word. Lists drawn a
// screenful at a time lose rows as they scroll, so this is for pages whose rows are all drawn.

import { type RefObject, useEffect } from "react";

export function useFocusKeeper(page: RefObject<HTMLElement | null>): void {
  useEffect(() => {
    const root = page.current;
    if (root === null) {
      return;
    }
    // The control last focused on the page, and the heading it would leave focus to.
    let last: HTMLElement | null = null;
    let home: HTMLElement | null = null;
    let waiting = false;
    let stopped = false;

    const onFocusIn = (event: FocusEvent) => {
      if (event.target instanceof HTMLElement) {
        last = event.target;
        home = event.target.closest("section")?.querySelector<HTMLElement>("h2") ?? null;
      }
    };
    const settle = () => {
      waiting = false;
      const lost = document.activeElement === null || document.activeElement === document.body;
      if (stopped || last === null || last.isConnected || !lost) {
        return;
      }
      const heading = home?.isConnected ? home : root.querySelector<HTMLElement>("h1");
      last = null;
      if (heading) {
        heading.tabIndex = -1;
        heading.focus();
      }
    };
    const later = () =>
      typeof requestAnimationFrame === "function"
        ? requestAnimationFrame(() => setTimeout(settle, 0))
        : setTimeout(settle, 0);
    // A drawer closing is a change outside the page, so the whole document is watched.
    const watcher = new MutationObserver(() => {
      if (last !== null && !last.isConnected && !waiting) {
        waiting = true;
        later();
      }
    });
    root.addEventListener("focusin", onFocusIn);
    watcher.observe(document.body, { childList: true, subtree: true });
    return () => {
      stopped = true;
      root.removeEventListener("focusin", onFocusIn);
      watcher.disconnect();
    };
  }, [page]);
}
