// A work whose review is stuck: GitHub says its CI ended, yet review has not settled. The page
// says so in a needs you sheet with the cause, Check again on R for a person with write access,
// and what checking found in a sheet after it, and how long it has been stuck under the title. Without write access the button is dashed and the
// sweep sentence says what happens by itself. R opens the picture review on every other page.
// Stills are `work/<state>/<theme>`; the project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import type { Snapshot } from "../src/proof";
import { serve, settled, show } from "./host";
import { STUCK_SETTLED, WORK, WORK_PATH } from "./states";

const THEMES = ["light", "dark"] as const;

async function stills(page: Page, screen: string) {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

const sheet = (page: Page) => page.locator("[data-stuck-sheet]");

test("a stuck review says its cause and how long, with Check again on R", async ({ page }) => {
  await show(page, WORK_PATH, WORK.stuck!.world);
  // The stuck sheet takes the status banner's place: nothing says the work is still proving.
  await expect(page.getByText(/Proving \d+ of \d+/)).toHaveCount(0);
  // How long it has been stuck stands under the title, where the page says how long it stood so.
  await expect(page.locator("[data-age]")).toContainText("stuck for 41m");
  await expect(sheet(page)).toContainText("Review is stuck");
  await expect(sheet(page)).toContainText("needs you");
  await expect(sheet(page).locator("[data-cause]")).toHaveText("Review still says CI is proving, though GitHub says the proof workflow ended.");
  await expect(sheet(page).getByRole("link", { name: "Open the run on GitHub" })).toHaveAttribute("href", /actions\/runs\/1201$/);
  const asked = page.waitForRequest((r) => r.url().endsWith("/api/v2/check"));
  await page.keyboard.press("r");
  expect((await asked).postDataJSON()).toEqual({ repository: "seamlezz/fearlezz", branch: "feat/profile-save" });
  // R checked again: the picture review did not open.
  await expect(page.locator("[data-review]")).toHaveCount(0);
});

test("checked again, the page says what review waits for now", async ({ page }) => {
  const world = { ...WORK.stuck!.world, checked: { checked: true as const, review: { state: "approved" as const } } };
  const socket = await serve(page, world);
  await page.goto(WORK_PATH);
  await settled(page, false);
  await sheet(page).locator("[data-check-again]").click();
  // The settled review arrives live, as the host sends it once it settled.
  socket.send(STUCK_SETTLED);
  await expect(sheet(page).locator("[data-checked]")).toHaveText("Review is done.");
  await expect(sheet(page)).toContainText("Checked again, just now");
  await expect(sheet(page)).toContainText("proof passed");
  await expect(sheet(page)).not.toContainText("Review is stuck");
  await stills(page, "work/stuck-checked");
});

test("an answer GitHub had not given yet becomes what review says once it settles, and goes with the next push", async ({ page }) => {
  const socket = await serve(page, WORK.stuck!.world);
  await page.goto(WORK_PATH);
  await settled(page, false);
  await sheet(page).locator("[data-check-again]").click();
  const checked = sheet(page).locator("[data-checked]");
  await expect(checked).toContainText("GitHub has not answered yet");
  const live = STUCK_SETTLED as Snapshot;
  const review = { ...live.review!, state: "cancelled" as const, title: { ...live.review!.title, write: 'leg macos never reached the host: re-run job "leg macos"' } };
  socket.send({ ...live, kind: "snapshot", review });
  await expect(checked).toHaveText('leg macos never reached the host: re-run job "leg macos".');
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, review: { ...review, state: "running", head: "1".repeat(40) } });
  await expect(checked).toHaveCount(0);
});

test("what checking found goes once the same commit proves again", async ({ page }) => {
  const socket = await serve(page, { ...WORK.stuck!.world, checked: { checked: true, review: { state: "approved" } } });
  await page.goto(WORK_PATH);
  await settled(page, false);
  await sheet(page).locator("[data-check-again]").click();
  const live = STUCK_SETTLED as Snapshot;
  socket.send({ ...live, kind: "snapshot" });
  await expect(sheet(page).locator("[data-checked]")).toHaveText("Review is done.");
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, review: { ...live.review!, state: "running" } });
  await expect(sheet(page).locator("[data-checked]")).toHaveCount(0);
});

test("without write access Check again is dashed and the sweep sentence says what happens", async ({ page }) => {
  await show(page, WORK_PATH, WORK["stuck-read-only"]!.world);
  await expect(sheet(page).locator("[data-check-again]")).toBeDisabled();
  await expect(sheet(page).locator("[data-cannot-check]")).toHaveText("Needs write access on GitHub. Fearlezz looks again by itself within 10 minutes.");
});

test("a review that settled shows no stuck sheet, and R opens the picture review", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await expect(sheet(page)).toBeEmpty();
  await page.keyboard.press("r");
  await expect(page.locator("[data-review]")).toBeVisible();
});
