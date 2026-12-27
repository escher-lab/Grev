// Keeping the keyboard's place once a drawer has closed.

/**
 * Gives the focus to what `find` finds, but only where it would be left nowhere. A drawer that
 * closes gives it back to the button that opened it; where that button has gone meanwhile, with the
 * row it was in, someone at the keyboard would have to start again from the top of the page.
 *
 * It looks in the next frame, and a drawer may give the focus back before that or after. So where
 * the button can still be there, `find` has to find that first.
 */
export function focusIfLost(find: () => HTMLElement | null | undefined) {
  const go = () => {
    if (document.activeElement === null || document.activeElement === document.body) {
      find()?.focus();
    }
  };
  requestAnimationFrame(() => setTimeout(go, 0));
}

/** The page's own heading, able to take the focus: where it goes when nothing nearer is left. */
export function pageHeading(): HTMLElement | null {
  const heading = document.querySelector<HTMLElement>("main h1");
  if (heading) {
    heading.tabIndex = -1;
  }
  return heading;
}
