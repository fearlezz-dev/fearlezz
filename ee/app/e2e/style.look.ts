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

test("a revision's number sits in the middle of its triangle, clear of its sides", async ({ page }) => {
  await page.goto("/style.html");
  await page.evaluate(() => document.fonts.ready);
  const marks = await page.locator(".bp-rev").evaluateAll((all) =>
    all.map((mark) => {
      const box = mark.getBoundingClientRect();
      const words = document.createRange();
      words.selectNodeContents(mark.querySelector("b")!);
      const at = words.getBoundingClientRect();
      const size = parseFloat(getComputedStyle(mark.querySelector("b")!).fontSize);
      // The digits' own box in the line: as wide as the words, two thirds of their size high.
      const middle = at.y + at.height / 2 - box.y;
      return { n: mark.textContent, size, w: box.width, h: box.height, left: at.x - box.x, right: at.right - box.x, middle, top: middle - size / 3, bottom: middle + size / 3 };
    }),
  );
  expect(marks.map((m) => m.n)).toEqual(expect.arrayContaining(["1", "12", "100"]));
  for (const m of marks) {
    expect(m.size, `${m.n} is big enough to read`).toBeGreaterThanOrEqual(11);
    expect(Math.abs((m.left + m.right) / 2 - m.w / 2), `${m.n} is centred`).toBeLessThan(0.6);
    expect(m.middle, `${m.n} is two thirds down, where a triangle's middle is`).toBeGreaterThan(m.h * 0.6);
    expect(m.h - m.bottom, `${m.n} is above the foot`).toBeGreaterThan(2);
    // How far the triangle's sides are from its middle, at the height of the digits' top.
    const half = (m.w / 2) * (m.top / m.h);
    expect(m.w / 2 - half, `${m.n} is right of the left side`).toBeLessThan(m.left - 0.8);
    expect(m.w / 2 + half, `${m.n} is left of the right side`).toBeGreaterThan(m.right + 0.8);
  }
});
