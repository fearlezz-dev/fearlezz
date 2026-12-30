// Space held down while the focus moves, as a person's hands may do it: it presses a button as it is
// let go, so where it is let go must not be another button than where it went down.

import { type Locator, type Page, expect } from "@playwright/test";

/** Holds Space down `times` long: down again without coming up is the key repeating. */
export async function holdSpace(page: Page, times = 3) {
  for (let i = 0; i < times; i++) await page.keyboard.down("Space");
}

/** Space going down again as a system may say it that takes a repeat for a new press, as one may once
 * Shift went down or came up in between. */
async function unmarkedSpace(page: Page) {
  const keys = await page.context().newCDPSession(page);
  await keys.send("Input.dispatchKeyEvent", { type: "keyDown", key: " ", code: "Space", text: " ", windowsVirtualKeyCode: 32, autoRepeat: false });
  await keys.detach();
}

/** Ways Space goes down on one button and up on the one before it, `to`, having repeated on both. */
export const SPACE_MOVES: Record<string, (page: Page, to: Locator) => Promise<void>> = {
  "Shift and Tab, Shift still down": async (page, to) => {
    await holdSpace(page);
    await page.keyboard.down("Shift");
    await page.keyboard.press("Tab");
    await expect(to).toBeFocused();
    await holdSpace(page);
    await page.keyboard.up("Space");
    await page.keyboard.up("Shift");
  },
  "Shift and Tab, the repeats after it not marked as such": async (page, to) => {
    await holdSpace(page);
    await page.keyboard.press("Shift+Tab");
    await expect(to).toBeFocused();
    await unmarkedSpace(page);
    await page.keyboard.up("Space");
  },
  "a mouse press let go beside it": async (page, to) => {
    await holdSpace(page);
    const { x, y, width, height } = (await to.boundingBox())!;
    await page.mouse.move(x + width / 2, y + height / 2);
    await page.mouse.down();
    await page.mouse.move(x + width / 2, y + height + 60);
    await page.mouse.up();
    await expect(to).toBeFocused();
    await holdSpace(page);
    await page.keyboard.up("Space");
  },
};
