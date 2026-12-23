// A repository's page in the shell: six sections drawn from what the host stores (open work
// from the listing, time, health and checks from the stored health, releases, admin), keys 1 to 6 that
// jump to them, and a page that never scrolls but for its one region. Stills are
// `repository/<state>/<theme>`, and `repository/<state>/<section>/<theme>` after a jump; the
// project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import { show } from "./host";
import { REPOSITORY_PATH, REPOSITORY_STATES } from "./states";

const THEMES = ["light", "dark"] as const;

/** Stills of the window in each theme, once every pencil layer drew at its final size. */
async function stills(page: Page, screen: string) {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

/** How far section `id`'s top sits below the top of the page's scrolling region. */
const offset = (page: Page, id: string) =>
  page.evaluate((id) => {
    const region = document.querySelector(".bp-shell-content")!;
    const section = document.getElementById(`section-${id}`)!;
    return Math.round(section.getBoundingClientRect().top - region.getBoundingClientRect().top) + 0;
  }, id);

test("the six sections render from what the host stores", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.works!);
  const sections = page.locator("[data-section]");
  await expect(sections).toHaveCount(6);
  expect(await sections.evaluateAll((s) => s.map((e) => (e as HTMLElement).dataset.section))).toEqual(["work", "time", "health", "checks", "releases", "admin"]);
  // Repositories is where this page is: the Repos tab on a phone, the band's place on a desktop.
  await expect(page.locator(".bp-tab[aria-current='page']")).toHaveAttribute("aria-label", "Repositories");
  await expect(page.locator(".bp-menu-item[aria-current='page']")).toHaveText("Repositories");
  // 1: every open work but the default branch's, those that wait for a person first.
  const work = page.locator('[data-section="work"]');
  await expect(work.locator("[data-work]").first()).toHaveAttribute("data-work", "feat/profile-save");
  // A person knows a work by its title, not its branch.
  await expect(work.locator("[data-work] b").first()).toHaveText("feat: save the profile in one step");
  await expect(work.locator('[data-work="main"]')).toHaveCount(0);
  await expect(work.locator('[data-work="feat/dark-mode"]')).toHaveCount(0);
  await expect(page.locator("[data-main]")).toHaveAttribute("data-state", "passed");
  // 2: one lane per CI job, the gate last, the pacing job named under the scale.
  const lanes = page.locator('[data-section="time"] [data-lane]');
  expect(await lanes.evaluateAll((l) => l.map((e) => (e as HTMLElement).dataset.lane))).toEqual(["linux", "looks", "macos", "gate"]);
  await expect(page.locator('[data-lane="linux"] [data-check]')).toHaveCount(4);
  await expect(page.locator('[data-section="time"] .bp-measure')).toHaveText("7m 50s, macos sets the pace");
  // 3: health with the checks and tests that change their answer.
  const health = page.locator('[data-section="health"]');
  await expect(health.getByText("fails most")).toBeVisible();
  await expect(health.locator("[data-flip]")).toHaveCount(1);
  await expect(health.locator('[data-flip="tests/ee on linux"] a')).toHaveAttribute("href", `${REPOSITORY_PATH}/work/feat%2Fdark-mode`);
  await expect(health.locator("[data-test]")).toHaveCount(2);
  await expect(health.locator(".rp-bars a")).toHaveCount(30);
  // 4: checks with their time trends, the quick ones folded until asked for.
  const checks = page.locator('[data-section="checks"]');
  await expect(checks.locator("[data-check]")).toHaveCount(6);
  await expect(checks.locator('[data-check="ee-page-look"] .rp-spark svg path')).toHaveCount(1);
  await expect(checks.locator('[data-check="ee-page-look"] .rp-job')).toHaveText("looks");
  await checks.locator("[data-fold]").click();
  await expect(checks.locator("[data-check]")).toHaveCount(8);
  // 5: releases, which the host does not keep yet, as a ghost that says so.
  await expect(page.locator('[data-section="releases"] [data-empty] [data-fill]')).toHaveText("The host keeps no releases yet.");
});

/** What section 6 says to a person not signed in, with its button. */
const SIGN_IN = "Sign in to see what waits on this repository.Sign in";

/** The sentences the page's ghosts carry, in order. */
const fills = (page: Page) => page.locator("[data-fill]").allTextContents();

test("an empty section is its ghost, with one sentence", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES["no-open"]!);
  // Nothing open, no job timed: the shapes they will take, each saying what fills it.
  await expect(page.locator('[data-section="work"] [data-empty]')).toBeVisible();
  await expect(page.locator('[data-section="time"] [data-empty]')).toBeVisible();
  expect(await fills(page)).toEqual(["A branch shows here once CI proves it.", "No CI job of these runs was timed.", "No check or test changed its answer by itself.", "The host keeps no releases yet.", SIGN_IN]);
  // No check names its job, so the job column goes.
  await expect(page.locator(".rp-jobless")).toHaveCount(1);
  await expect(page.locator(".rp-jobless .rp-job").first()).toBeHidden();
});

test("one cause is said once, on the first section it empties", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES["no-runs"]!);
  for (const id of ["time", "health", "checks"]) await expect(page.locator(`[data-section="${id}"] [data-empty]`).first()).toBeVisible();
  expect(await fills(page)).toEqual(["Fills after the first CI run.", "The host keeps no releases yet.", SIGN_IN]);
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.unloaded!);
  await expect(page.locator("[data-retry]")).toHaveCount(1);
  await expect(page.locator('[data-section="time"] [data-fill]')).toContainText("The health could not be loaded.");
});

test("two sheets side by side are as tall as each other", async ({ page }) => {
  for (const world of ["works", "no-runs", "unloaded"]) {
    await show(page, REPOSITORY_PATH, REPOSITORY_STATES[world]!);
    const sheets = page.locator('[data-section="health"] > .rp-sheet');
    await expect(sheets).toHaveCount(2);
    const [a, b] = await sheets.evaluateAll((s) => s.map((e) => e.getBoundingClientRect()));
    if (a!.top === b!.top) expect(Math.round(a!.height)).toBe(Math.round(b!.height));
  }
});

test("a repository nothing has proven is one fresh sheet", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.empty!);
  await expect(page.locator("[data-fresh]")).toBeVisible();
  await expect(page.locator("[data-section]")).toHaveCount(0);
  await expect(page.locator("[data-jump]")).toHaveCount(1);
  await expect(page.locator(".bp-shell-keys")).not.toContainText("1 to 6");
  await expect(page.locator("[data-fresh] [data-fill]")).toContainText("fearlezz setup init --ci host");
  await expect(page.locator("[data-fresh] .bp-footer")).toContainText("not proven yet");
  // Keys 1 to 6 and the palette leave the page alone: there are no sections.
  await page.evaluate(() => document.addEventListener("keydown", (e) => (document.body.dataset.taken = String(e.defaultPrevented))));
  await page.keyboard.press("3");
  await expect(page.locator("body")).toHaveAttribute("data-taken", "false");
  await page.keyboard.press("/");
  await page.keyboard.type("Health");
  await expect(page.getByText("section 3")).toHaveCount(0);
});

test("keys 1 to 6 jump to a section", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.works!);
  for (const [key, id] of [
    ["4", "checks"],
    ["2", "time"],
    ["5", "releases"],
    ["6", "admin"],
    ["1", "work"],
    ["3", "health"],
  ] as const) {
    await page.keyboard.press(key);
    const region = await page.evaluate(() => {
      const r = document.querySelector(".bp-shell-content")!;
      return { room: r.scrollHeight - r.clientHeight, top: r.scrollTop };
    });
    // A section the region cannot scroll to the top (the last ones) sits as high as it goes.
    if (region.top < region.room) expect(await offset(page, id)).toBe(0);
    else expect(await offset(page, id)).toBeGreaterThanOrEqual(0);
    await expect(page.locator(`#section-${id}`)).toBeFocused();
  }
  // The palette offers the same jumps.
  await page.keyboard.press("1");
  await page.keyboard.press("/");
  await page.keyboard.type("Health");
  await page.keyboard.press("Enter");
  await expect(page.locator("#section-health")).toBeFocused();
});

/** WCAG contrast of `color` against the band and the sheet, both read from the drawing's tokens. */
const contrasts = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((key) => {
    const rgb = (c: string) => (c.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
    const lum = (c: string) => {
      const [r, g, b] = rgb(c).map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
      return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
    };
    const ratio = (a: string, b: string) => {
      const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m);
      return Math.round(((x! + 0.05) / (y! + 0.05)) * 100) / 100;
    };
    // A token read as a colour: a probe inside the drawing resolves it.
    const token = (name: string) => {
      const probe = document.createElement("i");
      probe.style.color = `var(${name})`;
      key.appendChild(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return c;
    };
    const color = getComputedStyle(key).color;
    return { band: ratio(color, token("--band")), sheet: ratio(color, token("--sheet")) };
  });

test("on light, section keys and footer keys read on the band and the sheet", async ({ page }, info) => {
  test.skip(info.project.name === "mobile", "a phone shows no keys");
  await page.emulateMedia({ colorScheme: "light" });
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.works!);
  for (const selector of [".rp-jumps kbd", ".rp-strip .rp-n", ".bp-shell-keys kbd"]) {
    const ratio = await contrasts(page, selector);
    expect(ratio.band, `${selector} on the band`).toBeGreaterThanOrEqual(4.5);
    expect(ratio.sheet, `${selector} on the sheet`).toBeGreaterThanOrEqual(4.5);
  }
});

test("the page never scrolls; only its region does", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.works!);
  const sizes = () =>
    page.evaluate(() => {
      const region = document.querySelector<HTMLElement>(".bp-shell-content")!;
      return { page: document.documentElement.scrollHeight - window.innerHeight, scrolled: window.scrollY, region: region.scrollHeight - region.clientHeight };
    });
  const before = await sizes();
  expect(before.page).toBeLessThanOrEqual(0);
  expect(before.region).toBeGreaterThan(0);
  await page.mouse.move(200, 300);
  await page.mouse.wheel(0, 3000);
  await page.keyboard.press("5");
  expect((await sizes()).scrolled).toBe(0);
});

for (const [name, world] of Object.entries(REPOSITORY_STATES)) {
  test(`repository page: ${name}`, async ({ page }) => {
    await show(page, REPOSITORY_PATH, world);
    await stills(page, `repository/${name}`);
    if (name === "empty") return;
    // The sections a window shows only after a jump, filled or as ghosts.
    for (const [key, section] of [
      ["3", "health"],
      ["4", "checks"],
      ["5", "releases"],
    ] as const) {
      await page.keyboard.press(key);
      await stills(page, `repository/${name}/${section}`);
    }
  });
}
