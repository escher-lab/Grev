// Finding the keyboard a place once the one it had is gone. `useFocusKeeper` does it on every screen
// by itself; a screen with a better place to offer, such as the next row of a list, asks here first.

/** Whether nothing in the window has the focus. */
export function isFocusNowhere(): boolean {
  return document.activeElement === null || document.activeElement === document.body;
}

/** How many screens are about to look for a place of their own. */
let looking = 0;

/** Whether a screen is about to find the keyboard a place, which is a better one than any other. */
export function isPlaceComing(): boolean {
  return looking > 0;
}

/**
 * Gives the focus to what `find` finds, but only where it would be left nowhere. A drawer that
 * closes gives it back to the button that opened it; where that button has gone meanwhile, with the
 * row it was in, someone at the keyboard would have to start again from the top of the page.
 *
 * It looks in the next frame, and a drawer may give the focus back before that or after. So where
 * the button can still be there, `find` has to find that first.
 */
export function focusIfLost(find: () => HTMLElement | null | undefined) {
  looking += 1;
  const go = () => {
    looking -= 1;
    if (isFocusNowhere()) {
      find()?.focus();
    }
  };
  requestAnimationFrame(() => setTimeout(go, 0));
}

/** Gives the focus to something that does not take it by itself, such as a heading. */
export function takeFocus(element: HTMLElement | null) {
  if (element) {
    element.tabIndex = -1;
    element.focus();
  }
}
