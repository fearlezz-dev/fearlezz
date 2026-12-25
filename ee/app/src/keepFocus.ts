// Where the focus goes when a press takes its own button away.

import { createEffect, createRoot } from "solid-js";
import { paletteOpen } from "./shell/Palette";

/** Resolves once the palette is closed, at once when it is. */
const paletteClosed = () =>
  new Promise<void>((done) =>
    createRoot((dispose) =>
      createEffect(() => {
        if (paletteOpen()) return;
        done();
        dispose();
      }),
    ),
  );

/** Does `work` for the button in focus. A button that could not be pressed meanwhile gets the
 * focus back; when it is gone, the focus stays on the section it was in, so a person on the
 * keyboard goes on from there. One who moved on meanwhile keeps the focus where they put it, and
 * the palette keeps it until it closes. */
export async function keepFocus(work: () => Promise<unknown>): Promise<void> {
  const pressed = document.activeElement as HTMLElement | null;
  const section = pressed?.closest<HTMLElement>("section[tabindex]");
  await work();
  await paletteClosed();
  for (const place of [pressed, section]) {
    if (document.activeElement === document.body) place?.focus({ preventScroll: true });
  }
}
