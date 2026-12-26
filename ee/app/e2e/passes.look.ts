// Review in two passes: first the changes many pictures show, each judged and noted once, the
// biggest first; then the rest alone in the tool's order. Tab switches pass, P opens the rest of
// the proof, F grows the picture, Shift+Y picks how far looks right reaches and y reuses it.

import { type Page, expect, test } from "@playwright/test";
import { onScreen, openIndex, pick, settled, show } from "./host";
import { REVIEW_PATH, WORK, WORK_PATH } from "./states";

const CHANGES = WORK.changes!.world;
const current = "[data-picture][aria-current=true]";
const picture = (page: Page, name: string) => page.locator(`[data-picture="ee-page-look/${name}"]`);
const spots = (page: Page) => page.locator("[data-spots] [data-picture]");
const LIGHT = ["profile/desktop/light.png", "profile/mobile/light.png", "team/desktop/light.png"];
const DARK = ["profile/desktop/dark.png", "profile/mobile/dark.png"];

/** The names of the pictures whose changed spots show under the stage. */
const spotNames = (page: Page) => spots(page).evaluateAll((all) => all.map((e) => e.getAttribute("data-picture")!.replace("ee-page-look/", "")));

test("the work page opens the review, which fills the window and never scrolls", async ({ page }) => {
  await show(page, WORK_PATH, CHANGES);
  await page.locator("[data-open-review]").click();
  await expect(page.locator("[data-review]")).toBeVisible();
  await expect(page).toHaveURL(/#review$/);
  // It covers the window exactly, and nothing in it but its sidebar and stage moves.
  const box = (await page.locator("[data-review]").boundingBox())!;
  expect([box.x, box.y, box.width, box.height]).toEqual([0, 0, page.viewportSize()!.width, page.viewportSize()!.height]);
  expect(await page.locator("[data-review]").evaluate((r) => r.scrollHeight <= r.clientHeight)).toBe(true);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
  await expect(page).not.toHaveURL(/#review$/);
});

test("a narrow phone's foot keeps the place among the changes on one line", async ({ page }) => {
  test.skip(test.info().project.name !== "mobile", "only a phone has the foot");
  await page.setViewportSize({ width: 360, height: 740 });
  await show(page, REVIEW_PATH, CHANGES);
  const place = page.locator("[data-open-index] [data-position]");
  await expect(place).toHaveText("Change 1 of 2");
  expect((await place.boundingBox())!.height, "one line").toBeLessThan(30);
  const [handle, first, last] = await Promise.all([page.locator("[data-open-index]"), page.locator("[data-open-index] .grab"), place].map((l) => l.boundingBox()));
  expect(first!.x, "nothing runs out on the left").toBeGreaterThanOrEqual(handle!.x);
  expect(last!.x + last!.width, "nor on the right").toBeLessThanOrEqual(handle!.x + handle!.width);
});

test("pass 1 lists changes biggest first and y judges every picture of one", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await expect(page.locator("[data-review]")).toHaveAttribute("data-pass", "changes");
  await expect(page.locator("[data-change-key]")).toHaveCount(2);
  await expect(page.locator("[data-change-key]").nth(0)).toHaveAttribute("data-size", "3");
  await expect(page.locator("[data-change-key]").nth(1)).toHaveAttribute("data-size", "2");
  expect(await spotNames(page)).toEqual(LIGHT);
  await onScreen(page);
  await page.keyboard.press("y");
  // On to the next change that waits, the first all looking right.
  expect(await spotNames(page)).toEqual(DARK);
  await openIndex(page);
  await expect(page.locator("[data-change-key]").nth(0).locator(".bp-mark-strong.is-ok")).toBeVisible();
  await page.keyboard.press("k");
  for (const name of LIGHT) await expect(picture(page, name)).toHaveAttribute("data-verdict", "looks_right");
});

test("y says looks right on the rest of a change one picture of which looked right before", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["changes-begun"]!.world);
  // It opens on the first that waits; back to the one that looks right, as a click on the change opens.
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/mobile/light.png");
  await page.keyboard.press("h");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/desktop/light.png");
  await expect(page.locator('[data-say="looks_right"]')).toHaveAttribute("aria-pressed", "false");
  await onScreen(page);
  await page.keyboard.press("y");
  await page.keyboard.press("k");
  for (const name of LIGHT) await expect(picture(page, name)).toHaveAttribute("data-verdict", "looks_right");
});

test("x splits a picture off its change, which then waits in the rest", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await page.keyboard.press("l");
  await expect(page.locator(current)).toHaveAttribute("data-picture", "ee-page-look/profile/mobile/light.png");
  await page.keyboard.press("x");
  expect(await spotNames(page)).toEqual(["profile/desktop/light.png", "team/desktop/light.png"]);
  await page.keyboard.press("Tab");
  await openIndex(page);
  await expect(picture(page, "profile/mobile/light.png")).toBeVisible();
});

test("a note on a change shows on every picture of it", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  let asked: Record<string, unknown> | undefined;
  await page.route("**/notes", async (route) => {
    asked = route.request().postDataJSON();
    await route.fulfill({ status: 201, json: {} });
  });
  await page.keyboard.press("n");
  await page.locator("textarea[data-words]").fill("The banner pushes the form down");
  await page.locator("[data-add-note]").click();
  await expect.poll(() => asked?.["also"]).toEqual(["profile/mobile/light.png", "team/desktop/light.png"]);
  // Shown at once on each picture of the change, as one note.
  for (const name of LIGHT) {
    await pick(page, `ee-page-look/${name}`);
    await expect(page.locator("[data-notes] [data-note]")).toHaveCount(1);
    await expect(page.locator("[data-notes]")).toContainText("The banner pushes the form down");
    await expect(page.locator("[data-on-change]")).toContainText("2 more pictures");
  }
});

const [MOST, SOME, OTHER] = ["team/desktop/light.png", "profile/desktop/light.png", "profile/desktop/dark.png"] as const;

test("y on the picture on which most changed answers for those with some of it", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["changes-less"]!.world);
  expect(await spotNames(page)).toEqual([MOST, SOME, OTHER]);
  await expect(page.locator(current)).toHaveAttribute("data-picture", `ee-page-look/${MOST}`);
  await onScreen(page);
  await page.keyboard.press("y");
  for (const name of [MOST, SOME, OTHER]) await expect(picture(page, name)).toHaveAttribute("data-verdict", "looks_right");
});

test("y on a picture with less never answers for one with more, which shows next", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["changes-less"]!.world);
  await page.keyboard.press("l");
  await expect(page.locator(current)).toHaveAttribute("data-picture", `ee-page-look/${SOME}`);
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(picture(page, SOME)).toHaveAttribute("data-verdict", "looks_right");
  await expect(page.locator(current)).toHaveAttribute("data-picture", `ee-page-look/${MOST}`);
  for (const name of [MOST, OTHER]) await expect(picture(page, name)).not.toHaveAttribute("data-verdict", "looks_right");
  // Undo takes back that one, and the first answers for what is left.
  await page.keyboard.press("u");
  await expect(picture(page, SOME)).not.toHaveAttribute("data-verdict", "looks_right");
});

test("x on the picture that showed all of a change leaves its others in the rest", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["changes-less"]!.world);
  await page.keyboard.press("x");
  await expect(page.locator("[data-review]")).toHaveAttribute("data-pass", "rest");
  await onScreen(page);
  await openIndex(page);
  for (const name of [MOST, SOME, OTHER]) await expect(picture(page, name)).toBeVisible();
});

test("y never answers for a picture whose note is not on the one shown", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["changes-less"]!.world);
  let asked: Record<string, unknown> | undefined;
  await page.route("**/notes", async (route) => {
    asked = route.request().postDataJSON();
    await route.fulfill({ status: 201, json: {} });
  });
  await page.keyboard.press("l");
  await page.keyboard.press("n");
  await page.locator("textarea[data-words]").fill("The banner pushes the form down");
  await page.locator("[data-add-note]").click();
  await expect.poll(() => asked?.["picture"]).toBe(SOME);
  expect(asked?.["also"] ?? []).toEqual([]);
  await pick(page, `ee-page-look/${MOST}`);
  await expect(page.locator("[data-notes] [data-note]")).toHaveCount(0);
  await onScreen(page);
  await page.keyboard.press("y");
  for (const name of [MOST, OTHER]) await expect(picture(page, name)).toHaveAttribute("data-verdict", "looks_right");
  await expect(picture(page, SOME)).not.toHaveAttribute("data-verdict", "looks_right");
});

test("pass 2 follows the tool's order", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await page.keyboard.press("Tab");
  await expect(page.locator("[data-review]")).toHaveAttribute("data-pass", "rest");
  await openIndex(page);
  const listed = await page
    .locator("[data-sidebar] [data-picture]")
    .evaluateAll((all) => all.filter((e) => e.checkVisibility()).map((e) => e.getAttribute("data-picture")!.replace("ee-page-look/", "")));
  expect(listed).toEqual(["settings/desktop/light.png", "billing/desktop/light.png"]);
});

test("Tab switches pass and comes back where it was", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await page.keyboard.press("j");
  expect(await spotNames(page)).toEqual(DARK);
  await page.keyboard.press("Tab");
  await expect(page.locator("[data-review]")).toHaveAttribute("data-pass", "rest");
  await expect(page.locator("[data-spots]")).toHaveCount(0);
  await page.keyboard.press("Tab");
  await expect(page.locator("[data-review]")).toHaveAttribute("data-pass", "changes");
  expect(await spotNames(page)).toEqual(DARK);
});

test("P opens the rest of the proof", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await page.keyboard.press("p");
  const proof = page.locator("[data-proof]");
  await expect(proof).toBeVisible();
  await expect(proof.locator("[data-lane]")).toHaveCount(1);
  await expect(proof.locator('[data-bar="tests"]')).toBeVisible();
  await expect(proof.locator('[data-proof-check="ee-page-look"]')).toBeVisible();
  await page.keyboard.press("p");
  await expect(proof).toHaveCount(0);
});

test("F grows the picture as big as the window allows, and back", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  // The stage's room: wider on a desktop, taller on a phone, where the sidebar sits above it.
  const width = async () => {
    const b = (await page.locator("[data-table]").boundingBox())!;
    return Math.round(b.width * b.height);
  };
  const was = await width();
  await page.keyboard.press("f");
  await expect(page.locator("[data-review]")).toHaveAttribute("data-grown", "");
  await expect(page.locator("[data-sidebar]")).toBeHidden();
  await expect.poll(width).toBeGreaterThan(was);
  await page.keyboard.press("f");
  // A phone keeps its index in a sheet at the bottom, whose handle comes back.
  await expect(page.locator(test.info().project.name === "mobile" ? "[data-open-index]" : "[data-sidebar]")).toBeVisible();
  await expect.poll(width).toBe(was);
});

test("Shift+Y picks how far looks right reaches and y reuses it", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await pick(page, "ee-page-look/profile/desktop/light.png");
  await page.keyboard.press("Shift+Y");
  await expect(page.locator("[data-say-menu]")).toBeVisible();
  // Its viewport: the desktop light and dark.
  await page.keyboard.press("2");
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator("[data-say-menu]")).toBeHidden();
  for (const name of ["profile/desktop/light.png", "profile/desktop/dark.png"]) await expect(picture(page, name)).toHaveAttribute("data-verdict", "looks_right");
  // y alone reaches as far again, on the mobile viewport.
  await pick(page, "ee-page-look/profile/mobile/light.png");
  await onScreen(page);
  await page.keyboard.press("y");
  for (const name of ["profile/mobile/light.png", "profile/mobile/dark.png"]) await expect(picture(page, name)).toHaveAttribute("data-verdict", "looks_right");
});

test("moving on the board shows a tile behind it only within what the stage steps through", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await expect(page.locator("[data-review]")).toHaveAttribute("data-pass", "changes");
  const was = await page.locator(current).getAttribute("data-picture");
  await page.keyboard.press("Shift+Y");
  await expect(page.locator("[data-say-menu]")).toBeVisible();
  // The tile beside it is a picture of the other change: the board marks it, the stage stays.
  const here = page.locator("[data-say-menu] [data-here]");
  const tile = await here.getAttribute("data-reach-tile");
  await page.keyboard.press("ArrowRight");
  await expect(page.locator("[data-say-menu] [data-cursor]")).not.toHaveAttribute("data-reach-tile", tile!);
  await expect(page.locator(current)).toHaveAttribute("data-picture", was!);
  await expect(here).toHaveAttribute("data-reach-tile", tile!);
});

test("a change's spots take the phone's size as the window narrows to one", async ({ page }) => {
  test.skip(test.info().project.name === "mobile", "a desk's window narrows to a phone's");
  await show(page, REVIEW_PATH, CHANGES);
  const cut = page.locator("[data-spots] .rv-spot-cut").first();
  await expect.poll(() => cut.evaluate((c) => c.getBoundingClientRect().width)).toBe(148);
  await page.setViewportSize({ width: 715, height: 900 });
  await expect.poll(() => cut.evaluate((c) => c.getBoundingClientRect().width)).toBe(104);
});

test("the slider moves by keys", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("2");
  const handle = page.locator('[data-stage] .handle[role="slider"]');
  await expect(handle).toHaveAttribute("aria-valuenow", "50");
  await page.keyboard.press("ArrowRight");
  await expect(handle).toHaveAttribute("aria-valuenow", "52");
  await page.keyboard.press("Shift+ArrowLeft");
  await expect(handle).toHaveAttribute("aria-valuenow", "42");
});

// Stills of the review in each pass, grown and with the proof open, light and dark.
const THEMES = ["light", "dark"] as const;
async function stills(page: Page, screen: string) {
  await settled(page, true);
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

test("review: pass 1", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await stills(page, "review/changes");
});

test("review: pass 2", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await page.keyboard.press("Tab");
  await stills(page, "review/rest");
});

test("review: grown", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await page.keyboard.press("f");
  await stills(page, "review/grown");
});

test("review: the proof open", async ({ page }) => {
  await show(page, REVIEW_PATH, CHANGES);
  await page.keyboard.press("p");
  await stills(page, "review/proof");
});
