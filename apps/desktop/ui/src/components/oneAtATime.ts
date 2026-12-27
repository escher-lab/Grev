// A button that does one thing at a time.

/**
 * What to give a button that starts something which takes a while. Pressed again meanwhile it does
 * nothing, but it stays as it is: one that is switched off loses the focus, and somebody at the
 * keyboard their place on the page.
 */
export function oneAtATime(isBusy: boolean, start: () => void) {
  return {
    "aria-disabled": isBusy || undefined,
    onClick: () => {
      if (!isBusy) {
        start();
      }
    },
  } as const;
}
