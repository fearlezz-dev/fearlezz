// The repositories page (`/repositories` for a signed in person): it sits in the shell like every
// other page, leads with where each default branch stands, keeps the person's own work, and names
// the overview by the overview's own count. The stills of its states are `home/<state>/<theme>`
// (pages.look.ts); those only a test can reach are `repositories/<state>/<theme>`.

import { type Page, type Route, expect, test } from "@playwright/test";
import type { Home } from "../src/proof";
import { cutOff } from "./fit";
import { serve, settled, show } from "./host";
import { HOME_STATES, NEEDS_STATES, REPOSITORY, REPOSITORY_STATES } from "./states";

const THEMES = ["light", "dark"] as const;
const LIST = "/repositories";

async function stills(page: Page, screen: string) {
  await page.evaluate(() => document.fonts.ready);
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

const down = (route: Route) => route.fulfill({ status: 503, json: { error: "down" } });
const row = (page: Page, repository: string) => page.locator(`[data-repository="${repository}"]`);
const comeBack = (page: Page) => page.evaluate(() => window.dispatchEvent(new Event("focus")));

/** The shell's ways around are there, with Repositories marked as where the page is. */
async function navigable(page: Page, isMobile: boolean, asks: number) {
  const places = page.locator(isMobile ? ".bp-tab" : ".bp-menu > .bp-menu-item");
  await expect(places).toHaveCount(2);
  await expect(page.locator(isMobile ? ".bp-tab[aria-current='page']" : ".bp-menu-item[aria-current='page']")).toHaveAttribute("href", LIST);
  await expect(places.first()).toHaveAttribute("aria-label", `Needs you, ${asks} asks`);
  await expect(page.locator("button[data-jump]")).toBeVisible();
  if (!isMobile) await expect(page.locator("[data-me]")).toHaveText("mara");
}

test("following Repositories keeps the ways around, there and back", async ({ page, isMobile }) => {
  await show(page, "/", NEEDS_STATES.overview!);
  const link = page.locator(isMobile ? `.bp-tab[href='${LIST}']` : `.bp-menu-item[href='${LIST}']`);
  await link.click();
  await expect(page).toHaveURL((url) => url.pathname === LIST);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Repositories");
  await navigable(page, isMobile, 7);
  // Into one repository, and back with the browser.
  await row(page, "seamlezz/site").getByRole("link").click();
  await expect(page).toHaveURL((url) => url.pathname === "/seamlezz/site");
  await page.goBack();
  await expect(page).toHaveURL((url) => url.pathname === LIST);
  await navigable(page, isMobile, 7);
  // The page's own way to the overview names the same count as the band and the overview.
  await expect(page.locator("[data-inbox]")).toHaveText("7 asks need you");
  await page.locator("[data-inbox]").click();
  await expect(page).toHaveURL((url) => url.pathname === "/");
  await expect(page.locator("[data-ask]")).toHaveCount(7);
});

test("repositories come first with where each default branch stands, then the person's own work", async ({ page }) => {
  await show(page, LIST, HOME_STATES.waits!);
  await expect(page).toHaveTitle("Repositories · Fearlezz");
  expect(await page.locator("[data-section]").evaluateAll((s) => s.map((e) => (e as HTMLElement).dataset.section))).toEqual(["repositories", "mine"]);
  await expect(row(page, REPOSITORY)).toHaveAttribute("data-state", "passed");
  await expect(row(page, REPOSITORY)).toContainText("2 wait for a person, 1 failing");
  await expect(row(page, "seamlezz/site")).toHaveAttribute("data-state", "failed");
  await expect(row(page, "seamlezz/infra")).toContainText("no run of its default branch is known");
  await expect(page.locator(".bp-measure")).toHaveText("3 repositories · 1 default branch fails");
  await expect(page.locator("[data-section='mine'] [data-listed]")).toHaveCount(2);
  // What waits is the overview's to list: here is only the way to it.
  await expect(page.locator("[data-section='waits']")).toHaveCount(0);
  await expect(page.locator("[data-inbox]")).toHaveText("2 asks need you");
});

test("a local run of a default branch says only that, passed or failed, where CI's says how it went", async ({ page }) => {
  const home = HOME_STATES.waits!.home as Home;
  const passed = home.repositories.find((r) => r.main?.standing === "passed")!;
  const failed = home.repositories.find((r) => r.main?.standing === "failed")!;
  const mark = (repository: string) => row(page, repository).locator(".bp-mark");
  const locally = (r: Home["repositories"][number]) => ({ ...r, main: { ...r.main!, latest: { ...r.main!.latest!, source: { kind: "local" as const, login: "mara" } } } });

  await show(page, LIST, { home: { ...home, repositories: [passed, failed] } });
  await expect(mark(passed.repository)).toHaveText("passed");
  await expect(mark(passed.repository)).toHaveClass(/bp-mark-strong is-ok/);
  await expect(mark(failed.repository)).toHaveText("failed");
  await expect(mark(failed.repository)).toHaveClass(/bp-mark-strong is-pen/);
  await expect(page.locator(".bp-measure")).toHaveText("2 repositories · 1 default branch fails");

  await show(page, LIST, { home: { ...home, repositories: [locally(passed), locally(failed)] } });
  for (const { repository } of [passed, failed]) {
    await expect(row(page, repository)).toHaveAttribute("data-state", "local");
    await expect(mark(repository)).toHaveText("local run");
    await expect(mark(repository)).toHaveClass(/bp-mark-quiet/);
    await expect(row(page, repository).getByRole("link")).toHaveAccessibleDescription(/local run$/);
    await expect(row(page, repository)).not.toContainText(/passed|failed/);
  }
  await expect(page.locator(".bp-measure")).toHaveText("2 repositories");
  await stills(page, "repositories/local-run");
});

test("a local run of the person's own work says only that, and keeps what failed and what waits", async ({ page }) => {
  const home = HOME_STATES.waits!.home as Home;
  const work = home.mine.find((w) => w.latest?.source.kind === "local")!;
  const mine = (n: number, more: Partial<typeof work>) => ({ ...work, path: `${work.path}-${n}`, work: { ...work.work, branch: `${work.work.branch}-${n}` }, ...more });
  const latest = work.latest!;
  const ci = { ...latest, source: home.repositories[0]!.main!.latest!.source, failed: 0 };
  const failed = mine(1, {});
  const passed = mine(2, { standing: "passed", word: "passed", latest: { ...latest, failed: 0 } });
  const waits = mine(3, { standing: "waits", word: "waits for a person", waits: ["1 open note"], notes: 1, latest: { ...latest, failed: 0 } });
  const proven = mine(4, { standing: "passed", word: "passed", latest: ci });
  const at = (w: typeof work) => page.locator(`[data-listed="${w.path}"]`);

  await show(page, LIST, { home: { ...home, mine: [failed, passed, waits, proven] } });
  for (const w of [failed, passed]) {
    await expect(at(w).locator(".bp-mark")).toHaveText("local run");
    await expect(at(w).locator(".bp-mark")).toHaveClass(/bp-mark-quiet/);
    await expect(at(w)).toHaveAttribute("data-state", "local");
    await expect(at(w)).toContainText("local run, not reviewed");
    await expect(at(w)).not.toContainText("passed");
  }
  await expect(at(failed)).toContainText("2 failed");
  // On one line at every width the row may have, so also where a line would break between them.
  const lines = await at(failed).locator(".rl-detail").evaluate((e: HTMLElement) => {
    const text = e.firstChild!;
    const start = text.textContent!.search(/2\sfailed/);
    const range = document.createRange();
    range.setStart(text, start);
    range.setEnd(text, start + "2 failed".length);
    let most = 0;
    for (let width = 80; width <= 400; width += 4) {
      e.style.width = `${width}px`;
      most = Math.max(most, new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size);
    }
    e.style.width = "";
    return most;
  });
  expect(lines).toBe(1);
  await expect(at(failed).getByRole("link")).toHaveAccessibleDescription(/2\sfailed local run$/);
  await expect(at(waits).locator(".bp-mark")).toHaveText("waits for a person");
  await expect(at(waits)).toContainText("1 open note · local run, not reviewed");
  await expect(at(proven).locator(".bp-mark")).toHaveText("passed");
  await expect(at(proven).locator(".bp-mark")).toHaveClass(/bp-mark-strong is-ok/);
  await stills(page, "repositories/local-work");
  // Whole in its row on a short and narrow phone too, clear of its words.
  for (const [width, height] of [[360, 568], [320, 568]] as const) {
    await page.setViewportSize({ width, height });
    for (const w of [failed, passed, waits, proven]) {
      const [row, said, what] = [(await at(w).boundingBox())!, (await at(w).locator(".bp-mark").boundingBox())!, (await at(w).locator(".rl-what").boundingBox())!];
      expect(said.x).toBeGreaterThanOrEqual(row.x);
      expect(said.x + said.width).toBeLessThanOrEqual(row.x + row.width);
      expect(said.x >= what.x + what.width || said.y >= what.y + what.height || said.y + said.height <= what.y, `${w.word} beside its words at ${width}`).toBe(true);
    }
  }
});

test("the page is read again when a person returns to it, and keeps the focus", async ({ page }) => {
  await show(page, LIST, HOME_STATES.waits!);
  const link = row(page, REPOSITORY).getByRole("link");
  await link.focus();
  await serve(page, HOME_STATES.calm!);
  await comeBack(page);
  await expect(page.locator("[data-inbox]")).toHaveText("Nothing needs you");
  await expect(page.locator("[data-repository]")).toHaveCount(1);
  await expect(page.locator("[data-section='mine']")).toHaveCount(0);
  await expect(link).toBeFocused();
});

test("a row that moves as it is read again keeps the focus", async ({ page }) => {
  await show(page, LIST, HOME_STATES.waits!);
  const home = HOME_STATES.waits!.home as Home;
  const last = row(page, "seamlezz/infra").getByRole("link");
  await last.focus();
  // Its work moved on, so it comes first now.
  await serve(page, { home: { ...home, repositories: [...home.repositories].reverse() } });
  await comeBack(page);
  await expect(page.locator("[data-repository]").first()).toHaveAttribute("data-repository", "seamlezz/infra");
  await expect(last).toBeFocused();
});

test("a row's link says where it stands to a screen reader", async ({ page }) => {
  await show(page, LIST, HOME_STATES.waits!);
  await expect(row(page, "seamlezz/site").getByRole("link")).toHaveAccessibleDescription(/1 waits for a person.*main.*failed/);
  await expect(page.locator("[data-section='mine'] [data-listed] a").first()).toHaveAccessibleDescription(/seamlezz\/fearlezz.*running/);
});

test("a long branch name is read whole", async ({ page }) => {
  await show(page, LIST, HOME_STATES["long-names"]!);
  const cut = await page.locator("[data-repository] code").evaluateAll((all) => all.filter((e) => e.scrollWidth > e.clientWidth + 1).length);
  expect(cut).toBe(0);
});

test("the keyboard reaches every part of the page", async ({ page }) => {
  await show(page, LIST, HOME_STATES.waits!);
  await page.keyboard.press("2");
  await expect(page.locator("#section-mine")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.locator("[data-section='mine'] [data-listed] a").first()).toBeFocused();
  await page.keyboard.press("1");
  await expect(page.locator("#section-repositories")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(row(page, REPOSITORY).getByRole("link")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === `/${REPOSITORY}`);
});

test("Jump opens here, and Esc returns to the overview", async ({ page }) => {
  await show(page, LIST, HOME_STATES.waits!);
  await page.locator("button[data-jump]").click();
  await expect(page.getByRole("dialog", { name: "Jump or run" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === LIST);
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === "/");
});

test("a person's repositories are found without a reload", async ({ page }) => {
  await show(page, LIST, NEEDS_STATES.finding!);
  await expect(page.locator("[data-unsure]")).toContainText("still finding your repositories");
  // Not all is known, so the page never says that nothing waits or that there is none.
  await expect(page.locator("[data-inbox]")).toHaveCount(0);
  await expect(page.getByText("No repository has sent a proof yet")).toHaveCount(0);
  await serve(page, HOME_STATES.calm!);
  await expect(page.locator("[data-repository]")).toHaveCount(1, { timeout: 10_000 });
  await expect(page.locator("[data-unsure]")).toHaveCount(0);
  await expect(page.locator("[data-inbox]")).toHaveText("Nothing needs you");
});

test("GitHub not answering is said, beside what is known too", async ({ page }) => {
  await show(page, LIST, HOME_STATES.unsure!);
  await expect(page.locator("[data-unsure]")).toContainText("GitHub did not answer about 1 repository");
  await expect(page.locator("[data-inbox]")).toHaveCount(0);
  await expect(page.getByText("No repository has sent a proof yet")).toHaveCount(0);
  // The repository that is missing may be the one that fails.
  const calm = HOME_STATES.calm!.home as Home;
  await show(page, LIST, { home: { ...calm, unsure: 1 } });
  await expect(page.locator(".bp-measure")).toHaveText("1 repository");
  await show(page, LIST, NEEDS_STATES["unsure-some"]!);
  await expect(page.locator("[data-unsure]")).toBeVisible();
  await expect(page.locator("[data-repository]")).toHaveCount(3);
  await expect(page.locator("[data-inbox]")).toHaveText("1 ask needs you");
});

test("while it loads the page is in the shell already", async ({ page, isMobile }) => {
  await serve(page, HOME_STATES.waits!);
  let answer!: () => void;
  const held = new Promise<void>((go) => (answer = go));
  await page.route("**/api/v2/home", async (route) => {
    await held;
    await route.fallback();
  });
  await page.goto(LIST);
  await expect(page.locator("[aria-busy='true']")).toBeVisible();
  await expect(page.locator(isMobile ? ".bp-tab[aria-current='page']" : ".bp-menu-item[aria-current='page']")).toHaveAttribute("href", LIST);
  await stills(page, "repositories/loading");
  answer();
  await expect(page.locator("[data-repository]")).toHaveCount(3);
});

test("a host that cannot say offers to try again, and keeps what it said before", async ({ page, isMobile }) => {
  await serve(page, HOME_STATES.waits!);
  await page.route("**/api/v2/home", down);
  await page.goto(LIST);
  await settled(page, false);
  await expect(page.getByRole("alert")).toContainText("The host answered 503");
  await expect(page.locator("[data-inbox]")).toHaveCount(0);
  await stills(page, "repositories/failed");
  await page.unroute("**/api/v2/home", down);
  await page.locator("[data-retry]").click();
  await expect(page.locator("[data-repository]")).toHaveCount(3);
  await navigable(page, isMobile, 2);
  await page.route("**/api/v2/home", down);
  await comeBack(page);
  await expect(page.locator(".bp-live")).toHaveText("Offline");
  await expect(page.locator("[data-stale]")).toContainText("The host answered 503");
  await expect(page.locator("[data-repository]")).toHaveCount(3);
  await stills(page, "repositories/offline");
  await page.unroute("**/api/v2/home", down);
  await page.locator("[data-retry]").click();
  await expect(page.locator("[data-stale]")).toHaveCount(0);
  // An old answer never says that nothing waits now.
  await serve(page, HOME_STATES.calm!);
  await comeBack(page);
  await expect(page.locator("[data-inbox]")).toHaveText("Nothing needs you");
  await page.route("**/api/v2/home", down);
  await comeBack(page);
  await expect(page.locator("[data-stale]")).toBeVisible();
  await expect(page.locator("[data-inbox]")).toHaveCount(0);
  await expect(page.locator(".bp-measure")).toHaveText("1 repository");
  await expect(page.locator(".bp-footer")).toHaveCount(0);
});

test("trying again with the keyboard leaves the focus on the page", async ({ page }) => {
  await serve(page, HOME_STATES.waits!);
  await page.route("**/api/v2/home", down);
  await page.goto(LIST);
  for (const again of [false, true]) {
    if (again) {
      await page.route("**/api/v2/home", down);
      await comeBack(page);
    }
    await page.locator("[data-retry]").focus();
    await page.unroute("**/api/v2/home", down);
    await page.keyboard.press("Enter");
    await expect(page.locator("[data-retry]")).toHaveCount(0);
    await expect(page.locator("#section-repositories")).toBeFocused();
  }
});

test("when the host answers again by itself the focus of Try again goes on, and nothing scrolls", async ({ page }) => {
  const home = HOME_STATES.waits!.home as Home;
  const many = Array.from({ length: 24 }, (_, n) => ({ ...home.repositories[0]!, repository: `seamlezz/repository-${n}` }));
  await show(page, LIST, { home: { ...home, repositories: many } });
  const region = page.locator(".bp-shell-content");
  await page.route("**/api/v2/home", down);
  await comeBack(page);
  await page.locator("[data-retry]").focus();
  await region.evaluate((r) => r.scrollTo({ top: 300, behavior: "instant" }));
  // A read that fails again leaves the focus where it is.
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-retry]")).toHaveText("Try again");
  await expect(page.locator("[data-retry]")).toBeFocused();
  await page.unroute("**/api/v2/home", down);
  await comeBack(page);
  await expect(page.locator("[data-retry]")).toHaveCount(0);
  await expect(page.locator("#section-repositories")).toBeFocused();
  expect(await region.evaluate((r) => r.scrollTop)).toBe(300);
});

test("trying again with the focus elsewhere moves nothing", async ({ page }) => {
  await show(page, LIST, HOME_STATES.waits!);
  const retry = page.locator("[data-retry]");
  await page.route("**/api/v2/home", down);
  await comeBack(page);
  await expect(retry).toBeVisible();
  await page.unroute("**/api/v2/home", down);
  // The host fails again, then answers, each held until the focus has left the button.
  for (const answers of [false, true]) {
    let answer!: () => void;
    const held = new Promise<void>((go) => (answer = go));
    const slow = async (route: Route) => {
      await held;
      await (answers ? route.fallback() : down(route));
    };
    await page.route("**/api/v2/home", slow);
    await retry.focus();
    await page.keyboard.press("Enter");
    await expect(retry).toHaveText("Asking");
    await retry.evaluate((b: HTMLElement) => b.blur());
    answer();
    if (answers) await expect(retry).toHaveCount(0);
    else await expect(retry).toHaveText("Try again");
    await expect(page.locator("#section-repositories")).not.toBeFocused();
    await page.unroute("**/api/v2/home", slow);
  }
});

test("signed out, the page is what anyone sees", async ({ page }) => {
  await show(page, LIST, HOME_STATES["signed-out"]!);
  await expect(page.locator(".bp-shell")).toHaveCount(0);
  await expect(page).toHaveTitle("Fearlezz");
  await expect(page.locator("a[href^='/login']").first()).toBeVisible();
});

for (const name of Object.keys(HOME_STATES).filter((n) => !n.startsWith("signed-out"))) {
  test(`repositories: ${name} fits the window, and only its region scrolls`, async ({ page }) => {
    await show(page, LIST, HOME_STATES[name]!);
    await page.evaluate(() => document.fonts.ready);
    expect(await cutOff(page), "nothing runs past the window's edge").toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollHeight - window.innerHeight)).toBeLessThanOrEqual(0);
  });
}

test("a repository's page still marks Repositories", async ({ page, isMobile }) => {
  await show(page, `/${REPOSITORY}`, { ...REPOSITORY_STATES.works!, home: HOME_STATES.waits!.home! });
  await navigable(page, isMobile, 2);
});
