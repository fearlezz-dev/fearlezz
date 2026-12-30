// How a person moves through the pictures while reviewing: a verdict moves on to the next
// picture that waits, and stepping keeps the picture where it was on the screen.

import { type Page, expect, test } from "@playwright/test";
import type { Note, Snapshot } from "../src/proof";
import { NOW, onScreen, pick, saidIn, serve, settled, show } from "./host";
import { ALIGNED, MANY, SHARED, STRIP, WORK, REVIEW_PATH, WORK_PATH, oneChange } from "./states";

const current = "[data-picture][aria-current=true]";

test("a verdict moves on to the next picture that waits", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const first = await page.locator(current).getAttribute("data-picture");
  await page.locator("[data-say=looks_right]").click();
  await expect(page.locator(current)).not.toHaveAttribute("data-picture", first!);
});

test("an accept on the work's page says exactly the commit and weakenings it shows", async ({ page }) => {
  const world = WORK["weaker-proof"]!.world;
  await show(page, WORK_PATH, world);
  const sent = page.waitForRequest("**/accept");
  await page.locator("[data-accept]").first().click();
  await page.locator("[data-accept-yes]").click();
  const { head, weakened } = (world.live as Snapshot).review!;
  expect(weakened.length).toBeGreaterThan(0);
  expect((await sent).postDataJSON()).toEqual({ head, weakened });
});

test("an accept on the work's page is of the run its review names, not of whichever opened last", async ({ page }) => {
  const world = structuredClone(WORK["weaker-proof"]!.world);
  const live = world.live as Snapshot;
  const named = live.runs[0]!;
  // The gate of an older workflow run, which opened after the one that has the word.
  live.runs = [{ ...named, id: "late" }, named];
  live.review = { ...live.review!, to_accept: named.id };
  await show(page, WORK_PATH, world);
  const sent = page.waitForRequest("**/accept");
  await page.locator("[data-accept]").first().click();
  await page.locator("[data-accept-yes]").click();
  expect(new URL((await sent).url()).pathname).toBe(`/api/v2/runs/${named.id}/accept`);
});

test("the work's page offers no accept while no run may be accepted", async ({ page }) => {
  const world = structuredClone(WORK["weaker-proof"]!.world);
  delete (world.live as Snapshot).review!.to_accept;
  await show(page, WORK_PATH, world);
  await expect(page.locator("[data-accept]").first()).toBeDisabled();
  await expect(page.locator("[data-accept-none]")).toContainText("No CI run can be accepted now");
  // Checking the work again is enough for a review from before it named a run, so that comes first.
  await expect(page.locator("[data-accept-none]")).toContainText(/run \/check all again in Admin.*a minute.* Push again only when this stays/);
});

// The host may be on the far side of the world: what a person says shows before it answers.
test("looks right shows at once, and a refusal takes it back", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  let answer: (refuse: boolean) => Promise<void> = async () => {};
  await page.route("**/said", (route) => {
    answer = (refuse) => route.fulfill(refuse ? { status: 403, json: { error: "no write access" } } : { json: {} });
  });
  const first = await page.locator(current).getAttribute("data-picture");
  const tile = page.locator(`[data-picture="${first}"]`);
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(tile).toHaveAttribute("data-verdict", "looks_right");
  await expect(page.locator(current)).not.toHaveAttribute("data-picture", first!);
  await expect.poll(() => answer(true).then(() => true)).toBe(true);
  await expect(tile).toHaveAttribute("data-verdict", "none");
  await expect(page.getByRole("alert")).toContainText("no write access");
});

// Each looks right is a press of its own, on a picture that was on the screen. With motion on, as
// a person has it, going on never costs a press.
test.describe("going through the pictures by Y", () => {
  test.use({ reducedMotion: "no-preference" });
  const right = "[data-item][data-verdict=looks_right]";
  // A press as soon as the picture is on the screen, as quick as a person could ever be.
  const press = async (page: Page) => {
    await onScreen(page);
    await page.keyboard.press("y");
  };

  test("ten presses of y say looks right on ten pictures", async ({ page }) => {
    await show(page, REVIEW_PATH, MANY);
    for (const _ of Array.from({ length: 10 })) await press(page);
    await expect(page.locator(right)).toHaveCount(10);
  });

  test("ten clicks on Looks right say it on ten pictures", async ({ page }) => {
    await show(page, REVIEW_PATH, MANY);
    const said = page.locator("[data-say=looks_right]");
    for (const _ of Array.from({ length: 10 })) {
      await onScreen(page);
      await said.click();
    }
    await expect(page.locator(right)).toHaveCount(10);
  });

  test("y or Enter held down says it once", async ({ page }) => {
    await show(page, REVIEW_PATH, MANY);
    await onScreen(page);
    for (const _ of Array.from({ length: 20 })) {
      await page.keyboard.down("y");
      await page.waitForTimeout(30);
    }
    await page.keyboard.up("y");
    await expect(page.locator(right)).toHaveCount(1);
    await page.locator("[data-say=looks_right]").focus();
    await onScreen(page);
    for (const _ of Array.from({ length: 20 })) {
      await page.keyboard.down("Enter");
      await page.waitForTimeout(30);
    }
    await page.keyboard.up("Enter");
    await expect(page.locator(right)).toHaveCount(2);
  });

  test("the stamped sheet leaves as it was, and then it is gone", async ({ page }) => {
    await show(page, REVIEW_PATH, MANY);
    await press(page);
    // Only the copy as a whole moves: a part that faded in again would flash.
    const moving = await page.evaluate(() => {
      const sheet = document.querySelector(".rv-leaving");
      return sheet && { sheet: sheet.getAnimations().length, parts: sheet.getAnimations({ subtree: true }).length - sheet.getAnimations().length };
    });
    expect(moving).toEqual({ sheet: 1, parts: 0 });
    await expect(page.locator(".rv-leaving")).toHaveCount(0);
  });

  test("the last picture that waits keeps its stamp", async ({ page }) => {
    await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
    const waiting = page.locator("[data-item][data-verdict=none]");
    for (let left = await waiting.count(); left > 0; left -= 1) await press(page);
    await expect(page.locator("[data-stamp][data-fresh]")).toBeVisible();
  });
});

test("a picture still loading gets no looks right, and says so", async ({ page }) => {
  await show(page, REVIEW_PATH, MANY);
  let load = () => {};
  const held = new Promise<void>((done) => (load = done));
  await page.route((url) => url.pathname.startsWith("/files/"), async (route) => {
    await held;
    await route.fallback();
  });
  await page.reload();
  const here = (await page.locator(current).getAttribute("data-picture"))!;
  const picture = page.locator(`[data-picture="${here}"]`).first();
  await expect(page.locator('[data-say="looks_right"]')).toBeVisible();
  await page.keyboard.press("y");
  await expect(page.locator("[data-early]")).toContainText("still loading");
  await expect(page.locator(current)).toHaveAttribute("data-picture", here);
  await expect(picture).toHaveAttribute("data-verdict", "none");
  // Once it shows, nothing was said for the person meanwhile, and the words stay until they press
  // again: a picture that came a moment after the press would take them away unread.
  load();
  await expect(page.locator("[data-early]")).toContainText("Press again");
  await expect(page.locator("[data-early]")).not.toContainText("still loading");
  await expect(picture).toHaveAttribute("data-verdict", "none");
  await page.keyboard.press("y");
  await expect(page.locator("[data-early]")).toHaveCount(0);
  await expect(picture).toHaveAttribute("data-verdict", "looks_right");
});

test("the words that a press came too early go once a note is begun, so nobody presses it away", async ({ page }) => {
  await show(page, REVIEW_PATH, MANY);
  let load = () => {};
  const held = new Promise<void>((done) => (load = done));
  await page.route((url) => url.pathname.startsWith("/files/"), async (route) => {
    await held;
    await route.fallback();
  });
  await page.reload();
  await expect(page.locator('[data-say="looks_right"]')).toBeVisible();
  await page.keyboard.press("y");
  await expect(page.locator("[data-early]")).toBeVisible();
  load();
  await onScreen(page);
  await expect(page.locator("[data-early]")).toBeVisible();
  await page.keyboard.press("n");
  await expect(page.locator("textarea[data-words]")).toBeVisible();
  await expect(page.locator("[data-early]")).toHaveCount(0);
});

test("u goes back to the last looks right and takes it back, on the whole change", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  const first = await page.locator(current).getAttribute("data-picture");
  const taken: string[] = [];
  page.on("request", (r) => {
    for (const s of saidIn(r)) if (s.say === "take_back") taken.push(s.picture);
  });
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator(current)).not.toHaveAttribute("data-picture", first!);
  await page.keyboard.press("u");
  await expect(page.locator(current)).toHaveAttribute("data-picture", first!);
  await expect(page.locator("[data-change-key][aria-current=true]")).toHaveAttribute("data-waits", "3");
  await expect.poll(() => taken.length).toBe(3);
});

test("u takes back all of the last looks right on its own picture too, a film's still with it", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  const film = page.locator('[data-picture="ee-page-look/profile/desktop/light.webm"]');
  const still = page.locator('[data-picture="ee-page-look/profile/desktop/light.png"]');
  await pick(page, "ee-page-look/profile/desktop/light.webm");
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(still).toHaveAttribute("data-verdict", "looks_right");
  await pick(page, "ee-page-look/profile/desktop/light.webm");
  await page.keyboard.press("u");
  await expect(film).toHaveAttribute("data-verdict", "none");
  await expect(still).toHaveAttribute("data-verdict", "none");
});

test("u on another picture of the last looks right takes back all of it, again after a refusal", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  const film = page.locator('[data-picture="ee-page-look/profile/desktop/light.webm"]');
  const still = page.locator('[data-picture="ee-page-look/profile/desktop/light.png"]');
  let refuse = true;
  await page.route("**/said", (route) =>
    saidIn(route.request())[0]!.say === "take_back" && refuse ? route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }) : route.fulfill({ json: {} }),
  );
  await pick(page, "ee-page-look/profile/desktop/light.webm");
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(still).toHaveAttribute("data-verdict", "looks_right");
  await pick(page, "ee-page-look/profile/desktop/light.png");
  await expect(page.locator("[data-withdraw]")).toHaveAttribute("title", /on all 2 pictures/);
  await page.keyboard.press("u");
  await expect(page.getByText("the proof host failed; try again")).toBeVisible();
  await expect(film).toHaveAttribute("data-verdict", "looks_right");
  await expect(still).toHaveAttribute("data-verdict", "looks_right");
  refuse = false;
  await page.keyboard.press("u");
  await expect(film).toHaveAttribute("data-verdict", "none");
  await expect(still).toHaveAttribute("data-verdict", "none");
});

test("a looks right taken back at once reaches the host after the looks right", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const asked: string[] = [];
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await page.route("**/said", async (route) => {
    asked.push(...saidIn(route.request()).map((s) => s.say));
    if (asked.length === 1) await held;
    await route.fulfill({ json: {} });
  });
  await onScreen(page);
  await page.keyboard.press("y");
  await page.keyboard.press("u");
  await expect.poll(() => asked).toEqual(["looks_right"]);
  // Long enough for one sent beside it to have come too.
  await page.waitForTimeout(200);
  expect(asked).toEqual(["looks_right"]);
  answer();
  await expect.poll(() => asked).toEqual(["looks_right", "take_back"]);
});

// Drawn again after each picture, a change of a hundred froze the page for half a minute.
test.describe("a change of 60 pictures", () => {
  const steps = (page: Page) => page.evaluate(() => (window as unknown as { steps: string[] }).steps);
  const watched = async (page: Page) => {
    await show(page, REVIEW_PATH, oneChange(60));
    const change = page.locator("[data-change-key]").first();
    await expect(change).toHaveAttribute("data-waits", "60");
    await change.evaluate((el) => {
      const steps: string[] = [];
      Object.assign(window, { steps });
      new MutationObserver((all) => all.forEach(() => steps.push(el.getAttribute("data-waits")!))).observe(el, { attributeFilter: ["data-waits"] });
    });
    await onScreen(page);
    return change;
  };

  test("looks right is drawn once, however many it is on", async ({ page }) => {
    const change = await watched(page);
    await page.keyboard.press("y");
    await expect(change).toHaveAttribute("data-waits", "0");
    expect(await steps(page)).toEqual(["0"]);
  });

  test("looks right on it is one request", async ({ page }) => {
    const asks: number[] = [];
    page.on("request", (r) => saidIn(r).length && asks.push(saidIn(r).length));
    await watched(page);
    await page.keyboard.press("y");
    await expect.poll(() => asks).toEqual([60]);
  });

  test("a refusal of each is taken back in a few steps, not one by one", async ({ page }) => {
    const change = await watched(page);
    await page.route("**/said", (route) => route.fulfill({ status: 403, json: { error: "no write access" } }));
    await page.keyboard.press("y");
    await expect(page.getByRole("alert")).toContainText("no write access");
    await expect(change).toHaveAttribute("data-waits", "60");
    expect((await steps(page)).length).toBeLessThan(20);
  });
});

test("after the last change, looks right goes on to the rest", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  for (const _ of [1, 2]) {
    await onScreen(page);
    await page.keyboard.press("y");
  }
  await expect(page.locator("[data-review]")).toHaveAttribute("data-pass", "rest");
  await expect(page.locator("[data-say=looks_right]")).toHaveAttribute("aria-pressed", "false");
});

// Most often a person goes through the pictures in order: the next ones are fetched and
// decoded before they step to them, so a step swaps the picture in at once.
test("the next picture is fetched before a person steps to it", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (r) => {
    if (r.url().includes("/files/")) asked.push(new URL(r.url()).pathname);
  });
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const before = asked.length;
  await page.keyboard.press("j");
  const shown = page.locator('[data-stage] img[data-side="after"]');
  await expect.poll(async () => asked.indexOf(new URL((await shown.getAttribute("src"))!, page.url()).pathname)).toBeGreaterThanOrEqual(0);
  const at = asked.indexOf(new URL((await shown.getAttribute("src"))!, page.url()).pathname);
  expect(at, "asked for before the step").toBeLessThan(before);
});

// A screen's films come first; a film's looks right reaches the still of its viewport and
// theme, and the board a held Y opens reaches further.
const swatch = (page: Page, name: string) => page.locator(`[data-picture="ee-page-look/profile/${name}"]`);

test("a film's looks right reaches the still of its viewport and theme", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/light.webm");
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(swatch(page, "desktop/light.webm")).toHaveAttribute("data-verdict", "looks_right");
  await expect(swatch(page, "desktop/light.png")).toHaveAttribute("data-verdict", "looks_right");
  await expect(swatch(page, "desktop/dark.png")).toHaveAttribute("data-verdict", "none");
});

const tile = (page: Page, name: string) => page.locator(`[data-reach-tile="ee-page-look/profile/${name}"]`);
const board = async (page: Page) => {
  await page.keyboard.press("Shift+Y");
  await expect(page.locator("[data-say-menu]")).toBeVisible();
};

test("Shift+Y opens the board: a shape picks, a tile is taken out, and Y says it", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await board(page);
  await expect(page.locator("[data-say-menu]")).toBeVisible();
  await expect(tile(page, "desktop/dark.png")).toHaveAttribute("aria-pressed", "true");
  await expect(tile(page, "desktop/light.png")).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("2");
  await expect(page.locator('[data-say-scope="viewport"]')).toHaveAttribute("aria-pressed", "true");
  for (const name of ["desktop/light.webm", "desktop/dark.webm", "desktop/light.png", "desktop/dark.png"])
    await expect(tile(page, name)).toHaveAttribute("aria-pressed", "true");
  await expect(tile(page, "mobile/light.png")).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("[data-reach-tally]")).toContainText("Marks 4");
  // The cursor starts on this picture; one to the left is the light still, which Space takes out.
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press(" ");
  await expect(tile(page, "desktop/light.png")).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("[data-reach-tally]")).toContainText("Marks 3");
  await expect(page.locator('[data-say-scope="viewport"]')).toHaveAttribute("aria-pressed", "false");
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator("[data-say-menu]")).toBeHidden();
  for (const name of ["desktop/light.webm", "desktop/dark.webm", "desktop/dark.png"])
    await expect(swatch(page, name)).toHaveAttribute("data-verdict", "looks_right");
  await expect(swatch(page, "desktop/light.png")).toHaveAttribute("data-verdict", "none");
  await expect(swatch(page, "mobile/light.png")).toHaveAttribute("data-verdict", "none");
});

test("on the board H, J, K and L move the cursor as the arrows do, never the page's own keys", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await board(page);
  await page.keyboard.press("h");
  await expect(tile(page, "desktop/light.png")).toHaveAttribute("data-cursor", "");
  await page.keyboard.press("l");
  await expect(tile(page, "desktop/dark.png")).toHaveAttribute("data-cursor", "");
  // J would step to the next picture on the page; on the board it goes down a row and back.
  await page.keyboard.press("j");
  await expect(tile(page, "desktop/dark.png")).not.toHaveAttribute("data-cursor", "");
  await page.keyboard.press("k");
  await expect(tile(page, "desktop/dark.png")).toHaveAttribute("data-cursor", "");
  await expect(page.locator("[data-say-menu]")).toBeVisible();
});

test("the board stays open with its picks while the picture behind it follows the focused tile", async ({ page, isMobile }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await board(page);
  await page.keyboard.press("ArrowLeft");
  await expect(page.locator("[data-stage]")).toHaveAttribute("data-key", "ee-page-look/profile/desktop/light.png");
  await expect(page.locator("[data-say-menu]")).toBeVisible();
  await page.keyboard.press(" ");
  await expect(tile(page, "desktop/light.png")).toHaveAttribute("aria-pressed", "true");
  await expect(tile(page, "desktop/dark.png")).toHaveAttribute("aria-pressed", "true");
  // Another picture of the screen picked in the sheet keeps the board and its picks; a phone's
  // board floats over its sheet index, so it is picked on a desktop only.
  if (isMobile) return;
  await pick(page, "ee-page-look/profile/mobile/light.png");
  await expect(page.locator("[data-stage]")).toHaveAttribute("data-key", "ee-page-look/profile/mobile/light.png");
  await expect(page.locator("[data-say-menu]")).toBeVisible();
  await expect(tile(page, "mobile/light.png")).toHaveAttribute("data-cursor", "");
  await expect(page.locator("[data-reach-tally]")).toContainText("Marks 2");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-say-menu]")).toBeHidden();
});

test("the board shows what already looks right and the note a looks right resolves", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await board(page);
  await page.keyboard.press("2");
  await onScreen(page);
  await page.keyboard.press("y");
  await pick(page, "ee-page-look/profile/mobile/dark.png");
  await page.keyboard.press("n");
  await page.locator("textarea[data-words]").fill("Too tight");
  await page.locator("[data-add-note]").click();
  await expect(swatch(page, "mobile/dark.png")).toHaveAttribute("data-verdict", "needs_change");
  await pick(page, "ee-page-look/profile/mobile/light.png");
  await board(page);
  await expect(tile(page, "desktop/dark.png")).toHaveAttribute("data-reach-standing", "right");
  await expect(tile(page, "mobile/dark.png")).toHaveAttribute("data-reach-standing", "note");
  await page.keyboard.press("4");
  await expect(tile(page, "mobile/dark.png")).toHaveAttribute("aria-pressed", "true");
  await expect(tile(page, "mobile/dark.png")).toContainText("resolves note");
  await expect(page.locator("[data-reach-tally]")).toContainText("resolves 1 note");
  await expect(page.locator("[data-reach-tally]")).toContainText("4 already right");
  // Pressed, a tile that already looks right stays as it is.
  await tile(page, "desktop/light.png").click();
  await expect(tile(page, "desktop/light.png")).toHaveAttribute("aria-pressed", "false");
  await tile(page, "desktop/light.png").click();
  await expect(tile(page, "desktop/light.png")).toHaveAttribute("aria-pressed", "false");
  await onScreen(page);
  await page.locator("[data-say-reach]").click();
  await expect(swatch(page, "mobile/dark.png")).toHaveAttribute("data-verdict", "looks_right");
});

// Notes are kept as fractions of the layer they are drawn on, so that layer must be the picture
// itself, at any window height: a picture no comparison measured too, which once letterboxed
// inside a frame wider than it, in full screen differently than on the page.
test("the layer notes are drawn on is the picture, on the page and in full screen", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/light.png");
  // Both boxes at one moment: the stage fits itself to the window as the review's parts arrive,
  // and the layer must be the picture whatever size that gives it.
  const fits = async () => {
    const { img, layer, natural } = await page.evaluate(() => {
      const shown = document.querySelector<HTMLImageElement>('[data-stage] img[data-side="after"]')!;
      return {
        img: shown.getBoundingClientRect().toJSON() as DOMRect,
        layer: document.querySelector('[data-stage] [data-draw="after"]')!.getBoundingClientRect().toJSON() as DOMRect,
        natural: shown.naturalWidth / shown.naturalHeight,
      };
    });
    expect(Math.abs(layer.width - img.width), "as wide as the picture").toBeLessThan(1.5);
    expect(Math.abs(layer.height - img.height), "as tall as the picture").toBeLessThan(1.5);
    expect(Math.abs(img.width / img.height - natural), "the picture is not stretched").toBeLessThan(0.02);
  };
  await expect.poll(async () => (await page.locator("[data-stage] .frame").first().getAttribute("class"))?.includes("sized")).toBe(true);
  await fits();
  await page.keyboard.press("f");
  // Also while it grows.
  await fits();
  await expect(page.locator("[data-review][data-grown]")).toBeVisible();
  await fits();
});

test("a note's words grow to six lines, then scroll inside", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("n");
  const words = page.locator("textarea[data-words]");
  const lines = (n: number) => Array.from({ length: n }, (_, k) => `line ${k + 1}`).join("\n");
  await words.fill(lines(1));
  const three = (await words.boundingBox())!.height;
  await words.fill(lines(5));
  const five = (await words.boundingBox())!.height;
  await words.fill(lines(12));
  const twelve = (await words.boundingBox())!.height;
  expect(five, "it grew with its words").toBeGreaterThan(three);
  expect(twelve - five, "it stops at six lines").toBeLessThan(five - three);
  expect(await words.evaluate((t) => t.scrollHeight > t.clientHeight), "and scrolls inside").toBe(true);
});

// A short window may leave Looks right low: Shift+Y floats the choice on the screen, and Esc
// closes it without leaving the review.
test("Shift+Y shows the choice on the screen, and Esc closes it", async ({ page }) => {
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 420 });
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await page.keyboard.press("f");
  await page.keyboard.press("Shift+Y");
  const menu = page.locator("[data-say-menu]");
  await expect(menu).toBeVisible();
  const box = (await menu.boundingBox())!;
  const size = page.viewportSize()!;
  expect(box.y, "inside the window").toBeGreaterThanOrEqual(0);
  expect(box.y + box.height, "inside the window").toBeLessThanOrEqual(size.height);
  expect(box.x + box.width).toBeLessThanOrEqual(size.width);
  await page.keyboard.press("Escape");
  await expect(menu).toBeHidden();
  await expect(page.locator("[data-review]")).toHaveAttribute("data-grown", "");
});

test("the next films are fetched ahead too", async ({ page }) => {
  const ahead: string[] = [];
  page.on("request", (r) => {
    if (r.resourceType() === "fetch" && r.url().endsWith(".webm")) ahead.push(r.url());
  });
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/security/desktop/light.png");
  await expect.poll(() => ahead.length, "a film fetched whole before it shows").toBeGreaterThan(0);
});

// The review never scrolls the page: only its sidebar does, as far as keeps the picture shown
// in view.
test("stepping through the pictures never scrolls the page, only the sidebar", async ({ page, isMobile }) => {
  test.skip(isMobile, "a phone keeps the sheet index in a sheet it pulls up");
  await page.setViewportSize({ width: page.viewportSize()!.width, height: 360 });
  await show(page, REVIEW_PATH, MANY);
  const side = page.locator("[data-sidebar]");
  for (const _ of Array.from({ length: 48 })) {
    await page.keyboard.press("j");
    expect(await page.evaluate(() => window.scrollY)).toBe(0);
    const item = (await page.locator(current).boundingBox())!;
    const box = (await side.boundingBox())!;
    expect(item.y, "the picture shown stays in view").toBeGreaterThanOrEqual(box.y - 1);
    expect(item.y + item.height).toBeLessThanOrEqual(box.y + box.height + 1);
  }
  expect(await side.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
});

test("keys say looks right, take it back, and start a note", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const first = await page.locator(current).getAttribute("data-picture");
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator(current)).not.toHaveAttribute("data-picture", first!);
  await page.keyboard.press("n");
  await expect(page.locator("textarea[data-words]")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.locator("textarea[data-words]")).toHaveCount(0);
});

test("t and v switch to the screen's other theme and viewport", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/desktop/light.png");
  await page.keyboard.press("t");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/desktop/dark.png");
  await page.keyboard.press("v");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/mobile/dark.png");
});

test("a verdict given shows Undo, which takes it back", async ({ page }) => {
  const world = WORK["needs-change"]!.world;
  await show(page, REVIEW_PATH, world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  let withdrawn = false;
  page.on("request", (r) => {
    if (saidIn(r).some((s) => s.say === "take_back")) withdrawn = true;
  });
  await page.keyboard.press("u");
  await expect.poll(() => withdrawn).toBe(true);
});

test("looks right pressed again takes it back", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  const said = page.locator('[data-say="looks_right"]');
  await expect(said).toHaveAttribute("aria-pressed", "true");
  const withdrawn = page.waitForRequest((r) => saidIn(r).some((s) => s.say === "take_back"));
  await said.click();
  await withdrawn;
});

test("? shows the keys", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("?");
  await expect(page.locator("[data-keys]")).toBeVisible();
  await expect(page.locator("[data-keys]")).toContainText("Take back looks right");
});

test("a note of another variant is made here in its place and words, or lends its words", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  const made = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/notes"));
  // A adds it here, as Add here does.
  await page.keyboard.press("a");
  const ask = (await made).postDataJSON();
  expect(ask).toMatchObject({ picture: "profile/desktop/dark.png", side: "after", region: { x: 0.25, y: 0.13, w: 0.5, h: 0.07 } });
  expect(ask.words).toContain("The banner pushes the card down");
  // On the phone the place differs: only the words, once though two variants say them (the one
  // just made shows at once), naming both.
  await pick(page, "ee-page-look/profile/mobile/light.png");
  await expect(page.locator("[data-use-words]")).toHaveCount(1);
  await expect(page.locator("[data-elsewhere] .who")).toHaveText("desktop / light, desktop / dark");
  await page.locator("[data-use-words]").first().click();
  await expect(page.locator("textarea[data-words]")).toHaveValue(/The banner pushes the card down/);
});

// The page redraws what it shows at every live event, and when a note a person made settles. A
// row that says the same keeps its buttons, so a press under way when that happens still takes.
/** Presses `button` on `picture` and holds it while a live event arrives, for the test to release:
 * someone else's note on a picture of another screen, which changes the work's notes but moves
 * nothing near the button. */
async function pressedThroughLiveEvent(page: Page, picture: string, button: string) {
  const world = WORK["needs-change"]!.world;
  const live = world.live as Snapshot & { kind: "snapshot" };
  const socket = await serve(page, world);
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await pick(page, `ee-page-look/${picture}`);
  await page.locator(button).scrollIntoViewIfNeeded();
  const box = (await page.locator(button).boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  const other = live.review!.pictures.find((p) => p.standing === "waits" && !p.name.startsWith("profile/"))!.name;
  const note: Note = { ...live.notes![0]!, id: "n9", picture: other, by: "ana", words: "The total is cut off." };
  socket.send({ kind: "work", seq: live.seq + 1, change: { kind: "note", note } });
  await expect(page.locator(`[data-picture="ee-page-look/${other}"]`).first()).toHaveAttribute("data-verdict", "needs_change");
}

test("Add here takes when a live event comes while it is pressed", async ({ page }) => {
  await pressedThroughLiveEvent(page, "profile/desktop/dark.png", "[data-copy-note]");
  const made = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/notes"));
  await page.mouse.up();
  expect((await made).postDataJSON()).toMatchObject({ picture: "profile/desktop/dark.png", link: "n1" });
});

// A note just made shows at once, waits for the host's own id, and then shows as the host's event
// has it, as its answer has it, and as the event has it again: the same note each time.
test("Add here waits for the host to know a note just made, and takes when it settles while it is pressed", async ({ page }) => {
  const world = WORK["needs-change"]!.world;
  const live = world.live as Snapshot & { kind: "snapshot" };
  const socket = await serve(page, world);
  let taken = (_: Note) => {};
  const asked = new Promise<Note>((done) => (taken = done));
  let answer = () => {};
  const answered = new Promise<void>((done) => (answer = done));
  await page.route("**/api/v2/runs/*/notes", async (route) => {
    const ask = route.request().postDataJSON() as Omit<Note, "id" | "run" | "head" | "by" | "at" | "state">;
    const run = live.runs[0]!;
    const note: Note = { ...ask, id: "n50", run: run.id, head: run.head, by: "mara", at: live.seq, state: "open" };
    taken(note);
    await answered;
    await route.fulfill({ status: 201, json: { note } });
  });
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await pick(page, "ee-page-look/profile/desktop/light.png");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/desktop/light.png");
  await page.keyboard.press("n");
  const words = "The save button sits too low.";
  await page.locator("textarea[data-words]").fill(words);
  await page.keyboard.press("Control+Enter");
  const note = await asked;
  await page.keyboard.press("t");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/desktop/dark.png");
  const add = page.locator("[data-elsewhere] li", { hasText: words }).locator("[data-copy-note]");
  // The host does not know it yet, so nothing can be linked with it.
  await expect(add).toBeDisabled();
  socket.send({ kind: "work", seq: live.seq + 1, change: { kind: "note", note } });
  await expect(add).toBeEnabled();
  await add.scrollIntoViewIfNeeded();
  const box = (await add.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  const said = page.waitForResponse((r) => r.request().method() === "POST" && r.url().endsWith("/notes"));
  answer();
  await said;
  // The next live event settles it.
  const other = live.review!.pictures.find((p) => p.standing === "waits" && !p.name.startsWith("profile/"))!.name;
  socket.send({ kind: "work", seq: live.seq + 2, change: { kind: "note", note: { ...live.notes![0]!, id: "n99", picture: other, by: "ana", words: "The total is cut off." } } });
  await expect(page.locator(`[data-picture="ee-page-look/${other}"]`).first()).toHaveAttribute("data-verdict", "needs_change");
  const copied = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/notes"));
  await page.mouse.up();
  expect((await copied).postDataJSON()).toMatchObject({ picture: "profile/desktop/dark.png", link: "n50" });
});

test("a note's Edit takes when a live event comes while it is pressed", async ({ page }) => {
  await pressedThroughLiveEvent(page, "profile/desktop/light.png", '[data-notes] [data-note="n1"] [data-edit]');
  await page.mouse.up();
  await expect(page.locator("textarea[data-edit-words]")).toBeVisible();
});

const zoomOf = (page: Page) =>
  page.locator("[data-stage] [data-zoom-layer]").first().evaluate((el) => (el as HTMLElement).style.transform);

test("f grows the picture, Esc shrinks it first and then leaves the review", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("f");
  await expect(page.locator("[data-review]")).toHaveAttribute("data-grown", "");
  await expect(page.locator("[data-table] [data-say=looks_right]")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).not.toHaveAttribute("data-grown", "");
  await page.locator("[data-full-screen]").click();
  await expect(page.locator("[data-review]")).toHaveAttribute("data-grown", "");
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
});

test("keys and buttons zoom both sides together, and 0 shows the whole picture", async ({ page, isMobile }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  expect(await zoomOf(page)).toBe("none");
  await page.keyboard.press("+");
  await page.keyboard.press("+");
  const layers = page.locator("[data-stage] [data-zoom-layer]");
  await expect(layers).toHaveCount(2);
  const both = await layers.evaluateAll((els) => els.map((el) => (el as HTMLElement).style.transform));
  expect(both[0]).toContain("scale(2.25)");
  expect(both[1]).toBe(both[0]);
  await expect(page.locator("[data-zoom=fit]")).toHaveText("225%");
  await page.keyboard.press("0");
  expect(await zoomOf(page)).toBe("none");
  // A phone's drawing has no title block with the scale's buttons; it zooms by pinching.
  if (isMobile) return;
  await page.locator("[data-zoom=in]").click();
  expect(await zoomOf(page)).toContain("scale(1.5)");
});

test("a pinch zooms where the pointer is, and Space with a drag moves the picture", async ({ page, isMobile }) => {
  // A phone pinches the page itself; its browser sends the page no wheel.
  test.skip(isMobile, "a phone has no wheel");
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const after = page.locator('[data-stage] [data-side="after"]').first();
  const box = (await after.boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.2);
  // A trackpad pinch reaches the page as a wheel with Control held.
  await page.keyboard.down("Control");
  await page.mouse.wheel(0, -200);
  await page.keyboard.up("Control");
  await expect.poll(() => zoomOf(page)).not.toBe("none");
  const zoomed = await zoomOf(page);
  await page.keyboard.down(" ");
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.1, box.y + box.height * 0.1, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.up(" ");
  expect(await zoomOf(page)).not.toBe(zoomed);
  await expect(page.locator("[data-draft]")).toHaveCount(0);
});

test("the zoom stays on the screen's other theme", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("+");
  const zoomed = await zoomOf(page);
  await page.keyboard.press("t");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/desktop/dark.png");
  expect(await zoomOf(page)).toBe(zoomed);
});

test("the page opens on the first picture that waits for a look", async ({ page }) => {
  // The profile's light theme has a note waiting on the agent and its dark theme looks right.
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/mobile/light.png");
  // Opened, it stays while what waits changes.
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/mobile/dark.png");
});

test("a picture or film that changed since its look or its note says to look again", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["look-again"]!.world);
  const profile = page.locator('[data-screen="ee-page-look/profile"]');
  await expect(profile.locator("[data-again-mark]")).toHaveText("Look again");
  await expect(profile.locator('[data-picture="ee-page-look/profile/desktop/dark.png"]')).toHaveAttribute("data-again", "");
  await expect(profile.locator('[data-picture="ee-page-look/profile/desktop/light.png"]')).toHaveAttribute("data-again", "");
  await expect(profile.locator('[data-picture="ee-page-look/profile/desktop/light.webm"]')).toHaveAttribute("data-again", "");
  await expect(profile.locator('[data-picture="ee-page-look/profile/mobile/light.png"]')).not.toHaveAttribute("data-again");
  // The page opens on the first picture to look at again: the film, as a screen's films come
  // first, which looked right before it changed.
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/desktop/light.webm");
  // Compared with that look, the line above the picture says who said it, once.
  await expect(page.locator("[data-pair-says]")).toContainText("Changed since mara's look at 2b7e91c");
  await expect(page.locator(".verdict [data-again]")).toHaveCount(0);
  // The light theme's note was made before it changed: check it, then resolve or keep it.
  await pick(page, "ee-page-look/profile/desktop/light.png");
  await expect(page.locator(".verdict [data-again]")).toContainText("Changed since note 1");
  await expect(page.locator('[data-notes] [data-note="n1"] [data-changed-since]')).toBeVisible();
  // The dark theme looked right before it changed.
  await page.keyboard.press("t");
  // Compared with that look, the line above the picture says who said it, once.
  await expect(page.locator("[data-pair-says]")).toContainText("Changed since mara's look at 2b7e91c");
  await expect(page.locator(".verdict [data-again]")).toHaveCount(0);
  await expect(page.locator("[data-standing]")).toContainText("changed since a look");
});

test("a new film plays on its own, with no before", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/checkout/desktop.webm");
  const film = page.locator('[data-stage] video[data-side="after"]');
  await expect(film).toBeVisible();
  await expect.poll(() => film.evaluate((v) => (v as HTMLVideoElement).readyState)).toBeGreaterThan(0);
  await expect(page.locator('[data-stage] img[data-side="after"]')).toHaveCount(0);
});

// The browser's own controls would sit under the layer notes are drawn on, so a film has the
// page's clock instead: a click on it plays or pauses, a drag notes the frame it paused on.
test("a film plays at a click, and a drag notes the frame it paused on", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/checkout/desktop.webm");
  const film = page.locator('[data-stage] video[data-side="after"]');
  await expect.poll(() => film.evaluate((v) => (v as HTMLVideoElement).readyState)).toBeGreaterThan(0);
  await expect(film).not.toHaveAttribute("controls");
  const clock = page.locator("[data-stage] [data-clock]");
  const layer = page.locator('[data-stage] [data-draw="after"]');
  await expect(clock).toHaveText("0.00 s");

  await layer.click();
  await expect(clock).not.toHaveText("0.00 s");
  await layer.click();
  const paused = await clock.textContent();
  await page.waitForTimeout(300);
  await expect(clock).toHaveText(paused!);

  const box = (await layer.boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.5, { steps: 5 });
  await page.mouse.up();
  await expect(clock).toHaveText(paused!);
  await page.locator("textarea[data-words]").fill("The total jumps here");
  const made = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/notes"));
  await page.locator("[data-add-note]").click();
  expect((await made).postDataJSON().time).toBeCloseTo(Number.parseFloat(paused!), 2);
});

// Slower to see a change happen, faster to get through a long film; the speed holds from film
// to film, and < and > step it.
test("Space plays and pauses a film", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/checkout/desktop.webm");
  const film = page.locator('[data-stage] video[data-side="after"]');
  await expect.poll(() => film.evaluate((v) => (v as HTMLVideoElement).readyState)).toBeGreaterThan(0);
  const clock = page.locator("[data-stage] [data-clock]");
  const scrolled = await page.evaluate(() => window.scrollY);
  await page.keyboard.press(" ");
  await expect(page.locator("[data-stage] [data-play]")).toHaveText("Pause");
  await expect(clock).not.toHaveText("0.00 s");
  await page.keyboard.press(" ");
  await expect(page.locator("[data-stage] [data-play]")).toHaveText("Play");
  expect(await page.evaluate(() => window.scrollY), "the page did not scroll").toBe(scrolled);
});

test("grown, a film stepped to plays at once", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/checkout/desktop.webm");
  const play = page.locator("[data-stage] [data-play]");
  // Not grown, a film stepped to waits for a click.
  await page.keyboard.press("j");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/checkout/mobile.webm");
  await expect(play).toHaveText("Play");
  await page.keyboard.press("k");
  await page.keyboard.press("f");
  await expect(play).toHaveText("Play");
  await page.keyboard.press("j");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/checkout/mobile.webm");
  await expect(play).toHaveText("Pause");
});

test("a film plays slower or faster at the speed picked", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/checkout/desktop.webm");
  const film = page.locator('[data-stage] video[data-side="after"]');
  await expect.poll(() => film.evaluate((v) => (v as HTMLVideoElement).readyState)).toBeGreaterThan(0);
  const layer = page.locator('[data-stage] [data-draw="after"]');
  // Plays for a moment at `speed`; how far the film went in 200 ms, measured in the page from
  // when it plays: on a busy machine its seek and start, and each step of the test, take a
  // while, which would let a two second film run to its end.
  const played = async (speed: string) => {
    await page.locator(`[data-speed="${speed}"]`).click();
    await page.locator("[data-stage] .timeline").click({ position: { x: 1, y: 4 } });
    const went = film.evaluate(
      (v: HTMLVideoElement) =>
        new Promise<number>((done) => {
          const go = () => {
            const from = v.currentTime;
            setTimeout(() => done(v.currentTime - from), 200);
          };
          v.addEventListener("playing", go, { once: true });
        }),
    );
    await layer.click();
    const moved = await went;
    await layer.click();
    return moved;
  };
  const slow = await played("0.25");
  const fast = await played("4");
  expect(slow, "a quarter speed moves little").toBeLessThan(0.2);
  expect(fast, "four times moves far").toBeGreaterThan(slow * 4);

  await page.keyboard.press("<");
  await expect(page.locator('[data-speed="2"]')).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press(">");
  await page.keyboard.press(">");
  await expect(page.locator('[data-speed="4"]')).toHaveAttribute("aria-pressed", "true");
});

test("a note is edited here, or on every note linked with it", async ({ page }) => {
  const world = WORK["needs-change"]!.world;
  const live = world.live as import("../src/proof").Snapshot & { kind: "snapshot" };
  const first = live.notes![0]!;
  // The same note made again on the dark theme, linked with it.
  const linked = { ...live, notes: [first, { ...first, id: "n2", picture: "profile/desktop/dark.png", link: first.id }] };
  await show(page, REVIEW_PATH, { ...world, live: linked });
  const edits: unknown[] = [];
  await page.route("**/api/v2/notes/*", async (route) => {
    if (route.request().method() === "PATCH") edits.push({ url: route.request().url(), body: route.request().postDataJSON() });
    await route.fulfill({ json: { notes: [] } });
  });
  // One Save, on the linked note too unless a person unchecks it.
  await pick(page, "ee-page-look/profile/desktop/light.png");
  await page.locator('[data-notes] [data-note="n1"] [data-edit]').click();
  await page.locator("textarea[data-edit-words]").fill("Keep the card where it was");
  await expect(page.locator("[data-edit-note] .bp-check")).toHaveText("Also on the linked note");
  await expect(page.locator("[data-save-linked]")).toBeChecked();
  await page.locator("[data-save-note]").click();
  await expect.poll(() => edits).toEqual([{ url: expect.stringContaining("/api/v2/notes/n1"), body: { words: "Keep the card where it was", linked: true } }]);
  await page.locator('[data-notes] [data-note="n1"] [data-edit]').click();
  await page.locator("textarea[data-edit-words]").fill("Only here");
  await page.locator("[data-edit-note] .bp-check").click();
  await expect(page.locator("[data-save-linked]")).not.toBeChecked();
  await page.locator("[data-save-note]").click();
  await expect.poll(() => edits.length).toBe(2);
  expect(edits[1]).toEqual({ url: expect.stringContaining("/api/v2/notes/n1"), body: { words: "Only here", linked: false } });
});

test("next and previous step on from a film", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/checkout/desktop.webm");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/checkout/desktop.webm");
  await page.getByRole("button", { name: "Next picture" }).click();
  await expect(page.locator(current)).not.toHaveAttribute("data-picture", "ee-page-look/checkout/desktop.webm");
  await page.getByRole("button", { name: "Previous picture" }).click();
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/checkout/desktop.webm");
});

test("the share panel opens without an error when the work has no links", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.locator("[data-share]").click();
  await expect(page.locator("[data-make-share]")).toBeVisible();
  await page.waitForTimeout(300);
  await expect(page.locator("[data-shares] [role=alert]")).toHaveCount(0);
});

// Full screen never scrolls: the pictures take the height the rest leaves, and a long review
// scrolls within itself with its buttons in sight.
test("full screen fits the window, with a long review scrolling within itself", async ({ page }) => {
  const world = WORK["needs-change"]!.world;
  const live = world.live as import("../src/proof").Snapshot & { kind: "snapshot" };
  const first = live.notes![0]!;
  const long = Array.from({ length: 6 }, (_, k) => ({ ...first, id: `long${k}`, words: `${first.words} `.repeat(8) }));
  await show(page, REVIEW_PATH, { ...world, live: { ...live, notes: [...live.notes!, ...long] } });
  await page.keyboard.press("f");
  const table = page.locator(".table[data-full]");
  await expect(table).toBeVisible();
  await expect
    .poll(() =>
      table.evaluate((t) => {
        const bottom = Math.max(...[...t.children].map((c) => c.getBoundingClientRect().bottom));
        return bottom <= innerHeight + 1 && t.scrollHeight <= t.clientHeight + 1;
      }),
    )
    .toBe(true);
  await expect(page.locator('[data-say="looks_right"]')).toBeInViewport();
  await expect(page.locator('[data-stage] [data-side="after"]').first()).toBeInViewport({ ratio: 1 });
});

// The review is a dialog over the work page: the page under it takes no focus while it is open,
// the review has the focus once it opens, and closing it gives the focus back to its button.
test("the review holds the focus while open and gives it back to its button", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  const button = page.locator("[data-open-review]");
  await button.click();
  const review = page.locator("[data-review]");
  await expect(review).toBeFocused();
  // Drawn as ever while it has the focus: square, unringed.
  await expect(review).toHaveCSS("border-radius", "0px");
  await expect(review).toHaveCSS("outline-style", "none");
  expect(await button.evaluate((b) => b.closest("[inert]") !== null)).toBe(true);
  await page.keyboard.press("Escape");
  await expect(review).toHaveCount(0);
  await expect(button).toBeFocused();
  expect(await button.evaluate((b) => b.closest("[inert]") === null)).toBe(true);
});

test("a picture on the work page opens the review on it, in its change when many show it", async ({ page }) => {
  await show(page, WORK_PATH, WORK.changes!.world);
  const review = page.locator("[data-review]");
  // Settings changed alone, so it is the large one; the second change is the dark pictures'.
  for (const [way, key, pass] of [
    ["[data-first]", "ee-page-look/settings/desktop/light.png", "rest"],
    ["[data-shared-change] >> nth=1", "ee-page-look/profile/desktop/dark.png", "changes"],
  ] as const) {
    const from = page.locator(way);
    await from.click();
    await expect(review).toHaveAttribute("data-pass", pass);
    await expect(page.locator("[data-stage]")).toHaveAttribute("data-key", key);
    await page.keyboard.press("Escape");
    await expect(review).toHaveCount(0);
    await expect(from).toBeFocused();
    // The way back is a step of the browser's, made a moment later.
    await expect(page).not.toHaveURL(/#review$/);
  }
});

test("Review opens on the large picture while it waits", async ({ page }) => {
  await show(page, WORK_PATH, WORK.changes!.world);
  await page.locator("[data-open-review]").click();
  const stage = page.locator("[data-stage]");
  await expect(stage).toHaveAttribute("data-key", "ee-page-look/settings/desktop/light.png");
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(stage).not.toHaveAttribute("data-key", "ee-page-look/settings/desktop/light.png");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
  // It looks right now, so Review goes on to what still waits.
  await page.locator("[data-open-review]").click();
  await expect(stage).toHaveAttribute("data-key", "ee-page-look/profile/desktop/light.png");
});

test("a new run opens the review again on what waits, not on the picture it was opened from", async ({ page }) => {
  const world = WORK.changes!.world;
  const live = world.live as Snapshot;
  const socket = await serve(page, world);
  await page.goto(WORK_PATH);
  await settled(page, true);
  const from = page.locator("[data-shared-change]").nth(1);
  await from.click();
  const stage = page.locator("[data-stage]");
  await expect(stage).toHaveAttribute("data-key", "ee-page-look/profile/desktop/dark.png");
  const run = live.runs[0]!;
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, runs: [{ ...run, id: "r9" }, ...live.runs] });
  await expect(stage).toHaveAttribute("data-key", "ee-page-look/profile/desktop/light.png");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
  await expect(from).toBeFocused();
});

test("after the last picture the review goes back to the work, once its stamp was seen", async ({ page }) => {
  await show(page, WORK_PATH, oneChange(60));
  const url = page.url();
  await page.locator("[data-open-review]").click();
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator("[data-stamp][data-fresh]")).toBeVisible();
  const from = Date.now();
  await expect(page.locator("[data-review]")).toHaveCount(0);
  // Long enough to see the stamp: a second, less what the page took to say it showed.
  expect(Date.now() - from).toBeGreaterThan(500);
  await expect(page).toHaveURL(url);
});

test("after the last picture a person who does something more stays in the review", async ({ page }) => {
  await show(page, REVIEW_PATH, oneChange(60));
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator("[data-stamp][data-fresh]")).toBeVisible();
  await page.keyboard.press("n");
  await expect(page.locator("textarea[data-words]")).toBeVisible();
  // Longer than the review waits before it closes.
  await page.waitForTimeout(1500);
  await expect(page.locator("textarea[data-words]")).toBeVisible();
});

test("after the last picture words not sent yet keep the review open", async ({ page }) => {
  await show(page, REVIEW_PATH, oneChange(60));
  await onScreen(page);
  await page.keyboard.press("n");
  await page.locator("textarea[data-words]").fill("the banner is too loud");
  await page.locator('[data-say="looks_right"]').click();
  await expect(page.locator("[data-stamp][data-fresh]")).toBeVisible();
  // Longer than the review waits before it closes.
  await page.waitForTimeout(1500);
  await expect(page.locator("textarea[data-words]")).toHaveValue("the banner is too loud");
});

for (const [what, act] of [
  ["opens the proof", (page: Page) => page.keyboard.press("p")],
  ["compares another way", (page: Page) => page.keyboard.press("2")],
  ["presses the picture", (page: Page) => page.locator("[data-stage]").click()],
  ["takes it back", (page: Page) => page.keyboard.press("u")],
] as const)
  test(`after the last picture a person who ${what} stays in the review`, async ({ page }) => {
    await show(page, REVIEW_PATH, oneChange(60));
    await onScreen(page);
    await page.keyboard.press("y");
    await expect(page.locator("[data-stamp][data-fresh]")).toBeVisible();
    await act(page);
    await page.waitForTimeout(1500);
    await expect(page.locator("[data-review]")).toBeVisible();
  });

test("after the last picture one that came to wait meanwhile keeps the review open", async ({ page }) => {
  const world = oneChange(60);
  const live = structuredClone(world.live) as Snapshot;
  const [run] = live.runs;
  const checks = run!.checks;
  const look = checks.find((c) => c.look)!;
  const later = look.look!.items.pop()!;
  const socket = await serve(page, { ...world, live: { ...live, kind: "snapshot" } });
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator("[data-stamp][data-fresh]")).toBeVisible();
  const more = { ...look, look: { ...look.look!, items: [...look.look!.items, { ...later, comparison: { ...later.comparison!, spots: [{ ...later.comparison!.spots![0]!, change: "another" }] } }] } };
  const verdicts = look.look!.items.map((p) => ({ check: look.id, picture: p.name, key: look.keys![p.name]!, by: "mara", at: live.runs[0]!.opened, run: run!.id, head: run!.head }));
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, verdicts, runs: [{ ...run!, checks: checks.map((c) => (c === look ? more : c)) }, ...live.runs.slice(1)] });
  await page.waitForTimeout(1500);
  await expect(page.locator("[data-review]")).toBeVisible();
});

test("after the last picture the review waits for the host: a late refusal is said in it, a late yes closes it", async ({ page }) => {
  await show(page, REVIEW_PATH, oneChange(60));
  let refuse = true;
  await page.route("**/said", async (route) => {
    // Longer than the stamp shows.
    await new Promise((done) => setTimeout(done, 1500));
    await route.fulfill(refuse ? { status: 403, json: { error: "no write access" } } : { json: {} });
  });
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.getByRole("alert")).toContainText("no write access");
  await page.waitForTimeout(1200);
  await expect(page.locator("[data-review]")).toBeVisible();
  refuse = false;
  await page.keyboard.press("y");
  await page.waitForTimeout(1200);
  await expect(page.locator("[data-review]"), "no answer yet").toBeVisible();
  await expect(page.locator("[data-review]")).toHaveCount(0);
});

test("the browser's Back closes the review and stays on the work, and Forward opens it", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  const review = page.locator("[data-review]");
  const url = page.url();
  await page.locator("[data-open-review]").click();
  await expect(review).toBeVisible();
  await page.goBack();
  await expect(review).toHaveCount(0);
  expect(page.url()).toBe(url);
  await page.goForward();
  await expect(review).toBeVisible();
  // Closed by Esc, it leaves no step behind: Back leaves the work.
  await page.keyboard.press("Escape");
  await expect(review).toHaveCount(0);
  await expect(page).toHaveURL(url);
  await page.goBack();
  expect(page.url()).toBe("about:blank");
});

test("a review a link opened closes on the work by Esc", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`${WORK_PATH}$`));
  await page.goBack();
  expect(page.url()).toBe("about:blank");
});

test("a review opened again right after it closed stays open, one step from the work", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  const review = page.locator("[data-review]");
  const url = page.url();
  await page.locator("[data-open-review]").click();
  await expect(review).toBeVisible();
  // Both in one go, before the browser has gone back over the step.
  const closed = await page.evaluate(() => {
    document.querySelector("[data-review]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    const gone = !document.querySelector("[data-review]");
    document.querySelector<HTMLElement>("[data-open-review]")!.click();
    return gone;
  });
  expect(closed).toBe(true);
  await expect(review).toBeVisible();
  await expect(page).toHaveURL(`${url}#review`);
  await page.goBack();
  await expect(review).toHaveCount(0);
  await page.goBack();
  expect(page.url()).toBe("about:blank");
});

test("Back keeps the review open over words not sent yet, as Esc does", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.locator("[data-open-review]").click();
  await onScreen(page);
  await page.keyboard.press("n");
  const words = page.locator("textarea[data-words]");
  await words.fill("Too tight");
  // The rest of the proof and the keys may lie over the words, so they make way for them.
  await page.locator("[data-open-proof]").click();
  await expect(page.locator(".rv-proof")).toHaveCount(1);
  await page.keyboard.press("?");
  await expect(page.locator("[data-keys]")).toHaveCount(1);
  await page.evaluate(
    () =>
      new Promise<void>((done) => {
        addEventListener("popstate", () => done(), { once: true });
        history.back();
      }),
  );
  await expect(page).toHaveURL(/#review$/);
  await expect(words).toHaveValue("Too tight");
  await expect(page.locator(".rv-proof")).toHaveCount(0);
  await expect(page.locator("[data-keys]")).toHaveCount(0);
  await expect(page.locator("[data-held]")).toBeVisible();
  await expect(words).toBeFocused();
  await words.fill("");
  await page.goBack();
  await expect(page.locator("[data-review]")).toHaveCount(0);
  await expect(page).toHaveURL(new RegExp(`${WORK_PATH}$`));
});

test("words not sent yet stay with their picture, and Esc goes back to them before it leaves the review", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const words = page.locator("textarea[data-words]");
  const first = (await page.locator(current).getAttribute("data-picture"))!;
  await page.keyboard.press("n");
  await words.fill("Too tight");
  // Esc leaves the words where they are, so the keys work again.
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toBeFocused();
  await expect(words).toHaveValue("Too tight");
  await page.keyboard.press("n");
  await expect(words, "N goes back to them").toBeFocused();
  await expect(words).toHaveValue("Too tight");
  await page.keyboard.press("Escape");
  await page.keyboard.press("j");
  await expect(page.locator(current)).not.toHaveAttribute("data-picture", first);
  await expect(words, "the next picture has none of them").toHaveCount(0);
  await page.keyboard.press("n");
  await expect(words).toHaveValue("");
  await page.keyboard.press("Escape");
  await expect(words, "a note without words goes").toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.locator(current)).toHaveAttribute("data-picture", first);
  await expect(words).toBeFocused();
  await expect(words).toHaveValue("Too tight");
  await expect(page.locator("[data-held]")).toHaveText("Not sent yet. Add the note or cancel it first.");
  await page.locator("[data-cancel-note]").click();
  await expect(words).toHaveCount(0);
  await expect(page.locator("[data-review]")).toBeFocused();
  await page.keyboard.press("n");
  await expect(words, "cancelled, its words are gone").toHaveValue("");
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
});

/** Holds back the host's answer to a new note until the returned function refuses it. Called
 * after `show`, whose own answer to every note it goes before. */
async function refusesLate(page: Page): Promise<() => void> {
  let refuse = () => {};
  const late = new Promise<void>((done) => (refuse = done));
  await page.route("**/api/v2/runs/*/notes", async (route) => {
    await late;
    await route.fulfill({ status: 403, json: { error: "no write access" } });
  });
  return refuse;
}

test("a note refused late goes back to its picture, above the words written there since", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const refuse = await refusesLate(page);
  const words = page.locator("textarea[data-words]");
  const first = (await page.locator(current).getAttribute("data-picture"))!;
  await page.keyboard.press("n");
  await words.fill("Too tight");
  await page.keyboard.press("Control+Enter");
  await expect(words).toHaveCount(0);
  await page.keyboard.press("n");
  await words.fill("Too dark");
  await page.keyboard.press("Escape");
  await page.keyboard.press("j");
  await expect(page.locator(current)).not.toHaveAttribute("data-picture", first);
  refuse();
  await expect(page.locator("[data-review] [role=alert]")).toContainText("no write access");
  await expect(words, "not on the picture shown").toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.locator(current)).toHaveAttribute("data-picture", first);
  await expect(words).toHaveValue("Too tight\n\nToo dark");
});

test("a note refused after the review was opened again is there to write again", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  const refuse = await refusesLate(page);
  const review = page.locator("[data-review]");
  const words = page.locator("textarea[data-words]");
  await page.locator("[data-open-review]").click();
  await onScreen(page);
  const first = (await page.locator(current).getAttribute("data-picture"))!;
  await page.keyboard.press("n");
  await words.fill("Too tight");
  await page.keyboard.press("Control+Enter");
  await page.keyboard.press("Escape");
  await expect(review).toHaveCount(0);
  await page.locator("[data-open-review]").click();
  await onScreen(page);
  // It opens on the next picture that waits, since this one has a note as far as the page knows.
  await pick(page, first);
  await expect(words).toHaveCount(0);
  refuse();
  await expect(words).toHaveValue("Too tight");
});

test("the line that an edit is not saved goes once the edit is cancelled", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/light.png");
  await page.locator('[data-notes] [data-note="n1"] [data-edit]').click();
  await expect(page.locator("textarea[data-edit-words]")).toBeFocused();
  await page.locator("[data-review]").focus();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-held]")).toHaveText("Not saved yet. Save it or cancel it first.");
  await page.locator("[data-edit-note]").getByRole("button", { name: "Cancel" }).click();
  await expect(page.locator("textarea[data-edit-words]")).toHaveCount(0);
  await expect(page.locator("[data-held]")).toHaveCount(0);
});

test("the line about words not sent names the note on the picture shown, not an edit left on another", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/light.png");
  await page.locator('[data-notes] [data-note="n1"] [data-edit]').click();
  await expect(page.locator("textarea[data-edit-words]")).toBeFocused();
  await page.locator("[data-review]").focus();
  await page.keyboard.press("j");
  await expect(page.locator("textarea[data-edit-words]")).toHaveCount(0);
  await page.keyboard.press("n");
  await page.locator("textarea[data-words]").fill("Too tight");
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-held]")).toHaveText("Not sent yet. Add the note or cancel it first.");
});

/** Opens the review, and what sends the page a new run in which `change` was done to the first
 * picture and to what it shows (its key). */
async function untilNewRun(page: Page) {
  const world = WORK["waits-for-you"]!.world;
  const live = structuredClone(world.live) as { kind: "snapshot" } & Snapshot;
  const socket = await serve(page, world);
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await onScreen(page);
  const first = (await page.locator(current).getAttribute("data-picture"))!;
  return async (change: object, key?: string) => {
    const next = live.runs.find((r) => r.id === "r2")!;
    Object.assign(next, { id: "r4", opened: NOW - 100 });
    const check = next.checks.find((c) => c.look)!;
    const picture = check.look!.items.find((i) => first.endsWith(i.name))!;
    Object.assign(picture, change);
    if (key) check.keys![picture.name] = key;
    socket.send({ ...live, seq: live.seq + 1, runs: [next, ...live.runs.filter((r) => r !== next)] });
    await expect(page.locator("[data-let-go]")).toBeVisible();
    await expect(page.locator(current)).toHaveAttribute("data-picture", first);
    await expect(page.locator("textarea[data-words]")).toHaveValue("Too tight");
  };
}
const NO_BEFORE = { change: "new", before: null, comparison: null };

/** Marks a spot of the `side` picture, as a person drags on it. */
async function drag(page: Page, side: "before" | "after") {
  const box = (await page.locator(`[data-stage] [data-draw="${side}"]`).boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.5, { steps: 5 });
  await page.mouse.up();
}

/** Adds the note being written, and what the page asks the host to keep. */
async function added(page: Page) {
  const sent = page.waitForRequest("**/api/v2/runs/r4/notes");
  await page.locator("[data-add-note]").click();
  return (await sent).postDataJSON();
}

test("words meant for both sides say they go to the one side a new run has", async ({ page }) => {
  const newRun = await untilNewRun(page);
  await page.keyboard.press("n");
  await expect(page.locator("[data-compose] .label")).toHaveText("Note 1 on After");
  await page.locator("textarea[data-words]").fill("Too tight");
  await page.getByText("Both sides", { exact: true }).click();
  await expect(page.locator("[data-compose] .label")).toHaveText("Note 1 on Before and After");
  await newRun(NO_BEFORE);
  await expect(page.locator("[data-both]")).toHaveCount(0);
  expect(await added(page)).toMatchObject({ side: "after", words: "Too tight" });
});

test("a mark on a side a new run has not is let go of, and the note shows where it goes", async ({ page }) => {
  test.skip(test.info().project.name === "mobile", "a phone shows one side at a time");
  const newRun = await untilNewRun(page);
  await drag(page, "before");
  await expect(page.locator("[data-compose] .label")).toHaveText("Note 1 on Before");
  await page.locator("textarea[data-words]").fill("Too tight");
  await newRun(NO_BEFORE);
  await expect(page.locator('[data-draw="after"] [data-draft]')).toHaveAttribute("style", /width: 100%; height: 100%/);
  expect(await added(page)).toMatchObject({ side: "after", region: { x: 0, y: 0, w: 1, h: 1 } });
});

test("a mark on a picture a new run changed is let go of until it is marked again", async ({ page }) => {
  test.skip(test.info().project.name === "mobile", "a phone draws by its own gestures");
  const newRun = await untilNewRun(page);
  await drag(page, "after");
  await page.locator("textarea[data-words]").fill("Too tight");
  await newRun({}, "another-picture");
  await expect(page.locator('[data-draw="after"] [data-draft]')).toHaveAttribute("style", /width: 100%; height: 100%/);
  await onScreen(page);
  await drag(page, "after");
  await expect(page.locator("[data-let-go]")).toHaveCount(0);
  await expect(page.locator("textarea[data-words]")).toHaveValue("Too tight");
  const { side, region } = await added(page);
  expect(side).toBe("after");
  expect(region.w).toBeCloseTo(0.3, 1);
});

test("a refused note comes back with its own mark, not that of a note begun since", async ({ page }) => {
  test.skip(test.info().project.name === "mobile", "a phone shows one side at a time");
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  const refuse = await refusesLate(page);
  await page.locator("[data-open-review]").click();
  await onScreen(page);
  const first = (await page.locator(current).getAttribute("data-picture"))!;
  await drag(page, "before");
  await page.locator("textarea[data-words]").fill("Too tight");
  await page.keyboard.press("Control+Enter");
  await page.keyboard.press("Escape");
  await page.locator("[data-open-review]").click();
  await pick(page, first);
  await page.keyboard.press("n");
  await expect(page.locator("[data-compose] .label")).toHaveText("Note 2 on After");
  refuse();
  await expect(page.locator("textarea[data-words]")).toHaveValue("Too tight");
  await expect(page.locator("[data-compose] .label")).toHaveText("Note 1 on Before");
  await expect(page.locator('[data-draw="before"] [data-draft]')).toHaveCount(1);
  await expect(page.locator("[data-let-go]")).toHaveCount(0);
});

test("a note says it goes on now's picture beside an earlier run, also without a before", async ({ page }) => {
  const live = structuredClone(STRIP.world.live) as { kind: "snapshot" } & Snapshot;
  for (const run of live.runs)
    for (const p of run.checks.flatMap((c) => c.look?.items ?? [])) if (STRIP.still.endsWith(p.name)) Object.assign(p, NO_BEFORE);
  await show(page, REVIEW_PATH, { ...STRIP.world, live });
  await pick(page, STRIP.still);
  await page.keyboard.press("n");
  await expect(page.locator("[data-compose] .label")).toHaveText("Note 1 on Now");
});

test("a mark on a film keeps the moment it was drawn at while its words wait", async ({ page }) => {
  test.skip(test.info().project.name === "mobile", "a phone draws by its own gestures");
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  const film = "ee-page-look/checkout/desktop.webm";
  await pick(page, film);
  const layer = page.locator('[data-stage] [data-draw="after"]');
  const clock = page.locator("[data-stage] [data-clock]");
  await expect.poll(() => page.locator('[data-stage] video[data-side="after"]').evaluate((v) => (v as HTMLVideoElement).readyState)).toBeGreaterThan(0);
  // The clock is held halfway between two hundredths, where every place must round the same.
  await page.evaluate(() => {
    const frame = window.requestAnimationFrame;
    performance.now = () => 0;
    window.requestAnimationFrame = (run) => frame.call(window, () => run(45));
  });
  await layer.click();
  await expect(clock).toHaveText("0.05 s");
  await drag(page, "after");
  await page.locator("textarea[data-words]").fill("Too tight");
  await page.keyboard.press("Escape");
  await page.keyboard.press("j");
  await expect(page.locator("textarea[data-words]")).toHaveCount(0);
  await pick(page, film);
  await expect(clock).toHaveText("0.00 s");
  await expect(page.locator("[data-compose] .label")).toContainText("at 0.05 s");
  const sent = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/notes"));
  await page.locator("[data-add-note]").click();
  expect((await sent).postDataJSON().time).toBe(0.05);
});

test("a mark on the before film is at that film's own moment", async ({ page }) => {
  test.skip(test.info().project.name === "mobile", "a phone shows one side at a time");
  await show(page, REVIEW_PATH, ALIGNED);
  await pick(page, STRIP.film);
  await page.locator('[data-strip] [data-dot="base"] button').click();
  await expect(page.locator('[data-stage] [data-lane="before"] [data-mark="paid"]')).toBeVisible();
  // 60% along the before film is at 0.96 s and the after film at 1.56 s.
  const timeline = page.locator("[data-stage] .timeline");
  await timeline.click({ position: { x: (await timeline.boundingBox())!.width * 0.6, y: 4 } });
  await drag(page, "before");
  await page.locator("textarea[data-words]").fill("Too tight");
  const sent = page.waitForRequest((r) => r.method() === "POST" && r.url().endsWith("/notes"));
  await page.locator("[data-add-note]").click();
  const { side, time } = (await sent).postDataJSON();
  expect(side).toBe("before");
  expect(time).toBeCloseTo(0.96, 1);
});

test("the line about words not sent stays while another picture's note is refused", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const refuse = await refusesLate(page);
  const words = page.locator("textarea[data-words]");
  await page.keyboard.press("n");
  await words.fill("Too tight");
  await page.keyboard.press("Control+Enter");
  await page.keyboard.press("j");
  await page.keyboard.press("n");
  await words.fill("Too dark");
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-held]")).toBeVisible();
  refuse();
  await expect(page.locator("[data-review] [role=alert]")).toContainText("no write access");
  await expect(page.locator("[data-held]")).toBeVisible();
  await expect(words).toHaveValue("Too dark");
});

test("a tap on the picture keeps the words of the note being written", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await onScreen(page);
  await page.keyboard.press("n");
  await page.locator("textarea[data-words]").fill("Too tight");
  const box = (await page.locator('[data-stage] [data-draw="after"]').boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(page.locator("textarea[data-words]")).toHaveValue("Too tight");
});

test("words of a picture split off its change go along with it", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  const words = page.locator("textarea[data-words]");
  const first = (await page.locator(current).getAttribute("data-picture"))!;
  await page.keyboard.press("n");
  await words.fill("Too tight");
  await page.keyboard.press("Escape");
  await page.keyboard.press("x");
  await expect(words).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveAttribute("data-pass", "rest");
  await expect(page.locator(current)).toHaveAttribute("data-picture", first);
  await expect(words).toHaveValue("Too tight");
});

test("Tab switches pass from the review, and moves the focus on from a control a person tabbed to", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  const review = page.locator("[data-review]");
  await page.keyboard.press("Tab");
  await expect(review).toHaveAttribute("data-pass", "rest");
  // A control reached by the keyboard keeps Tab for the next control.
  await page.keyboard.press("Shift+Tab");
  const focused = () => page.evaluate(() => document.activeElement?.closest("[data-review]") !== null && document.activeElement !== document.querySelector("[data-review]"));
  await expect.poll(focused).toBe(true);
  const on = await page.evaluate(() => document.activeElement?.outerHTML.slice(0, 80));
  await page.keyboard.press("Tab");
  await expect(review).toHaveAttribute("data-pass", "rest");
  expect(await page.evaluate(() => document.activeElement?.outerHTML.slice(0, 80))).not.toBe(on);
});

test("Esc closes the phone's sheet index before it leaves the review", async ({ page }) => {
  test.skip(test.info().project.name !== "mobile", "only a phone pulls up its index");
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.locator("[data-open-index]").click();
  await expect(page.locator("[data-open-index]")).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-open-index]")).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("[data-review]")).toBeVisible();
});

test("Esc lets go of a drawn region before it leaves the review", async ({ page }) => {
  test.skip(test.info().project.name === "mobile", "a phone draws by its own gestures");
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const box = (await page.locator('[data-stage] [data-draw="after"]').boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.5, { steps: 5 });
  await page.mouse.up();
  await expect(page.locator("form[data-compose]")).toBeVisible();
  // The focus elsewhere in the review, Esc still lets go of the region first.
  await page.locator("[data-review]").focus();
  await page.keyboard.press("Escape");
  await expect(page.locator("form[data-compose]")).toHaveCount(0);
  await expect(page.locator("[data-review]")).toBeVisible();
});

test("words written outside the review never keep it open", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.evaluate(() => {
    const words = document.createElement("textarea");
    words.value = "a draft of the page's own";
    document.body.append(words);
  });
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
});

test("a change of 155 pictures: stepping, looks right, the host's answers and Undo stay in place and fetch only what is near", async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { decodes: number };
    w.decodes = 0;
    const decode = HTMLImageElement.prototype.decode;
    HTMLImageElement.prototype.decode = function () {
      w.decodes += 1;
      return decode.call(this);
    };
  });
  const decodes = () => page.evaluate(() => (window as unknown as { decodes: number }).decodes);
  const socket = await serve(page, SHARED);
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await onScreen(page);
  const change = page.locator("[data-change-key]");
  if (test.info().project.name === "desktop") await expect(change).toHaveAttribute("data-size", "155");
  const opened = await decodes();
  expect(opened, "a before and an after of the few near ones, not all 310").toBeLessThan(24);
  for (const _ of Array.from({ length: 5 })) {
    await page.keyboard.press("l");
    await onScreen(page);
  }
  expect((await decodes()) - opened, "each step fetches only the one that came near").toBeLessThan(24);

  await page.keyboard.press("y");
  const waits = page.locator("[data-spots] [data-verdict=none]");
  const stage = page.locator("[data-stage]");
  await onScreen(page);
  // The review went on to the rest; the change it left looks right.
  await expect(stage).toHaveAttribute("data-key", "ee-page-look/screen-039/mobile/dark.png");
  const at = await stage.boundingBox();
  const live = SHARED.live as Snapshot;
  const run = live.runs[0]!;
  const check = run.checks.find((c) => c.id === "ee-page-look")!;
  check.look!.items.slice(0, 155).forEach((p, k) => {
    const verdict = { check: check.id, picture: p.name, key: check.keys![p.name]!, by: "mara", at: NOW, run: run.id, head: run.head };
    socket.send({ kind: "work", seq: live.seq + 1 + k, change: { kind: "verdict", verdict } });
  });
  await page.waitForTimeout(500);
  await expect(stage, "the answers leave the picture shown").toHaveAttribute("data-key", "ee-page-look/screen-039/mobile/dark.png");
  expect(await stage.boundingBox(), "and nothing moves").toEqual(at);
  await page.keyboard.press("u");
  await expect(stage, "Undo goes back to the change").toHaveAttribute("data-key", /screen-0(01|02)/);
  await expect(waits).toHaveCount(155);
});

test("a looks right the host takes back, from among many, waits again at once", async ({ page }) => {
  const socket = await serve(page, SHARED);
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  const live = SHARED.live as Snapshot;
  const run = live.runs[0]!;
  const check = run.checks.find((c) => c.id === "ee-page-look")!;
  const three = check.look!.items.slice(0, 3);
  const tile = (name: string) => page.locator(`[data-spots] [data-picture="${check.id}/${name}"]`);
  three.forEach((p, k) =>
    socket.send({ kind: "work", seq: live.seq + 1 + k, change: { kind: "verdict", verdict: { check: check.id, picture: p.name, key: check.keys![p.name]!, by: "mara", at: NOW, run: run.id, head: run.head } } }),
  );
  for (const p of three) await expect(tile(p.name)).toHaveAttribute("data-verdict", "looks_right");
  socket.send({ kind: "work", seq: live.seq + 4, change: { kind: "withdrawn", check: check.id, picture: three[0]!.name } });
  await expect(tile(three[0]!.name)).toHaveAttribute("data-verdict", "none");
  await expect(tile(three[1]!.name)).toHaveAttribute("data-verdict", "looks_right");
  await expect(tile(three[2]!.name)).toHaveAttribute("data-verdict", "looks_right");
});
