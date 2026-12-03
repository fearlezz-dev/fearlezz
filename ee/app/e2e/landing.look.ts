// The landing page's scene and a share link's read only page: the scene keeps one size through
// its six steps and holds on "needs you" without motion; a share shows the work page with no
// way to judge or note, and says once how to review.

import { type Page, expect, test } from "@playwright/test";
import { STEPS, STEP_MS, STILL } from "../src/scene";
import { NOW, serve, settled, show } from "./host";
import { HOME_STATES, SHARE_PATH, WORK } from "./states";

const THEMES = ["light", "dark"] as const;
const LANDING = HOME_STATES["signed-out"]!;
const SCENE = "[data-scene]";

/** Opens the landing page with the scene on a clock only the test moves, so a still waiting for
 * the page to hold still never lets a step pass. */
async function playing(page: Page) {
  await page.clock.install({ time: NOW * 1000 });
  await page.clock.pauseAt(NOW * 1000 + 1000);
  await serve(page, LANDING);
  await page.goto("/");
  await settled(page, false);
}

test.describe("with motion", () => {
  test.use({ reducedMotion: "no-preference" });

  test("the scene keeps its size through all six steps", async ({ page }) => {
    await playing(page);
    const seen: string[] = [];
    const boxes: string[] = [];
    const heights: number[] = [];
    for (const _ of STEPS) {
      seen.push((await page.locator(SCENE).getAttribute("data-step")) ?? "");
      const box = await page.locator(SCENE).boundingBox();
      boxes.push(JSON.stringify(box));
      heights.push(await page.evaluate(() => document.documentElement.scrollHeight));
      // What the step shows fits its place: the scene cuts nothing off. Pencil drawings cross
      // their element's edges on purpose, so only the words and boxes count.
      const cut = await page.evaluate(() =>
        [...document.querySelectorAll(".l-board, .l-panel .bp-card, .l-rail li")]
          .filter((e) => {
            const box = e.getBoundingClientRect();
            return [...e.children]
              .filter((c) => c.tagName.toLowerCase() !== "svg")
              .some((c) => {
                const r = c.getBoundingClientRect();
                return r.bottom > box.bottom + 1 || r.right > box.right + 1;
              });
          })
          .map((e) => e.className),
      );
      expect(cut).toEqual([]);
      await page.clock.runFor(STEP_MS);
    }
    expect(seen).toEqual([...STEPS]);
    expect(new Set(boxes).size).toBe(1);
    expect(new Set(heights).size).toBe(1);
    // After its last step it starts over.
    await expect(page.locator(SCENE)).toHaveAttribute("data-step", STEPS[0]);
  });

  test("landing: each step of the scene", async ({ page }) => {
    await playing(page);
    for (const [i, step] of STEPS.entries()) {
      await expect(page.locator(SCENE)).toHaveAttribute("data-step", step);
      for (const theme of THEMES) {
        await page.emulateMedia({ colorScheme: theme });
        await expect(page.locator(SCENE)).toHaveScreenshot(["landing", `step-${i + 1}-${step}`, `${theme}.png`]);
      }
      await page.clock.runFor(STEP_MS);
    }
  });
});

test("without motion the scene holds on needs you", async ({ page }) => {
  await page.clock.install();
  await show(page, "/", LANDING);
  await expect(page.locator(SCENE)).toHaveAttribute("data-step", STILL);
  await page.clock.runFor(STEP_MS * STEPS.length * 2);
  await expect(page.locator(SCENE)).toHaveAttribute("data-step", STILL);
  expect(STILL).toBe("needs");
});

test("the landing offers the setup line to copy and a sign in", async ({ page }) => {
  await show(page, "/", LANDING);
  await expect(page.locator("[data-setup-line]")).toHaveValue(/SETUP\.md/);
  await expect(page.locator("[data-copy-setup]")).toHaveAccessibleName(/copy/i);
  await expect(page.locator("a[data-sign-in]").first()).toHaveAttribute("href", "/login?next=%2F");
});

test("a share shows the work page read only, with no way to judge or note", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (r) => {
    if (r.method() !== "GET") asked.push(r.url());
  });
  await show(page, SHARE_PATH, WORK.shared!.world);
  await expect(page.locator("[data-title]")).toBeVisible();
  await expect(page.locator("[data-pictures]").first()).toBeVisible();
  await expect(page.locator("[data-say], [data-say-more], [data-whole], [data-withdraw], [data-share], [data-accept]")).toHaveCount(0);
  // The keys that judge or note do nothing either.
  await page.keyboard.press("y");
  await page.keyboard.press("n");
  await expect(page.locator("textarea[data-words]")).toHaveCount(0);
  expect(asked).toEqual([]);
});

test("a share says once that it only looks, with a sign in to review", async ({ page }) => {
  await show(page, SHARE_PATH, WORK.shared!.world);
  await expect(page.locator("[data-shared]")).toHaveCount(1);
  await expect(page.locator("[data-shared]")).toContainText("You can look, not review");
  const signIn = page.locator("[data-sign-in]");
  await expect(signIn).toHaveCount(1);
  await expect(signIn).toHaveText("Sign in to review");
  // It leads to the work's own page, where a person with access reviews.
  await expect(signIn).toHaveAttribute("href", `/login?next=${encodeURIComponent("/seamlezz/fearlezz/pull/61")}`);
  await expect(page.getByText("Only views")).toHaveCount(0);
});
