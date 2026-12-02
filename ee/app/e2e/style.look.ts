// The style gallery (style.html), every part of the drawing style, light and dark, as stills
// that Fearlezz compares with the base commit's: `style/gallery/<theme>`, the project its
// viewport.

import { type Page, expect, test } from "@playwright/test";

/** Waits until the fonts are in and every pencil layer has drawn at its final size. */
async function drawn(page: Page) {
  await page.evaluate(() => document.fonts.ready);
  await page.waitForFunction(() => {
    const layers = [...document.querySelectorAll("svg.sketch")];
    return layers.length > 0 && layers.every((s) => s.querySelector("path") !== null || s.closest(".bp-btn-text:disabled") !== null);
  });
  // A layer redrawn by its resize observer settles within a frame or two.
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
}

test("style gallery", async ({ page }) => {
  await page.goto("/style.html");
  for (const theme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await drawn(page);
    await expect(page).toHaveScreenshot(["style", "gallery", `${theme}.png`], { fullPage: true });
  }
});
