// Keeping the keyboard where a person left it while a page changes around it.

import { createComputed, createEffect, on } from "solid-js";

/** Keeps the focus in a row that moves as `changed` does: moving puts the row in the page again,
 * and the browser then drops the focus. */
export function keepFocus(changed: () => unknown) {
  let held: Element | null = null;
  // Before the rows move, then after.
  createComputed(on(changed, () => (held = document.activeElement)));
  createEffect(
    on(changed, () => {
      if (held instanceof HTMLElement && held.isConnected && document.activeElement === document.body) held.focus({ preventScroll: true });
    }),
  );
}
