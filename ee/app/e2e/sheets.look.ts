// The review as a draftsman checking revisions: before and after are revisions A and B of one
// drawing, each with its title strip; a sheet index lists a screen per row and a cell per
// theme and viewport; the cut is a section line, the onion skin tracing paper with a scale bar,
// the difference a redline; looks right is a stamp. A phone has a layout of its own.

import { type Page, expect, test } from "@playwright/test";
import type { Snapshot } from "../src/proof";
import { onScreen, openIndex, pick, serve, settled, show } from "./host";
import { MANY, MANY_FILMS, MANY_TEXTS, READER, REVIEW_PATH, SHARE_PATH, UNSTABLE_WORLD, WORK, WORK_PATH } from "./states";

const stage = (page: Page) => page.locator("[data-stage]");
/** The buttons and check boxes shown that are too small for a thumb. Not the runs' dots, which sit
 * close together on a line that scrolls. */
const small = (page: Page) =>
  page.locator("[data-review] :is(button, .bp-check):visible:not(.strip button)").evaluateAll((all) =>
    all
      .map((b) => ({ is: b.getAttribute("aria-label") ?? b.textContent, box: b.getBoundingClientRect() }))
      .filter(({ box }) => box.width < 44 || box.height < 44)
      .map(({ is, box }) => `${is} ${Math.round(box.width)}x${Math.round(box.height)}`),
  );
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

/** The index's rows as the page keeps room for them, then with every one drawn, and each whose
 * height differs between the two. */
async function indexRows(page: Page) {
  const rows = page.locator("[data-sidebar] [data-screen]");
  await expect(rows).toHaveCount(125);
  const all = () =>
    rows.evaluateAll((all) =>
      all.map((r) => ({
        films: !!r.querySelector(".rv-cell.film"),
        height: Math.round(r.getBoundingClientRect().height),
        drawn: r.querySelector("[data-picture]")!.checkVisibility({ contentVisibilityAuto: true }),
        cells: [...r.querySelectorAll("[data-picture]")].map((c) => {
          const { left, top } = c.getBoundingClientRect();
          return `${Math.round(left)},${Math.round(top)}`;
        }),
      })),
    );
  const kept = await all();
  await page.addStyleTag({ content: "[data-sidebar] [data-screen] { content-visibility: visible !important; }" });
  const drawn = await all();
  const moved = drawn.flatMap((r, i) => (r.height === kept[i]!.height ? [] : [`row ${i + 1}: ${kept[i]!.height}px, then ${r.height}px`]));
  return { kept, drawn, moved };
}

test("the sheet index keeps the room each row takes, with or without films, before it is drawn", async ({ page }) => {
  await show(page, REVIEW_PATH, MANY_FILMS);
  await openIndex(page);
  const { kept, drawn, moved } = await indexRows(page);
  for (const films of [true, false]) expect(kept.some((r) => r.films === films && !r.drawn), "rows of each kind not drawn yet").toBe(true);
  const [plain, films] = [false, true].map((films) => [...new Set(drawn.filter((r) => r.films === films).map((r) => r.height))]);
  expect(plain, "a screen's stills on one line, whichever the first screen has").toHaveLength(1);
  expect(films, "and its films on one more").toHaveLength(1);
  expect(films![0]!).toBeGreaterThan(plain![0]!);
  expect(moved, "nothing in the index moves as it scrolls").toEqual([]);
});

test("the sheet index keeps the room of a row whose still and text share a column, and shows both", async ({ page }) => {
  await show(page, REVIEW_PATH, MANY_TEXTS);
  await openIndex(page);
  const { kept, drawn, moved } = await indexRows(page);
  const row = (n: number) => drawn[n - 1]!;
  for (const n of [120, 122, 123]) expect(kept[n - 1]!.drawn, `row ${n} is not drawn yet`).toBe(false);
  expect(row(113).cells, "four stills and a text").toHaveLength(5);
  expect(row(123).cells, "four stills and two texts").toHaveLength(6);
  expect(row(120).cells, "four stills, a text and a film").toHaveLength(6);
  for (const r of drawn) expect(new Set(r.cells).size, "no cell on another").toBe(r.cells.length);
  expect(row(113).height, "a line more for the text").toBeGreaterThan(row(112).height);
  expect(row(123).height, "and one more for the second").toBeGreaterThan(row(113).height);
  expect(row(120).height, "also with a film").toBeGreaterThan(row(115).height);
  expect(moved, "nothing in the index moves as it scrolls").toEqual([]);
});

test("a screen's films sit on a line under its stills, in the same columns, so the index never scrolls sideways", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await openIndex(page);
  const side = page.locator("[data-sidebar]");
  await expect(side.locator("[data-picture]").first()).toBeVisible();
  const [scroll, client] = await side.evaluate((s) => [s.scrollWidth, s.clientWidth]);
  expect(scroll, "the index fits its width").toBeLessThanOrEqual(client);
  const heads = await side.locator(".rv-column").allTextContents();
  expect(heads.some((h) => h.includes("film")), "no column of its own for films").toBe(false);
  const screen = side.locator("[data-screen]").filter({ has: page.locator(".rv-cell.film") }).first();
  const lines = await screen.locator("[data-picture]").evaluateAll((cells) =>
    cells.map((c) => ({ film: c.classList.contains("film"), top: Math.round(c.getBoundingClientRect().top), left: Math.round(c.getBoundingClientRect().left) })),
  );
  const films = lines.filter((l) => l.film);
  const stills = lines.filter((l) => !l.film);
  expect(new Set(films.map((l) => l.top)).size, "the films on one line").toBe(1);
  expect(films[0]!.top, "under the stills").toBeGreaterThan(Math.max(...stills.map((l) => l.top)));
  for (const f of films) expect(stills.map((l) => l.left), "in a column of the stills").toContain(f.left);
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
  await show(page, REVIEW_PATH, WORK.changes!.world);
  for (const key of ["j", "y", "Tab", "j", "2", "3", "4"]) await page.keyboard.press(key);
  // The pictures' height and each sheet's width over `n` frames: once set, they hold still.
  const frames = (n: number) =>
    page.evaluate(
      (n) =>
        new Promise<string[]>((done) => {
          const seen: string[] = [];
          const table = document.querySelector<HTMLElement>("[data-table]")!;
          const read = () => [table.style.getPropertyValue("--fit"), ...[...table.querySelectorAll<HTMLElement>("figure.plate")].map((p) => p.style.getPropertyValue("--hug"))].join(" ");
          const next = () => {
            seen.push(read());
            if (seen.length < n) requestAnimationFrame(next);
            else done(seen);
          };
          requestAnimationFrame(next);
        }),
      n,
    );
  await expect.poll(async () => (await frames(1))[0]).toMatch(/^\d+px/);
  await expect.poll(async () => new Set(await frames(12)).size).toBe(1);
  // And they hold where they settled.
  expect(new Set([...(await frames(1)), ...(await frames(12))]).size).toBe(1);
});

/** Where each sheet of the drawing stands against its picture: "placed" when every sheet hugs
 * its picture (its title strip and its own controls within a few pixels of it) and the sheets
 * sit centred in the room above the verdict, paper around them; else what is off. */
const hugged = (page: Page) =>
  page.locator("[data-table]").evaluate((t) => {
    const seen = (e: Element) => e.checkVisibility();
    const plates = [...t.querySelectorAll("[data-stage] figure.plate")].filter(seen);
    if (!plates.length) return "no sheet";
    for (const plate of plates) {
      const parts = [...plate.children].filter((c) => seen(c) && getComputedStyle(c).position !== "absolute");
      const at = parts.findIndex((c) => c.classList.contains("frame"));
      const frame = parts[at]!.getBoundingClientRect();
      const box = plate.getBoundingClientRect();
      const above = frame.top - parts[0]!.getBoundingClientRect().bottom;
      const below = (parts[at + 1]?.getBoundingClientRect().top ?? box.bottom) - frame.bottom;
      if (above >= 24 || below >= 24) return `${plate.className}: ${Math.round(above)}px above the picture, ${Math.round(below)}px below`;
      const sides = Math.min(frame.left - box.left, box.right - frame.right);
    if (sides >= 24 && plate.querySelector(".frame.sized")) return `${plate.className}: ${Math.round(sides)}px of empty sheet beside the picture`;
    const last = parts.at(-1)!.getBoundingClientRect().bottom;
      if (box.bottom - last >= 24) return `${plate.className}: ${Math.round(box.bottom - last)}px of empty sheet at its foot`;
    }
    // The sheets and what belongs to them (a film pair's clock) as one group, centred in the room.
    const room = t.querySelector("[data-stage] .plates")!.getBoundingClientRect();
    const group = [...t.querySelectorAll("[data-stage] .plates > *")].filter(seen).map((e) => e.getBoundingClientRect());
    const top = Math.min(...group.map((r) => r.top));
    const bottom = Math.max(...group.map((r) => r.bottom));
    const off = top - room.top - (room.bottom - bottom);
    if (Math.abs(off) >= 4 && top - room.top >= 4) return `the sheets sit ${Math.round(off / 2)}px off the room's middle`;
    // Growing the picture is a corner of the first sheet's title strip, not loose on the paper.
    const grow = t.querySelector("[data-full-screen]");
    if (grow?.checkVisibility()) {
      const g = grow.getBoundingClientRect();
      const strip = plates[0]!.firstElementChild!.getBoundingClientRect();
      const row = plates.filter((p) => Math.abs(p.getBoundingClientRect().top - plates[0]!.getBoundingClientRect().top) < 2);
      const right = Math.max(...row.map((p) => p.getBoundingClientRect().right));
      if (Math.abs(g.top - strip.top) >= 2 || Math.abs(g.right - right) >= 2) return "the grow button is off the title strip's corner";
    }
    return "placed";
  });

test("each sheet hugs its picture, its own controls right under it, the sheets centred in the room", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  for (const grown of [false, true]) {
    if (grown) await page.keyboard.press("f");
    for (const mode of ["1", "2", "3", "4", "5"]) {
      await page.keyboard.press(mode);
      await settled(page, true);
      await expect.poll(() => hugged(page), { message: `mode ${mode}${grown ? ", grown" : ""}` }).toBe("placed");
    }
  }
});

test("a film's sheet hugs it too, its clock and lane right under the picture", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/checkout/desktop.webm");
  await settled(page, true);
  await expect.poll(() => hugged(page)).toBe("placed");
  // The lane is a row of its own: clear of the clock's pencil boxes, which overshoot their
  // corners, and of the playhead's head (5px above the lane), yet right under them.
  const row = await page.locator("[data-stage] .film").evaluate((f) => {
    const clock = f.querySelector(".clock")!;
    const drawn = Math.max(clock.getBoundingClientRect().bottom, ...[...clock.querySelectorAll("svg path")].filter((p) => getComputedStyle(p).opacity !== "0" && getComputedStyle(p.parentElement!).opacity !== "0").map((p) => p.getBoundingClientRect().bottom));
    const top = f.querySelector(".timeline")!.getBoundingClientRect().top - 5;
    return { clear: top - drawn, gap: top - clock.getBoundingClientRect().bottom };
  });
  expect(row.clear, "air between the clock's pencil lines and the lane").toBeGreaterThanOrEqual(8);
  expect(row.gap, "the lane right under the clock").toBeLessThan(28);
  const lane = await page.locator("[data-stage] .lane").first().evaluate((l) => ({
    fill: getComputedStyle(l).backgroundColor,
    label: getComputedStyle(l.querySelector("em")!).fontWeight,
  }));
  expect(lane.fill, "a ruled track, not a filled bar").toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
  expect(Number(lane.label), "its name a quiet label").toBeLessThan(700);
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
  await onScreen(page);
  await page.keyboard.press("y");
  await page.keyboard.press("k");
  await expect(page.locator("[data-stamp]")).toContainText("3 SHEETS");
});

test("a change that looks right is marked so in the index, the strongest mark in the ok tone", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  await onScreen(page);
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

test("the work page opens with the first picture that changed on its own, large, and each shared change is one row", async ({ page }) => {
  await show(page, WORK_PATH, WORK.changes!.world);
  const large = page.locator("[data-first]");
  await expect(large).toHaveAttribute("data-glance", "ee-page-look/settings/desktop/light.png");
  await expect(large).toBeInViewport({ ratio: 1 });
  await expect(large.locator("img")).toHaveCount(2);
  await expect(page.locator("[data-shared-change]")).toHaveText([/^One look for 3 pictures/, /^One look for 2 pictures/]);
});

test("the runs end with their last row when there is nothing to unfold", async ({ page }) => {
  await show(page, WORK_PATH, WORK["merge-conflict"]!.world);
  await expect(page.locator("[data-run]")).toHaveCount(1);
  await expect(page.locator("[data-earlier]")).toHaveCount(0);
  const end = (selector: string) => page.locator(selector).evaluate((el) => el.getBoundingClientRect().bottom);
  expect((await end("[data-runs]")) - (await end("[data-run]"))).toBeLessThan(2);
});

test("a picture with a note of its own is not among those one look answers for", async ({ page }) => {
  const { world } = WORK.changes!;
  const live = world.live as Snapshot;
  const [note] = (WORK["needs-change"]!.world.live as Snapshot).notes!;
  const notes = [{ ...note!, run: live.runs[0]!.id, check: "ee-page-look", picture: "team/desktop/light.png" }];
  await show(page, WORK_PATH, { ...world, live: { ...live, kind: "snapshot", notes } });
  await expect(page.locator("[data-shared-change]").first()).toHaveText(/^One look for 2 pictures\s*1 more with a note of its own\./);
});

test("a picture with an open note is never said to look right", async ({ page }) => {
  const { world } = WORK.changes!;
  const live = world.live as Snapshot;
  const run = live.runs[0]!;
  const look = run.checks.find((c) => c.id === "ee-page-look")!;
  const [note] = (WORK["needs-change"]!.world.live as Snapshot).notes!;
  const noted = "team/desktop/light.png";
  const verdicts = look.look!.items
    .filter((p) => p.name !== noted)
    .map((p) => ({ check: look.id, picture: p.name, key: look.keys![p.name]!, by: "mara", at: run.opened, run: run.id, head: run.head }));
  const notes = [{ ...note!, run: run.id, check: look.id, picture: noted }];
  await show(page, WORK_PATH, { ...world, live: { ...live, kind: "snapshot", verdicts, notes } });
  const rows = page.locator("[data-shared-change]");
  await expect(rows.nth(1)).toContainText("looks right");
  await expect(rows.first()).toContainText("1 more with a note of its own.");
  await expect(rows.first()).not.toContainText("looks right");

  // Nor the plate of one that changed on its own.
  const alone = WORK["waits-for-you"]!.world;
  const waiting = alone.live as Snapshot;
  await page.unrouteAll({ behavior: "ignoreErrors" });
  await show(page, WORK_PATH, { ...alone, live: { ...waiting, kind: "snapshot", notes: [{ ...note!, run: waiting.runs[0]!.id, check: look.id, picture: "profile/desktop/dark.png" }] } });
  const plate = page.locator('[data-glance="ee-page-look/profile/desktop/dark.png"]');
  await expect(plate).toContainText("changed");
  await expect(plate).not.toContainText("looks right");
});

test("a film large on the work page shows the moment that changed", async ({ page }) => {
  await show(page, WORK_PATH, WORK["look-again"]!.world);
  const large = page.locator("[data-first]");
  await expect(large).toContainText("film");
  const at = () => large.locator("video").evaluateAll((all) => all.map((v) => (v as HTMLVideoElement).currentTime));
  await expect.poll(at).toEqual([1.5, 1.5]);
});

test("the large picture keeps its focus and its place when a live event redraws the run", async ({ page }) => {
  const world = WORK.changes!.world;
  const live = world.live as Snapshot;
  const socket = await serve(page, world);
  await page.goto(WORK_PATH);
  await settled(page, true);
  const large = page.locator("[data-first]");
  await large.focus();
  const [run] = live.runs;
  const work = { ...live.work, pull: { ...live.work.pull!, title: "feat: a title said later" } };
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, work, runs: [{ ...run!, checks: run!.checks.map((c) => (c.look ? { ...c, look: { ...c.look, items: [...c.look.items, { ...c.look.items[0]!, name: "late/desktop/light.png" }] } } : c)) }, ...live.runs.slice(1)] });
  await expect(page.getByText("feat: a title said later").first()).toBeVisible();
  await expect(page.locator("[data-shared-change]").first()).toContainText("4 pictures");
  await expect(large).toBeFocused();
});

test("a stuck work still shows its first changed picture", async ({ page }) => {
  const world = structuredClone(WORK.changes!.world);
  (world.live as Snapshot).review = (WORK.stuck!.world.live as Snapshot).review!;
  await show(page, WORK_PATH, world);
  await expect(page.locator("[data-stuck-sheet]")).toBeVisible();
  await expect(page.locator("[data-first]")).toHaveAttribute("data-glance", "ee-page-look/settings/desktop/light.png");
});

test("what was asked stands under the large picture, which is the first one a part names, also in a shared change", async ({ page }) => {
  const world = structuredClone(WORK.asked!.world);
  const own = "ee-page-look/settings/desktop/light.png";
  (world.live as Snapshot).what_for!.parts![2]!.pictures = [own];
  const socket = await serve(page, world);
  await page.goto(WORK_PATH);
  await settled(page, true);
  await expect(page.locator("[data-first]")).toHaveAttribute("data-glance", "ee-page-look/profile/mobile/light.png");
  const asked = page.getByRole("region", { name: "What it is for" });
  const parts = asked.locator("[data-part]");
  await expect(parts).toHaveText([/shown$/, /waits for your look$/, /weak$/, /nothing shows this$/, /it needs its own change\s*dropped$/]);
  await expect(parts.nth(1)).toContainText("It said before: A box says when it saved");
  await expect(parts.nth(2)).toContainText("it passes without the change too");
  // Only a part with a picture of the run shown opens one, its own, also by key.
  await expect(asked.getByRole("button")).toHaveCount(2);
  await parts.nth(2).getByRole("button").focus();
  await page.keyboard.press("Enter");
  await onScreen(page);
  await openIndex(page);
  await expect(page.locator("[data-picture][aria-current=true]")).toHaveAttribute("data-picture", own);
  await page.keyboard.press("Escape");
  // The host says where a part stands, with the review, and when the words are gone.
  const live = world.live as Snapshot;
  const now = structuredClone(live.what_for!);
  // A reason that moves while the part stands the same shows too.
  now.parts![1]!.stands!.links![0]!.why = "1 picture to look at";
  socket.send({ kind: "work", seq: live.seq + 1, change: { kind: "review", review: live.review, what_for: structuredClone(now) } });
  await expect(parts.nth(1)).toContainText("ee-page-look: profile/mobile/*: 1 picture to look at");
  now.parts![1]!.stands!.standing = "shown";
  socket.send({ kind: "work", seq: live.seq + 2, change: { kind: "review", review: live.review, what_for: now } });
  await expect(parts.nth(1)).toHaveText(/shown$/);
  socket.send({ kind: "work", seq: live.seq + 3, change: { kind: "review", review: live.review } });
  await expect(asked).toHaveCount(0);
});

test("a part that waits says your look only to who can give it, and an older run says whose standing it is", async ({ page }) => {
  const world = structuredClone(WORK.asked!.world);
  delete world.viewer;
  await show(page, SHARE_PATH, world);
  await expect(page.locator("[data-part=waits]")).toHaveText(/waits for a look$/);
  await expect(page.locator("[data-asked-head]")).toHaveCount(0);
  // CI of a newer commit is what the parts stand on, whichever run is picked.
  const live = world.live as Snapshot;
  const older = live.runs[0]!;
  live.runs.unshift({ ...structuredClone(older), id: "r9", head: "0123456789" });
  live.what_for!.head = "0123456789";
  await page.unrouteAll();
  await show(page, SHARE_PATH, world);
  await expect(page.locator("[data-asked-head]")).toHaveCount(0);
  await page.locator(`[data-run=${older.id}] button[aria-pressed]`).click();
  await expect(page.locator("[data-asked-head]")).toHaveText("Where each part stands is of commit 0123456, not of the one shown here.");
  await expect(page.locator("[data-asked]").getByRole("button")).toHaveCount(0);
  // Nor does a part open the picture of a local run, on which it never stands.
  live.runs[0] = { ...structuredClone(older), id: "l9", source: { kind: "local", login: "claude" } };
  live.what_for!.head = older.head;
  await page.unrouteAll();
  await show(page, SHARE_PATH, world);
  await expect(page.locator("[data-run=l9]")).toHaveAttribute("data-shown", "true");
  await expect(page.locator("[data-part=shown]")).toHaveCount(1);
  await expect(page.locator("[data-asked]").getByRole("button")).toHaveCount(0);
});

test("a part that waits says your look to nobody who may only read, nor once the pull request closed", async ({ page }) => {
  const world = structuredClone(WORK.asked!.world);
  const waits = page.locator("[data-part=waits]");
  await show(page, WORK_PATH, world);
  await expect(waits).toHaveText(/waits for your look$/);
  await page.unrouteAll();
  await show(page, WORK_PATH, { ...world, viewer: READER });
  await expect(waits).toHaveText(/waits for a look$/);
  (world.live as Snapshot).work.closed = true;
  await page.unrouteAll();
  await show(page, WORK_PATH, world);
  await expect(waits).toHaveText(/waits for a look$/);
});

for (const [name, path] of [["a work's page", WORK_PATH], ["a share link", SHARE_PATH]] as const) {
  test(`before the first run ${name} says what was asked in its words alone, and where it stands once a run opens`, async ({ page }) => {
    const world = structuredClone(WORK["asked-no-runs"]!.world);
    const socket = await serve(page, world);
    await page.goto(path);
    await settled(page, false);
    await expect(page.locator("[data-empty]")).toContainText("No runs yet.");
    const asked = page.getByRole("region", { name: "What it is for" });
    await expect(asked).toContainText("A profile saves on its own, so nobody loses what they typed");
    // Neither where a part stands nor the checks it leans on: nothing ran that could say it.
    const parts = asked.locator("[data-part]");
    await expect(parts).toHaveText([
      "The form saves as you type",
      "The page says when it savedIt said before: A box says when it saved",
      /^It works on paper tooit needs its own change\s*dropped$/,
    ]);
    await expect(asked.locator("[data-part=nothing], code")).toHaveCount(0);
    await expect(asked.getByRole("button")).toHaveCount(0);
    const live = world.live as Snapshot;
    const run = structuredClone((WORK.asked!.world.live as Snapshot).runs[0]!);
    run.state = "running";
    for (const check of run.checks) check.entry = check.look = null;
    socket.send({ kind: "event", seq: live.seq + 1, run: run.id, change: { kind: "opened", work: live.work, run } });
    await expect(page.getByText("No runs yet.", { exact: true })).toHaveCount(0);
    await expect(parts.first()).toHaveText(/profile::saves_as_you_type: its check has not ended yet\s*nothing shows this$/);
  });
}

for (const [name, path] of [["a work's page", WORK_PATH], ["a share link", SHARE_PATH]] as const) {
  test(`with only local runs ${name} says what was asked in its words alone, beside those runs, and where it stands once CI starts`, async ({ page }) => {
    const world = structuredClone(WORK["asked-local"]!.world);
    const socket = await serve(page, world);
    await page.goto(path);
    await settled(page, false);
    // The local run is there as it was, so the page never says there is none.
    const local = page.locator("[data-run=l1]");
    await expect(local).toBeVisible();
    await expect(local).toHaveAttribute("data-state", "done");
    await expect(local.locator("[data-unproven]")).toHaveText("by claude, unproven");
    await expect(page.getByText("No runs yet.", { exact: true })).toHaveCount(0);
    const asked = page.getByRole("region", { name: "What it is for" });
    await expect(asked).toContainText("A profile saves on its own, so nobody loses what they typed");
    const parts = asked.locator("[data-part]");
    const words = ["The form saves as you type", "The page says when it savedIt said before: A box says when it saved", /^It works on paper tooit needs its own change\s*dropped$/];
    await expect(parts).toHaveText(words);
    await expect(asked.locator("[data-asked-head], [data-part=nothing], code")).toHaveCount(0);
    await expect(asked.getByRole("button")).toHaveCount(0);
    // Another local run, also of a commit that is not pushed, changes nothing of that.
    const live = world.live as Snapshot;
    const again = { ...structuredClone(live.runs[0]!), id: "l2", head: "0123456789" };
    socket.send({ kind: "event", seq: live.seq + 1, run: again.id, change: { kind: "opened", work: live.work, run: again } });
    await expect(page.locator("[data-run=l2]")).toBeVisible();
    await expect(parts).toHaveText(words);
    await expect(asked.locator("[data-asked-head]")).toHaveCount(0);
    // CI starts: each part says where it stands, also beside the local run once that is picked.
    const run = structuredClone((WORK.asked!.world.live as Snapshot).runs[0]!);
    run.state = "running";
    for (const check of run.checks) check.entry = check.look = null;
    socket.send({ kind: "event", seq: live.seq + 2, run: run.id, change: { kind: "opened", work: live.work, run } });
    const stands = /profile::saves_as_you_type: its check has not ended yet\s*nothing shows this$/;
    await expect(parts.first()).toHaveText(stands);
    await expect(local).toBeVisible();
    await local.locator("button[aria-pressed]").click();
    await expect(local).toHaveAttribute("data-shown", "true");
    await expect(parts.first()).toHaveText(stands);
  });
}

for (const local of [false, true]) {
  test(`after a new push ${local ? "with" : "without"} a local run what was asked is its words alone until CI starts on that commit`, async ({ page }) => {
    // CI proved an older commit; the parts are about the one just pushed.
    const world = structuredClone(WORK["asked-local"]!.world);
    const live = world.live as Snapshot;
    const pushed = live.runs[0]!;
    const ofCi = (id: string, head: string, state: "running" | "done") => ({ ...structuredClone(pushed), id, head, state, source: structuredClone((WORK.asked!.world.live as Snapshot).runs[0]!.source) });
    const older = "0123456789";
    live.runs = [...(local ? [pushed] : []), { ...ofCi("a1", older, "done"), opened: pushed.opened - 600 }];
    const socket = await serve(page, world);
    await page.goto(WORK_PATH);
    await settled(page, false);
    const asked = page.getByRole("region", { name: "What it is for" });
    const parts = asked.locator("[data-part]");
    const row = (id: string) => page.locator(`[data-run=${id}]`);
    const pick = async (id: string) => {
      const fold = page.locator("[data-earlier][aria-expanded=false]");
      if (await fold.count()) await fold.click();
      await row(id).locator("button[aria-pressed]").click();
      await expect(row(id)).toHaveAttribute("data-shown", "true");
    };
    const wordsAlone = async () => {
      await expect(asked).toContainText("A profile saves on its own, so nobody loses what they typed");
      await expect(parts).toHaveText(["The form saves as you type", "The page says when it savedIt said before: A box says when it saved", /^It works on paper tooit needs its own change\s*dropped$/]);
      await expect(asked.locator("[data-asked-head], [data-part=nothing], code")).toHaveCount(0);
      await expect(page.getByText("No runs yet.", { exact: true })).toHaveCount(0);
    };
    await expect(row(local ? "l1" : "a1")).toHaveAttribute("data-shown", "true");
    if (local) await expect(row("l1").locator("[data-unproven]")).toHaveText("by claude, unproven");
    await wordsAlone();
    // The older commit's run stays there to pick, and says nothing of the parts either.
    await pick("a1");
    await wordsAlone();
    // CI starts on the commit: each part stands on it, also beside the older run still picked.
    socket.send({ kind: "event", seq: live.seq + 1, run: "b1", change: { kind: "opened", work: live.work, run: { ...ofCi("b1", pushed.head, "running"), checks: pushed.checks.map(({ id }) => ({ id })) } } });
    const stands = /profile::saves_as_you_type: its check has not ended yet\s*nothing shows this$/;
    await expect(parts.first()).toHaveText(stands);
    await expect(asked.locator("[data-asked-head]")).toHaveText("Where each part stands is of commit 8f3c2a1, not of the one shown here.");
    await pick("b1");
    await expect(parts.first()).toHaveText(stands);
    await expect(asked.locator("[data-asked-head]")).toHaveCount(0);
    if (local) await expect(row("l1")).toBeVisible();
  });
}

test("with only local runs a work nothing was asked of shows them and no more", async ({ page }) => {
  await show(page, WORK_PATH, WORK.local!.world);
  await expect(page.locator("[data-run=l1]")).toBeVisible();
  await expect(page.locator("[data-asked]")).toHaveCount(0);
  await expect(page.getByText("No runs yet.", { exact: true })).toHaveCount(0);
});

test("before the first run an edited description shows at once, and one that says nothing more leaves only that there are no runs", async ({ page }) => {
  const world = structuredClone(WORK["asked-no-runs"]!.world);
  const socket = await serve(page, world);
  await page.goto(WORK_PATH);
  await settled(page, false);
  const live = world.live as Snapshot;
  const now = structuredClone(live.what_for!);
  now.parts![0] = { text: "The form saves by itself", was: ["The form saves as you type"], dropped: "it is there already" };
  socket.send({ kind: "work", seq: live.seq + 1, change: { kind: "review", what_for: now } });
  const parts = page.locator("[data-asked] [data-part]");
  await expect(parts.first()).toHaveText(/^The form saves by itselfIt said before: The form saves as you typeit is there already\s*dropped$/);
  await expect(parts.nth(1)).toHaveAttribute("data-part", "asked");
  socket.send({ kind: "work", seq: live.seq + 2, change: { kind: "review" } });
  await expect(page.locator("[data-asked]")).toHaveCount(0);
  await expect(page.locator("[data-empty]")).toContainText("No runs yet.");
});

test("before the first run a work nothing was asked of says only that there are no runs", async ({ page }) => {
  await show(page, WORK_PATH, WORK["no-runs"]!.world);
  await expect(page.locator("[data-empty]")).toContainText("No runs yet.");
  await expect(page.locator("[data-asked]")).toHaveCount(0);
});

for (const state of ["asked", "asked-no-runs", "asked-local"]) {
  test(`a purpose that is one long word stays within its sheet: ${state}`, async ({ page }) => {
    const world = structuredClone(WORK[state]!.world);
    (world.live as Snapshot).what_for!.purpose = "a_very_long_name_without_any_space_".repeat(8);
    await show(page, WORK_PATH, world);
    const [inside, outside] = await page.locator(".wk-purpose").evaluate((e) => [e.scrollWidth, e.clientWidth]);
    expect(inside).toBeLessThanOrEqual(outside!);
  });
}

test("a very tall picture is cut large to where it changed, and keeps its room while it loads", async ({ page }) => {
  const world = structuredClone(WORK.changes!.world);
  const tall = (world.live as Snapshot).runs.flatMap((r) => r.checks).flatMap((c) => c.look?.items ?? []).find((p) => p.name === "settings/desktop/light.png")!;
  tall.name = "a_very_long_name_without_any_space_in_it_that_a_golden_test_might_well_have_on_a_phone.png";
  tall.comparison = { ...tall.comparison!, size_before: [1280, 6000], size_after: [1280, 6000] };
  await serve(page, world);
  await page.goto(WORK_PATH);
  const shot = page.locator(".wk-first-shot").first();
  const box = (await shot.boundingBox())!;
  expect(box.width / box.height).toBeCloseTo(1.2, 1);
  await settled(page, true);
  expect(await shot.boundingBox()).toMatchObject({ width: box.width, height: box.height });
  const [inside, outside] = await page.locator("[data-first]").evaluate((e) => [e.scrollWidth, e.clientWidth]);
  expect(inside).toBeLessThanOrEqual(outside!);
});

test("with no picture changed, what the work is for leads, and no empty pictures sheet follows", async ({ page }) => {
  const world = structuredClone(WORK.changes!.world);
  for (const check of (world.live as Snapshot).runs.flatMap((r) => r.checks)) if (check.look) check.look.items = check.look.items.filter((p) => p.change === "same");
  (world.live as Snapshot).what_for = { head: (world.live as Snapshot).runs[0]!.head, purpose: "A profile saves on its own" };
  await serve(page, world);
  await page.goto(WORK_PATH);
  // The purpose comes right after what the page asks now.
  await expect(page.locator(".wk-main > section").first()).toHaveAttribute("data-asked", "");
  await expect(page.locator("[data-pictures], [data-first]")).toHaveCount(0);
  // The pictures that stayed the same are still one key away.
  await expect(page.locator("[data-open-review]")).toBeVisible();
  // Nor while it still runs, with a flaky picture that differs and asks nothing.
  const live = world.live as Snapshot;
  const flaky = structuredClone(live);
  flaky.runs.flatMap((r) => r.checks).find((c) => c.look)!.look!.items.push({ ...(WORK.changes!.world.live as Snapshot).runs[0]!.checks.find((c) => c.look)!.look!.items[0]!, flaky: true });
  flaky.runs[0]!.state = "running";
  await page.unrouteAll();
  await serve(page, { ...world, live: { ...flaky, kind: "snapshot" } });
  await page.goto(WORK_PATH);
  await expect(page.locator("[data-asked]")).toBeVisible();
  await expect(page.locator("[data-pictures]")).toHaveCount(0);
  // Only a run that took none yet says they are to come; one that ended without any says nothing.
  for (const check of flaky.runs.flatMap((r) => r.checks)) delete check.look;
  for (const [state, sheets] of [["running", 1], ["done", 0]] as const) {
    flaky.runs[0]!.state = state;
    await page.unrouteAll();
    await serve(page, { ...world, live: { ...flaky, kind: "snapshot" } });
    await page.goto(WORK_PATH);
    await expect(page.locator("[data-asked]")).toBeVisible();
    await expect(page.locator("[data-pictures]")).toHaveCount(sheets);
  }
});

test("on a phone each way to compare fits its button, big enough for a finger", async ({ page }) => {
  phoneOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await openIndex(page);
  const modes = page.locator("[data-sidebar] [data-mode]");
  await expect(modes).toHaveCount(5);
  for (const width of [412, 360]) {
    await page.setViewportSize({ width, height: 839 });
    const sizes = await modes.evaluateAll((all) =>
      all.map((b) => {
        const words = document.createRange();
        words.selectNodeContents(b);
        const [text, button] = [words.getBoundingClientRect(), b.getBoundingClientRect()];
        return { tall: button.height >= 44, fits: text.top >= button.top && text.bottom <= button.bottom, seen: button.left >= 0 && button.right <= innerWidth };
      }),
    );
    expect(sizes).toEqual(sizes.map(() => ({ tall: true, fits: true, seen: true })));
  }
});

test("the ways to compare sit in the band as plain words", async ({ page }) => {
  deskOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const modes = page.locator("[data-band] [data-mode]");
  await expect(modes).toHaveText(["Side by side", "Slider", "See through", "Only changes", "Switch"]);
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

test("on a phone the band says which variant is shown, and the place is said once, in the foot", async ({ page }) => {
  phoneOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await pick(page, "ee-page-look/profile/mobile/dark.png");
  await expect(page.locator(".rv-sheet-name b")).toHaveText("profile");
  await expect(page.locator("[data-variant]")).toHaveText("mobile, dark");
  await expect(page.locator("[data-position]")).toHaveCount(1);
  await expect(page.locator("[data-open-index] [data-position]")).toHaveText(/^\d+ of \d+$/);
  await expect(page.getByRole("button", { name: "Show the keys" }), "a phone has no keys").toHaveCount(0);
});

test("on a phone the steps keep their place when the verdict's row grows and when the picture does", async ({ page }) => {
  phoneOnly();
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  const next = page.getByRole("button", { name: "Next picture" });
  await pick(page, "ee-page-look/profile/desktop/light.png");
  const before = await next.boundingBox();
  // One that looks right: Undo joins the row.
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await expect(page.locator("[data-withdraw]")).toBeVisible();
  expect(await next.boundingBox()).toEqual(before);
  const shown = await stage(page).getAttribute("data-key");
  await next.click();
  await expect(stage(page)).not.toHaveAttribute("data-key", shown!);
  await page.locator("[data-full-screen]").click();
  expect(await next.boundingBox()).toEqual(before);
  await page.getByRole("button", { name: "Previous picture" }).click();
  await expect(stage(page)).toHaveAttribute("data-key", shown!);
  // The index pulls up over a grown picture too.
  await page.locator("[data-open-index]").click();
  await expect(page.locator("[data-sidebar] [data-picture]").first()).toBeVisible();
  // Esc closes the index on top first, then shrinks the picture.
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-open-index]")).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("[data-review]")).toHaveAttribute("data-grown", "");
});

test("on a phone Esc closes the index first, then what it lay over", async ({ page }) => {
  phoneOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  const index = page.locator("[data-open-index]");
  for (const [key, under] of [["?", page.locator("[data-keys]")], ["p", page.locator(".rv-proof")]] as const) {
    await page.keyboard.press(key);
    await expect(under).toBeVisible();
    await index.click();
    await expect(index).toHaveAttribute("aria-expanded", "true");
    await page.keyboard.press("Escape");
    await expect(index).toHaveAttribute("aria-expanded", "false");
    await expect(under).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(under).toHaveCount(0);
  }
});

test("what only one layout can close goes when the window turns into the other", async ({ page }) => {
  deskOnly();
  await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
  await page.getByRole("button", { name: "Show the keys" }).click();
  await expect(page.locator("[data-keys]")).toBeVisible();
  await page.setViewportSize({ width: 412, height: 839 });
  await expect(page.locator("[data-keys]")).toHaveCount(0);
  // Nor does the index a phone pulled up stay open where nobody sees it, to take an Esc.
  await page.locator("[data-full-screen]").click();
  await page.locator("[data-open-index]").click();
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(page.locator("[data-review]")).not.toHaveAttribute("data-phone");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).not.toHaveAttribute("data-grown");
});

test("on a phone every button around the picture is big enough for a thumb", async ({ page }) => {
  phoneOnly();
  for (const [state, key] of [[WORK["needs-change"]!.world, "ee-page-look/profile/desktop/light.png"], [WORK["needs-change"]!.world, "ee-page-look/profile/desktop/dark.png"], [UNSTABLE_WORLD, "ee-page-look/profile/desktop/dark.png"], [WORK["no-before"]!.world, "ee-page-look/checkout/desktop.webm"]] as const) {
    // The same address again would keep the page of the state before.
    await page.goto("about:blank");
    await show(page, REVIEW_PATH, state);
    await pick(page, key);
    if (key.endsWith(".webm")) await expect(stage(page).locator("[data-play]")).toBeVisible();
    expect(await small(page), key).toEqual([]);
    await page.locator("[data-whole]").click();
    await expect(page.locator("form[data-compose]")).toBeVisible();
    expect(await small(page), `a note on ${key}`).toEqual([]);
    await page.locator("[data-say-more]").click();
    await expect(page.locator("[data-say-menu]")).toBeVisible();
    expect(await small(page), `the board of ${key}`).toEqual([]);
  }
});

test("on a phone the stamp is on the picture, also under a strip of runs, over a film's controls in a low window, and on a text", async ({ page }) => {
  phoneOnly();
  for (const [state, key, height] of [[WORK["needs-change"]!.world, "ee-page-look/profile/desktop/dark.png", 839], [UNSTABLE_WORLD, "ee-page-look/profile/desktop/dark.png", 839], [WORK["no-before"]!.world, "ee-page-look/checkout/desktop.webm", 553], [WORK["waits-for-you"]!.world, "ee-page-look/manifests/deployment.yaml", 839]] as const) {
    await page.setViewportSize({ width: 412, height });
    // The same address again would keep the page of the state before.
    await page.goto("about:blank");
    await show(page, REVIEW_PATH, state);
    await pick(page, key);
    if (await page.locator('[data-say="looks_right"][aria-pressed="false"]').count()) {
      // Said, the review moves on: back to it.
      await onScreen(page);
      await page.locator('[data-say="looks_right"]').click();
      await expect(stage(page)).not.toHaveAttribute("data-key", key);
      await pick(page, key);
    }
    await expect(page.locator("[data-stamp]")).toBeVisible();
    // Once the drawing is fitted, the stamp stands within the picture.
    await expect
      .poll(async () => {
        const sheet = (await stage(page).locator("figure.plate > .frame:visible, .diff-lines").boundingBox())!;
        const stamp = (await page.locator("[data-stamp]").boundingBox())!;
        // How far it is inside on each side: the least of them.
        return Math.min(stamp.y - sheet.y, sheet.y + sheet.height - stamp.y - stamp.height, stamp.x - sheet.x, sheet.x + sheet.width - stamp.x - stamp.width);
      }, key)
      .toBeGreaterThanOrEqual(0);
    // The board opens over the stamp.
    await page.locator("[data-say-more]").click();
    // It takes its place a moment after it opens. The stamp is moved to where the board is, and takes
    // presses, so what is on top there can be asked.
    const covered = () =>
      page.locator("[data-say-menu]").evaluate((menu) => {
        const stamp = document.querySelector<HTMLElement>("[data-stamp]")!;
        stamp.style.pointerEvents = "auto";
        stamp.style.top = `${menu.getBoundingClientRect().y - stamp.parentElement!.getBoundingClientRect().y + 8}px`;
        const s = stamp.getBoundingClientRect();
        return menu.contains(document.elementFromPoint(s.x + s.width / 2, s.y + s.height / 2));
      });
    await expect.poll(covered, `the board is over the stamp on ${key}`).toBe(true);
  }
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

test("looks right and how far it reaches are one filled split button, with air around the verdict's other parts", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/light.png");
  const decide = page.locator("[data-review] .verdict .decide");
  await expect(decide.locator("[data-say-more]")).toHaveClass(/bp-btn-filled/);
  const parts = await decide.evaluate((d) =>
    [...d.querySelectorAll<HTMLElement>("[data-say], [data-say-more], [data-whole], [data-split], .said")]
      .filter((e) => e.checkVisibility())
      .map((e) => ({ more: e.hasAttribute("data-say-more"), say: e.hasAttribute("data-say"), ...e.getBoundingClientRect().toJSON() })),
  );
  expect(parts.length).toBeGreaterThanOrEqual(3);
  for (const [i, a] of parts.entries())
    for (const b of parts.slice(i + 1)) {
      const sameLine = a.top < b.bottom && b.top < a.bottom;
      if (!sameLine) continue;
      const air = Math.max(b.left - a.right, a.left - b.right);
      if ((a.say && b.more) || (a.more && b.say)) expect(air, "the split's halves sit together").toBeLessThanOrEqual(4);
      else expect(air, "air between the verdict's parts").toBeGreaterThanOrEqual(14);
    }
});

test("the board of how far looks right reaches is a sheet of the drawing: square, a title strip, its button drawn in pencil", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/profile/desktop/dark.png");
  await page.locator("[data-say-more]").click();
  const board = page.locator("[data-say-menu]");
  await expect(board).toBeVisible();
  await expect(board.locator("[data-say-reach]")).toHaveClass(/bp-btn-filled/);
  const looks = await board.evaluate((b) => {
    const band = getComputedStyle(document.querySelector<HTMLElement>(".rv-head, .rv-index-title")!).backgroundColor;
    const round = [b, ...b.querySelectorAll<HTMLElement>("*")]
      .filter((e) => e.checkVisibility() && Number.parseFloat(getComputedStyle(e).borderTopLeftRadius) + Number.parseFloat(getComputedStyle(e).borderTopRightRadius) > 0)
      .map((e) => e.className || e.tagName);
    return { band, head: getComputedStyle(b.querySelector<HTMLElement>(".say-head")!).backgroundColor, round };
  });
  expect(looks.round, "square corners everywhere").toEqual([]);
  expect(looks.head, "its heading on the band colour").toBe(looks.band);
});

/** Every control the review shows that is not drawn in the blueprint style: an old button or a
 * rounded field. */
const offStyle = (page: Page) =>
  page.locator("[data-review]").evaluate((r) =>
    [...r.querySelectorAll<HTMLElement>("button, a, textarea, input, select")]
      .filter((e) => e.checkVisibility())
      .filter((e) => e.matches(".btn, .plain, .ghost, .chip, .seg *") || Number.parseFloat(getComputedStyle(e).borderTopLeftRadius) > 0)
      .map((e) => `${e.tagName.toLowerCase()}.${[...e.classList].join(".")} ${e.textContent?.trim().slice(0, 20) ?? ""}`),
  );

test("every control in the review is drawn in the blueprint style: notes and editing one", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
  await pick(page, "ee-page-look/profile/desktop/light.png");
  await expect(page.locator("[data-review] [data-edit]").first()).toBeVisible();
  expect(await offStyle(page), "a picture with notes").toEqual([]);
  await page.locator("[data-review] [data-edit]").first().click();
  await expect(page.locator("[data-edit-words]")).toBeVisible();
  expect(await offStyle(page), "editing a note").toEqual([]);
});

test("every control in the review is drawn in the blueprint style: a film's controls and writing a note", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await pick(page, "ee-page-look/checkout/desktop.webm");
  await expect(page.locator("[data-review] [data-play]")).toBeVisible();
  expect(await offStyle(page), "a film").toEqual([]);
  await page.locator("[data-review] [data-whole]").click();
  await expect(page.locator("textarea[data-words]")).toBeVisible();
  expect(await offStyle(page), "writing a note").toEqual([]);
});

test("grown, a long text scrolls within its sheet and the verdict stays at the bottom", async ({ page }) => {
  const world = structuredClone(WORK["waits-for-you"]!.world);
  const long = (node: unknown): void => {
    if (!node || typeof node !== "object") return;
    const item = node as { name?: string; diff?: unknown[] };
    if (item.name === "manifests/deployment.yaml" && item.diff)
      item.diff = Array.from({ length: 120 }, (_, k) => ({ kind: k % 9 ? "same" : "now", text: `    line: ${k}` }));
    for (const v of Object.values(node)) long(v);
  };
  long(world);
  await show(page, REVIEW_PATH, world);
  await pick(page, "ee-page-look/manifests/deployment.yaml");
  await page.keyboard.press("f");
  const diff = page.locator("[data-stage] [data-diff]");
  await expect(diff).toBeVisible();
  const view = await page.locator("[data-review] .table").evaluate((t) => {
    const pre = t.querySelector<HTMLElement>("[data-diff]")!;
    let box: HTMLElement | null = pre;
    while (box && box !== t && !(box.scrollHeight > box.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(box).overflowY))) box = box.parentElement;
    const verdict = t.querySelector<HTMLElement>(".verdict")!.getBoundingClientRect();
    return { scrolls: box !== t && box !== null, verdict: verdict.bottom, room: t.getBoundingClientRect().bottom };
  });
  expect(view.scrolls, "the text scrolls within the drawing, not the whole table").toBe(true);
  expect(Math.abs(view.verdict - view.room), "the verdict at the bottom").toBeLessThan(3);
});

test("the sheet index shows each picture in its cell, the current one in a square chalk frame", async ({ page }) => {
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  await openIndex(page);
  const side = page.locator("[data-sidebar]");
  await expect(side.locator(".rv-cell img").first()).toBeVisible();
  const cells = await side.locator(".rv-cell").evaluateAll((all) =>
    all.filter((c) => c.checkVisibility()).map((c) => ({ shows: !!c.querySelector("img, video, .text-thumb"), round: getComputedStyle(c).borderTopLeftRadius })),
  );
  expect(cells.filter((c) => !c.shows), "every cell shows its picture").toEqual([]);
  expect(cells.filter((c) => c.round !== "0px"), "square cells").toEqual([]);
  const frame = await side.evaluate((s) => {
    const chalk = document.createElement("i");
    chalk.style.color = "var(--chalk)";
    s.append(chalk);
    const want = getComputedStyle(chalk).color;
    chalk.remove();
    return { want, got: getComputedStyle(s.querySelector<HTMLElement>('.rv-cell[aria-current="true"]')!).outlineColor };
  });
  expect(frame.got, "the current cell in chalk").toBe(frame.want);
});

test("on a desk the sheet index is a sheet that ends after its last row, paper below it", async ({ page }) => {
  deskOnly();
  await show(page, REVIEW_PATH, WORK["no-before"]!.world);
  const look = await page.locator("[data-sidebar]").evaluate((s) => {
    const shown = [...s.children].filter((c) => c.checkVisibility());
    return { fill: getComputedStyle(s).backgroundColor, end: shown.at(-1)!.getBoundingClientRect().bottom, bottom: s.getBoundingClientRect().bottom };
  });
  expect(look.fill, "no sheet behind the rows").toMatch(/rgba\(0, 0, 0, 0\)|transparent/);
  expect(look.bottom - look.end, "paper under the last row").toBeGreaterThan(100);
});

for (const how of ["the arrow", "Shift+Y"] as const)
  test(`the board of how far looks right reaches opens above the verdict, never over it (${how})`, async ({ page }) => {
    await show(page, REVIEW_PATH, WORK["no-before"]!.world);
    await pick(page, "ee-page-look/profile/desktop/dark.png");
    await settled(page, true);
    if (how === "Shift+Y") await page.keyboard.press("Shift+Y");
    else await page.locator("[data-say-more]").click();
    const board = page.locator("[data-say-menu]");
    await expect(board).toBeVisible();
    // It is placed in the frame after it opens, while it still fades in from nothing.
    await expect
      .poll(() =>
        page.evaluate(() => {
          const b = document.querySelector("[data-say-menu]")!.getBoundingClientRect();
          return b.top >= 0 && b.bottom <= document.querySelector("[data-review] .verdict .decide")!.getBoundingClientRect().top + 1;
        }),
      )
      .toBe(true);
    const placed = await page.evaluate(() => {
      const b = document.querySelector("[data-say-menu]")!.getBoundingClientRect();
      const row = document.querySelector("[data-review] .verdict .decide")!.getBoundingClientRect();
      const say = document.querySelector<HTMLElement>("[data-review] .verdict [data-say]")!;
      const s = say.getBoundingClientRect();
      const hit = document.elementFromPoint(s.left + s.width / 2, s.top + s.height / 2);
      return { bottom: b.bottom, row: row.top, top: b.top, left: b.left, right: b.right, width: innerWidth, sayShows: !!hit && say.contains(hit) };
    });
    expect(placed.bottom, "above the verdict row").toBeLessThanOrEqual(placed.row + 1);
    expect(placed.sayShows, "Looks right stays in sight").toBe(true);
    expect(placed.top, "on the screen").toBeGreaterThanOrEqual(0);
    expect(placed.left).toBeGreaterThanOrEqual(0);
    expect(placed.right).toBeLessThanOrEqual(placed.width);
  });

// A sheet slides in slightly turned, so what is measured on its way must not be read as where it
// ends: the button would stay on revision A, and the pictures a little small.
test.describe("with the pages' motion", () => {
  test.use({ reducedMotion: "no-preference" });
  test("the full screen button and the pictures' height are right once a sheet slid in", async ({ page }) => {
    await show(page, REVIEW_PATH, WORK["waits-for-you"]!.world);
    // Slow enough that the first measures always fall inside the slide.
    await page.addStyleTag({ content: ".rv .stage-hold .stage { animation-duration: 0.8s !important; }" });
    await page.keyboard.press("f");
    for (const key of ["j", "j", "k"]) {
      const was = await stage(page).getAttribute("data-key");
      await page.keyboard.press(key);
      await expect(stage(page)).not.toHaveAttribute("data-key", was!);
      await onScreen(page);
      await page.waitForTimeout(1200);
      const at = () =>
        page.evaluate(() => {
          const button = document.querySelector<HTMLElement>("[data-full-screen]")!;
          const sheets = [...document.querySelectorAll("figure.plate")].map((p) => p.getBoundingClientRect()).filter((r) => r.width > 0);
          const box = button.offsetParent!.getBoundingClientRect();
          return {
            top: Math.abs(box.top + Number.parseFloat(button.style.top) - sheets[0]!.top) <= 1,
            right: Math.abs(box.right - Number.parseFloat(button.style.right) - Math.max(...sheets.map((r) => r.right))) <= 1,
            fit: button.closest<HTMLElement>("[style*='--fit']")!.style.getPropertyValue("--fit"),
          };
        });
      const slid = await at();
      expect(slid).toMatchObject({ top: true, right: true });
      // Measured anew with nothing moving, the pictures take the same height.
      await page.evaluate(() => document.querySelector("[data-full-screen]")!.closest("[style*='--fit']")!.append(document.createComment("")));
      await page.waitForTimeout(200);
      expect((await at()).fit).toBe(slid.fit);
    }
  });
});
