// The review as a draftsman checking revisions: before and after are revisions A and B of one
// drawing, each with its title strip; a sheet index lists a screen per row and a cell per
// theme and viewport; the cut is a section line, the onion skin tracing paper with a scale bar,
// the difference a redline; looks right is a stamp. A phone has a layout of its own.

import { type Page, expect, test } from "@playwright/test";
import { openIndex, pick, settled, show } from "./host";
import { MANY, REVIEW_PATH, WORK, WORK_PATH } from "./states";

const stage = (page: Page) => page.locator("[data-stage]");
const phoneOnly = () => test.skip(test.info().project.name !== "mobile", "only a phone has this layout");
const deskOnly = () => test.skip(test.info().project.name === "mobile", "a phone has a layout of its own");

test("R on the work page opens the review over it, and Esc goes back", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("r");
  await expect(page.locator("[data-review]")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
  await expect(page.locator("[data-pictures]")).toBeVisible();
});

test("the sheet index keeps each screen to one row, so 500 pictures stay short", async ({ page }) => {
  await show(page, REVIEW_PATH, MANY);
  if (test.info().project.name === "mobile") await page.locator("[data-open-index]").click();
  const rows = page.locator("[data-sidebar] [data-screen]");
  await expect(rows).toHaveCount(125);
  await expect(rows.first().locator("[data-picture]")).toHaveCount(4);
  const heights = await rows.evaluateAll((all) => all.slice(0, 10).map((r) => r.getBoundingClientRect().height));
  for (const h of heights) expect(h, "one row per screen").toBeLessThan(34);
  const cells = await rows.first().locator("[data-picture]").evaluateAll((all) => all.map((c) => Math.round(c.getBoundingClientRect().top)));
  expect(new Set(cells).size, "its cells on one line").toBe(1);
});

test("screens with nothing to look at fold behind a break line, still in the index", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  await page.keyboard.press("Tab");
  await openIndex(page);
  const fold = page.locator("[data-fold-quiet]");
  await expect(fold).toHaveAttribute("aria-expanded", "false");
  const all = page.locator("[data-sidebar] [data-picture]");
  const shown = () => all.evaluateAll((cells) => cells.filter((c) => c.checkVisibility()).length);
  const folded = (await all.count()) - (await shown());
  expect(folded, "folded pictures stay in the index, hidden").toBeGreaterThan(0);
  await fold.click();
  await expect.poll(shown).toBe(await all.count());
});

test("fitting the drawing to the window settles without a resize loop", async ({ page }) => {
  const loops: string[] = [];
  page.on("pageerror", (e) => e.message.includes("ResizeObserver") && loops.push(e.message));
  page.on("console", (m) => m.text().includes("ResizeObserver") && loops.push(m.text()));
  await page.addInitScript(() => window.addEventListener("error", (e) => String(e.message).includes("ResizeObserver") && console.error(e.message)));
  await show(page, REVIEW_PATH, WORK.changes!.world);
  for (const key of ["j", "y", "Tab", "j", "2", "3", "4"]) await page.keyboard.press(key);
  await page.waitForTimeout(500);
  expect(loops).toEqual([]);
});

test("the controls sit at the bottom and the drawing is centred in the room above them, in every way to compare", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  for (const mode of ["1", "2", "3", "4", "5"]) {
    await page.keyboard.press(mode);
    await settled(page, true);
    // Once the pictures are fitted to the window: the last control at the bottom, the room above it
    // split evenly over and under the drawing.
    const at = () =>
      page.locator("[data-table]").evaluate((t) => {
        const shown = [...t.children].filter((c) => c.checkVisibility());
        const hold = t.querySelector(".stage-hold")!.getBoundingClientRect();
        const next = shown[shown.findIndex((c) => c.classList.contains("stage-hold")) + 1]!.getBoundingClientRect();
        const box = t.getBoundingClientRect();
        const pad = Number.parseFloat(getComputedStyle(t).paddingBottom);
        const end = box.bottom - pad - shown.at(-1)!.getBoundingClientRect().bottom;
        return Math.abs(end) < 2 && Math.abs(hold.top - box.top - (next.top - hold.bottom)) < 10 ? "placed" : `end ${end}, ${hold.top - box.top} above, ${next.top - hold.bottom} below`;
      });
    await expect.poll(at, { message: `mode ${mode}` }).toBe("placed");
  }
});

test("the pictures' fitted height holds still once settled, in every way to compare", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  for (const mode of ["1", "2", "3", "4", "5"]) {
    await page.keyboard.press(mode);
    await settled(page, true);
    // Sixty frames of the height fitting gives the pictures: once it has come to a value, it holds
    // it, never flipping between two nor creeping a pixel at a time.
    const fits = await page.locator("[data-table]").evaluate(
      (t) =>
        new Promise<string[]>((done) => {
          const seen: string[] = [];
          const tick = () => {
            seen.push((t as HTMLElement).style.getPropertyValue("--fit"));
            if (seen.length < 60) requestAnimationFrame(tick);
            else done([...new Set(seen.slice(30))]);
          };
          tick();
        }),
    );
    expect(fits, `mode ${mode}`).toHaveLength(1);
  }
});

test("before and after are revisions A and B, each with its own title strip", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await expect(stage(page).locator("figcaption [data-rev]")).toHaveText(["A", "B"]);
  await expect(stage(page).locator('[data-caption="before"]')).toHaveText("Before");
  await expect(stage(page).locator('[data-caption="after"]')).toHaveText("After");
  // Under the drawing, its title block: what it is, its theme and view, and which sheet.
  const block = stage(page).locator("[data-title-block]");
  await expect(block).toContainText("profile");
  await expect(block).toContainText("light");
  await expect(block).toContainText("desktop");
  await expect(block.locator("[data-sheet]")).toHaveText(/1 of \d+/);
});

test("changes are pencil boxes whose four lines cross at the corners", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const boxes = stage(page).locator('figure:has([data-caption="after"]) .bp-change');
  await expect(boxes).toHaveCount(3);
  await expect(boxes.first().locator("svg path")).toHaveCount(4);
});

test("the cut is a section line, dash and dot with an arrow at each end, and no round grip", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("2");
  const cut = stage(page).locator('[data-cut][role="slider"]');
  await expect(cut).toBeVisible();
  await expect(cut.locator("[data-cut-arrow]")).toHaveCount(2);
  await expect(stage(page).locator(".grip")).toHaveCount(0);
});

test("the onion skin is tracing paper: a scale bar sets how much of B shows, by keys too", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("3");
  await expect(stage(page).locator('input[type="range"]')).toHaveCount(0);
  const scale = stage(page).locator('[data-scale][role="slider"]');
  await expect(scale).toHaveAttribute("aria-valuenow", "50");
  await scale.focus();
  await page.keyboard.press("ArrowRight");
  await expect(scale).toHaveAttribute("aria-valuenow", "55");
  await page.keyboard.press("End");
  await expect(scale).toHaveAttribute("aria-valuenow", "100");
  await page.keyboard.press("Home");
  await expect(scale).toHaveAttribute("aria-valuenow", "0");
});

test("the difference is a redline: the print faded, only what changed drawn in pen", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("4");
  const red = stage(page).locator("[data-redline]");
  await expect(red).toBeVisible();
  await expect(stage(page).locator(".blend")).toHaveCount(0);
  await expect(red.locator(".bp-change")).toHaveCount(3);
  await expect(stage(page)).toContainText("changed in B");
});

test("a picture that looks right carries the approval stamp", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await expect(page.locator("[data-stamp]")).toContainText("LOOKS RIGHT");
  await expect(page.locator("[data-stamp]")).toContainText("BY MARA");
});

test("y stamps every sheet of a change", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  await page.keyboard.press("y");
  await page.keyboard.press("k");
  await expect(page.locator("[data-stamp]")).toContainText("3 SHEETS");
});

test("a change that looks right is marked so in the index, the strongest mark in the ok tone", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  await page.keyboard.press("y");
  const ok = ".bp-mark-strong.is-ok";
  await openIndex(page);
  await expect(page.locator(`[data-change-key]`).nth(0).locator(ok)).toHaveText("Looks right");
});

test("in full screen the band and the keys go; the drawing and its title strips stay", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("f");
  await expect(page.locator("[data-review] [data-band]")).toBeHidden();
  await expect(page.locator("[data-review] [data-keys-line]")).toBeHidden();
  await expect(stage(page).locator("figcaption").filter({ visible: true }).first()).toBeVisible();
});

test("the ways to compare sit in the band as words with their keys", async ({ page }) => {
  deskOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const modes = page.locator("[data-band] [data-mode]");
  await expect(modes).toHaveText(["Side1", "Cut2", "Tracing3", "Redline4", "Flip5"]);
});

test("a phone shows one plate: a tap flips A and B, a hold shows the redline", async ({ page }) => {
  phoneOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const figures = stage(page).locator("figure");
  await expect(figures.filter({ visible: true })).toHaveCount(1);
  await expect(stage(page).locator('[data-caption="after"]')).toBeVisible();
  const box = (await stage(page).locator('[data-draw="after"]').boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.click(x, y);
  await expect(stage(page).locator('[data-caption="before"]')).toBeVisible();
  await expect(stage(page).locator('[data-caption="after"]')).toBeHidden();
  await page.mouse.move(x, y);
  await page.mouse.down();
  await expect(stage(page)).toHaveAttribute("data-mode", "diff");
  await page.mouse.up();
  await expect(stage(page)).toHaveAttribute("data-mode", "side");
});

test("a phone swipes between sheets", async ({ page }) => {
  phoneOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const first = await stage(page).getAttribute("data-key");
  const box = (await stage(page).locator('[data-draw="after"]').boundingBox())!;
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width * 0.85, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.15, y, { steps: 8 });
  await page.mouse.up();
  await expect(stage(page)).not.toHaveAttribute("data-key", first!);
});

test("on a phone the board of how far looks right reaches leaves the index handle in reach", async ({ page }) => {
  phoneOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.locator("[data-say-more]").click();
  await expect(page.locator("[data-say-menu]")).toBeVisible();
  // Nothing covers the handle: a tap on it lands on it, and the board stays whole above it.
  const handle = page.locator("[data-open-index]");
  const atHandle = await handle.evaluate((h) => {
    const b = h.getBoundingClientRect();
    return h.contains(document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2));
  });
  expect(atHandle, "the handle is not covered").toBe(true);
  const board = (await page.locator("[data-say-menu]").boundingBox())!;
  const grip = (await handle.boundingBox())!;
  expect(board.y + board.height, "the board ends above the handle").toBeLessThanOrEqual(grip.y + 0.5);
  // A tap on it opens the index, which the board would otherwise cover, and closes the board.
  await handle.click();
  await expect(page.locator("[data-sidebar]")).toHaveAttribute("data-open", "");
  await expect(page.locator("[data-say-menu]")).toBeHidden();
});

test("on a phone the sheet index pulls up from the bottom and closes once a picture is picked", async ({ page }) => {
  phoneOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const cell = page.locator('[data-sidebar] [data-picture="ee-page-look/profile/mobile/dark.png"]');
  await expect(cell).toBeHidden();
  await page.locator("[data-open-index]").click();
  await expect(cell).toBeVisible();
  await cell.click();
  await expect(cell).toBeHidden();
  await expect(stage(page)).toHaveAttribute("data-key", "ee-page-look/profile/mobile/dark.png");
});

// Stills of the stamp and of a long review's index, light and dark; the ways to compare have
// theirs in pages.look.ts.
async function stills(page: Page, screen: string) {
  await settled(page, true);
  for (const theme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

test("review: stamped", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await stills(page, "review/stamped");
});

test("review: 500 pictures", async ({ page }) => {
  await show(page, REVIEW_PATH, MANY);
  await openIndex(page);
  await stills(page, "review/many");
});
