// Recent: the person's efforts of the last 7 or 30 days as a pencil metro, a station picked with
// j and k and opened with Enter, and a space where nothing happened. Stills are
// `recent/<state>/<theme>`; the project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import { show } from "./host";
import { TRACK_RECENT } from "./track";

const THEMES = ["light", "dark"] as const;

async function stills(page: Page, screen: string) {
  await page.evaluate(() => document.fonts.ready);
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

test("recent: a month of efforts as lines that branch and join, the newest station picked", async ({ page }) => {
  await show(page, "/recent?days=30", TRACK_RECENT.lines!);
  await expect(page.locator("[data-lane='2']")).toContainText("UX overhaul");
  await expect(page.locator("[data-headline]")).toHaveText("Recent");
  await expect(page.locator(".bp-measure")).toContainText("what happened · 6 efforts");
  await expect(page.locator("[data-days='30']")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("[data-picked-card]")).toContainText("At work now");
  await stills(page, "recent/month");
});

test("recent: a week, and k picks the station before", async ({ page }) => {
  await show(page, "/recent", TRACK_RECENT.lines!);
  await expect(page.locator("[data-days='7']")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("[data-lane='7']")).toHaveCount(0);
  await page.locator("[data-station='2:2']").click();
  await page.keyboard.press("k");
  await expect(page.locator("[data-picked-card]")).toContainText("Merge “Settings and admin”");
  await expect(page.locator("[data-picked-card] .bp-mark")).toContainText("needs you");
  await stills(page, "recent/week");
});

test("recent: M and W switch the window, and Enter opens the picked station's effort", async ({ page }) => {
  await show(page, "/recent", TRACK_RECENT.lines!);
  await page.keyboard.press("m");
  await expect(page.locator("[data-lane='7']")).toBeVisible();
  await expect(page).toHaveURL(/\/recent\?days=30$/);
  await page.keyboard.press("w");
  await expect(page.locator("[data-lane='7']")).toHaveCount(0);
  await page.locator("[data-station='4:1']").click();
  await expect(page.locator("[data-picked-effort]")).toHaveText("Nix config");
  const opened = page.waitForURL(/\/-\/efforts\/4$/);
  await page.keyboard.press("Enter");
  await opened;
});

test("recent: nothing happened says what fills it", async ({ page }) => {
  await show(page, "/recent", TRACK_RECENT.empty!);
  await expect(page.locator("[data-empty]")).toContainText("Nothing happened in the last 7 days.");
  await stills(page, "recent/empty");
});
