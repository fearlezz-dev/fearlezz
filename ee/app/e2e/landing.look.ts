// The landing page's story and a share link's read only page. The story is one sheet that
// becomes each frame of one agent's change as the window scrolls: one headline at a time, every
// motion tied to the scroll and done in the first 80% of its frame, the page snapping onto a
// frame near it, J and K (or the arrows) jumping between frames, and each frame whole without
// motion. A share shows the work page with no way to judge or note, and says once how to review.

import { type Page, expect, test } from "@playwright/test";
import { FRAMES, MOTION, restOf } from "../src/scene";
import { show } from "./host";
import { HOME_STATES, SHARE_PATH, WORK } from "./states";

const THEMES = ["light", "dark"] as const;
const LANDING = HOME_STATES["signed-out"]!;
const STORY = "[data-story]";
const SHEET = "[data-sheet]";
const SIGN_IN = "/login?next=%2F";

/** Scrolls the window to about `p` frames into the story and waits for the page to draw it. With
 * `snap` off the page holds there, as a person's finger would, instead of being nudged onto the
 * nearest frame. It stops on a multiple of 8 points, a whole number of pixels on a phone's 2.625
 * pixels a point, so the same drawing gives the same pixels wherever the window stands. */
async function scrollTo(page: Page, p: number, snap = false) {
  await page.evaluate(
    ([p, snap]) => {
      document.documentElement.style.scrollSnapType = snap ? "" : "none";
      const story = document.querySelector<HTMLElement>("[data-story]")!;
      const h = story.querySelector<HTMLElement>("[data-stage]")!.offsetHeight;
      window.scrollTo({ top: Math.round((story.offsetTop + (p as number) * h) / 8) * 8, behavior: "instant" });
    },
    [p, snap] as const,
  );
  await drawn(page);
}

/** Waits two frames, so a scroll's drawing is on the screen. */
const drawn = (page: Page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));

/** Where the window would stand at `p` frames into the story. */
const topOf = (page: Page, p: number) =>
  page.evaluate((p) => {
    const story = document.querySelector<HTMLElement>("[data-story]")!;
    return story.offsetTop + p * story.querySelector<HTMLElement>("[data-stage]")!.offsetHeight;
  }, p);

/** The headlines a person can read right now. */
const readable = (page: Page) =>
  page.evaluate(() => [...document.querySelectorAll<HTMLElement>("[data-headline]")].filter((h) => Number(getComputedStyle(h).opacity) > 0.5).map((h) => h.querySelector("h1, h2")?.textContent ?? ""));

const sheet = (page: Page) => page.locator(SHEET).screenshot({ animations: "disabled" });

test.describe("with motion", () => {
  test.use({ reducedMotion: "no-preference" });

  test("the story scrolls the window, one headline at a time, frame by frame", async ({ page }) => {
    await show(page, "/", LANDING);
    const seen: string[] = [];
    for (const [i, frame] of FRAMES.entries()) {
      await scrollTo(page, restOf(i));
      await expect(page.locator(STORY)).toHaveAttribute("data-frame", frame);
      seen.push(...(await readable(page)));
      // The window itself scrolls; nothing inside the page holds its own scroll.
      expect(Math.abs((await page.evaluate(() => window.scrollY)) - (await topOf(page, restOf(i))))).toBeLessThan(5);
    }
    expect(seen).toHaveLength(FRAMES.length);
    expect(new Set(seen).size).toBe(FRAMES.length);
  });

  test("each frame's motion is done by 80% of its scroll, forwards and back", async ({ page }) => {
    await show(page, "/", LANDING);
    expect(MOTION).toBe(0.8);
    for (const i of FRAMES.keys()) {
      await scrollTo(page, i + 0.02);
      const start = await sheet(page);
      await scrollTo(page, i + MOTION);
      const done = await sheet(page);
      await scrollTo(page, i + 0.86);
      expect((await sheet(page)).equals(done)).toBe(true);
      // Something moved on the way, except on the first frame, which starts whole.
      if (i > 0) expect(start.equals(done)).toBe(false);
      // Back again, the drawing comes back the same way.
      await scrollTo(page, i + 0.02);
      expect((await sheet(page)).equals(start)).toBe(true);
    }
  });

  test("near a frame the page snaps onto it", async ({ page }) => {
    await show(page, "/", LANDING);
    await scrollTo(page, restOf(2) - 0.08, true);
    const rest = await topOf(page, restOf(2));
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBeCloseTo(rest, -1);
  });
});

test("without motion each frame shows whole, and the page still snaps onto it", async ({ page }) => {
  await show(page, "/", LANDING);
  for (const i of FRAMES.keys()) {
    await scrollTo(page, Math.max(0, i - 0.05));
    const early = await sheet(page);
    await scrollTo(page, restOf(i));
    expect((await sheet(page)).equals(early)).toBe(true);
    await expect(page.locator(STORY)).toHaveAttribute("data-frame", FRAMES[i]!);
  }
  await scrollTo(page, restOf(3) - 0.08, true);
  const rest = await topOf(page, restOf(3));
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBeCloseTo(rest, -1);
});

test("J and K, or the arrows, jump between frames", async ({ page }) => {
  await show(page, "/", LANDING);
  const frame = page.locator(STORY);
  await expect(frame).toHaveAttribute("data-frame", FRAMES[0]);
  for (const [key, to] of [["j", 1], ["ArrowDown", 2], ["j", 3], ["k", 2], ["ArrowUp", 1], ["k", 0]] as const) {
    await page.keyboard.press(key);
    await expect(frame).toHaveAttribute("data-frame", FRAMES[to]!);
    await expect.poll(async () => Math.round(await page.evaluate(() => window.scrollY))).toBe(Math.round(await topOf(page, restOf(to))));
  }
});

test("the sheet's words stay readable on a phone", async ({ page }) => {
  await show(page, "/", LANDING);
  const smallest = await page.evaluate(() => {
    const svg = document.querySelector<SVGSVGElement>("[data-sheet] svg")!;
    const scale = svg.getBoundingClientRect().width / svg.viewBox.baseVal.width;
    return Math.min(...[...svg.querySelectorAll("text")].map((t) => Number.parseFloat(getComputedStyle(t).fontSize) * scale));
  });
  expect(smallest).toBeGreaterThanOrEqual(11);
});

test("the last frame signs in with GitHub on G, and leads to adding Fearlezz to a repository", async ({ page }) => {
  await page.route("**/login**", (route) => route.fulfill({ body: "signing in" }));
  await show(page, "/", LANDING);
  await scrollTo(page, restOf(FRAMES.length - 1));
  const last = page.locator("[data-headline]").last();
  await expect(last.locator("a[data-sign-in]")).toHaveAttribute("href", SIGN_IN);
  await expect(last.locator("a[data-add-repository]")).toHaveAttribute("href", "https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md");
  await page.keyboard.press("g");
  await expect(page).toHaveURL((url) => url.pathname === "/login");
});

for (const [i, frame] of FRAMES.entries()) {
  test(`landing: frame ${i + 1}, ${frame}`, async ({ page }) => {
    await show(page, "/", LANDING);
    await scrollTo(page, restOf(i));
    for (const theme of THEMES) {
      await page.emulateMedia({ colorScheme: theme });
      await expect(page).toHaveScreenshot(["landing", `frame-${i + 1}-${frame}`, `${theme}.png`]);
    }
  });
}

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
