// Keeps the keyboard's place, on every screen. When what has the focus goes away, the window is left
// with nothing in focus: a screen reader falls silent, and the keyboard has lost its place. It happens
// when a button goes with what it acted on, as Apply credit does once no credit is left; when a drawer
// closes and the row that opened it has gone; when a link leads to another page; and when a book is
// opened or closed. The focus then goes to the heading of the section the control was in, if that is
// still there, or else to the page's own heading, as soon as the page has one.
//
// A button that is switched off while it works loses the focus as well. It has it back once it is
// switched on again, so that somebody whose save was refused is still on Save.
//
// It acts in the next frame, and after `focusIfLost`, so a screen that moves the focus itself, or a
// drawer that gives it back, has the last word. A part of a page that knows a better place than a
// heading, such as a list whose row has gone, is asked first: see `useNextPlace`.

import { useEffect } from "react";
import { isFocusNowhere, isPlaceComing, takeFocus } from "./focus";
import { findNextPlace, partAround } from "./useNextPlace";

/** Where the keyboard was. */
interface Place {
  control: HTMLElement | SVGElement;
  /** The heading of the section it was in. */
  heading: HTMLElement | null;
  /** The part of the page it was in that says where the keyboard goes next. */
  part: Element | null;
  /** The page it was on, whatever is chosen there. */
  page: string;
}

/** What is open over a page: a drawer, or a question. */
const OVER = '[role="dialog"], [role="alertdialog"]';

/** Used once, at the top of the app. */
export function useFocusKeeper(): void {
  useEffect(() => {
    // The place on the page is remembered while a drawer is open over it, and is where the keyboard
    // was once the drawer has closed.
    let onPage: Place | null = null;
    let over: Place | null = null;
    let isPressing = false;
    let isWaiting = false;
    let isStopped = false;

    const onFocusIn = ({ target }: FocusEvent) => {
      if (!(target instanceof HTMLElement || target instanceof SVGElement)) {
        return;
      }
      const place: Place = {
        control: target,
        heading: target.closest("section")?.querySelector<HTMLElement>("h2, h3") ?? null,
        part: partAround(target),
        page: pageNow(),
      };
      if (target.closest(OVER)) {
        over = place;
      } else {
        onPage = place;
        over = null;
      }
    };

    // Whoever presses a part of the window that takes no focus lets go of what had it. That is over
    // before the button of the mouse comes up again: a link that is pressed gives its focus away by
    // leading to another page, and a screen reader presses and lets go in one moment.
    const onMouseDown = () => {
      isPressing = true;
      setTimeout(onMouseUp, 0);
    };
    const onMouseUp = () => {
      isPressing = false;
    };
    const onFocusOut = (event: FocusEvent) => {
      if (isPressing && event.relatedTarget === null) {
        onPage = null;
        over = null;
      }
    };

    const wait = () => {
      isWaiting = true;
      requestAnimationFrame(() => setTimeout(settle, 0));
    };
    const settle = () => {
      isWaiting = false;
      if (isStopped || !isFocusNowhere()) {
        return;
      }
      if (isPlaceComing()) {
        wait();
        return;
      }
      const open = [...document.querySelectorAll<HTMLElement>(OVER)].at(-1);
      const place = open ? over : onPage;
      if (place === null) {
        return;
      }
      if (place.control.isConnected) {
        if (!place.control.matches(":disabled")) {
          place.control.focus({ preventScroll: true });
        }
        return;
      }
      if (place.part?.isConnected && place.page === pageNow() && findNextPlace(place.part)) {
        return;
      }
      const own = place.heading?.isConnected ? place.heading : null;
      const title = open ? open.querySelector("h2") : document.querySelector("h1");
      takeFocus(own ?? title);
    };

    const watcher = new MutationObserver(() => {
      if (!isWaiting && (onPage !== null || over !== null) && isFocusNowhere()) {
        wait();
      }
    });

    document.addEventListener("focusin", onFocusIn);
    document.addEventListener("focusout", onFocusOut);
    document.addEventListener("mousedown", onMouseDown, true);
    document.addEventListener("mouseup", onMouseUp, true);
    watcher.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["disabled"],
    });
    return () => {
      isStopped = true;
      document.removeEventListener("focusin", onFocusIn);
      document.removeEventListener("focusout", onFocusOut);
      document.removeEventListener("mousedown", onMouseDown, true);
      document.removeEventListener("mouseup", onMouseUp, true);
      watcher.disconnect();
    };
  }, []);
}

/** The address of the page in sight, without what is chosen on it, such as a filter. */
function pageNow(): string {
  return window.location.hash.split("?")[0] ?? "";
}
