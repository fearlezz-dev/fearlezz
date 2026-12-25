// Where the focus goes when a press takes its own button away.

import { paletteOpen } from "./shell/Palette";

/** Does `work` for the button in focus. When the button is gone after it, the focus stays on the
 * section it was in, so a person on the keyboard goes on from there; one who moved on meanwhile
 * keeps the focus where they put it. */
export async function keepFocus(work: () => Promise<unknown>): Promise<void> {
  const section = document.activeElement?.closest<HTMLElement>("section[tabindex]");
  await work();
  if (section && document.activeElement === document.body && !paletteOpen()) section.focus({ preventScroll: true });
}
