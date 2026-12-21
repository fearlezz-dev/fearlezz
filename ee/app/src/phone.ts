// The window a phone shows the review in, which gets a layout of its own: the one breakpoint the
// review, its board and its spots share, as review.css's `max-width: 720px` rules do.

import { createSignal, onCleanup } from "solid-js";

/** The media query of a phone's window. */
export const PHONE = "(max-width: 720px)";

/** Whether the window is a phone's now. */
export const isPhone = () => matchMedia(PHONE).matches;

/** Whether the window is a phone's, kept as it changes. */
export function narrow() {
  const query = matchMedia(PHONE);
  const [is, setIs] = createSignal(query.matches);
  const change = () => setIs(query.matches);
  query.addEventListener("change", change);
  onCleanup(() => query.removeEventListener("change", change));
  return is;
}
