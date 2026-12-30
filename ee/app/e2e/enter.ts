// Enter with another key held beside it, as a browser gets it from the system: it presses the button
// that has the focus where the system says it types a return, as with the Windows or Super key in
// Chromium on Linux, and goes on pressing while it is held. Playwright's own keyboard types nothing
// with such a key down, so it would never press.

import type { Page } from "@playwright/test";

/** The keys that may be held beside Enter, as the DevTools protocol numbers them. */
export const BESIDE_ENTER = { Alt: 1, Control: 2, Meta: 4 } as const;

/** Enter goes down with `beside` held and repeats `repeats` times, `held` when it was down before. It
 * stays down until `enterUp`. */
export async function enterDown(page: Page, beside: keyof typeof BESIDE_ENTER, repeats = 0, held = false) {
  const keys = await page.context().newCDPSession(page);
  for (let i = held ? 1 : 0; i <= repeats; i++) await keys.send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", text: "\r", windowsVirtualKeyCode: 13, modifiers: BESIDE_ENTER[beside], autoRepeat: i > 0 });
  await keys.detach();
}

export async function enterUp(page: Page) {
  const keys = await page.context().newCDPSession(page);
  await keys.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
  await keys.detach();
}
