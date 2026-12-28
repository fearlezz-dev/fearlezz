// Where the focus goes when a press takes its own button away.

import { paletteOpen } from "./shell/Palette";
import { until } from "./until";

/** Does `work` for the button in focus. A button that could not be pressed meanwhile gets the
 * focus back; when it is gone, the focus stays on the section it was in, or on the page's heading
 * when that is gone too, so a person on the keyboard goes on from there. One who moved on
 * meanwhile keeps the focus where they put it, and the palette keeps it until it closes. A key
 * pressed with nothing in focus leaves it so. */
export async function keepFocus(work: () => Promise<unknown>): Promise<void> {
  const pressed = document.activeElement as HTMLElement | null;
  const section = pressed?.closest<HTMLElement>("section[tabindex]");
  await work();
  if (pressed === document.body) return;
  await until(() => !paletteOpen());
  for (const place of [pressed, section, document.querySelector<HTMLElement>("h1[tabindex]")]) {
    if (document.activeElement === document.body) place?.focus({ preventScroll: true });
  }
}
