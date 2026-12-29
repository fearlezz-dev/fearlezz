// What needs you (`/` for a signed in person): the overview's columns of asks, where each card
// leads, asks that come and go while it is open, nothing to do, and a host that cannot say.
// Stills are `needs/<state>/<theme>`; the project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import type { Home } from "../src/proof";
import { cutOff } from "./fit";
import { serve, settled, show } from "./host";
import { NEEDS_STATES, REPOSITORY } from "./states";

const THEMES = ["light", "dark"] as const;

async function stills(page: Page, screen: string) {
  await page.evaluate(() => document.fonts.ready);
  expect(await cutOff(page), "nothing runs past the window's edge").toEqual([]);
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

const card = (page: Page, kind: string, pull: number, repository = REPOSITORY) => page.locator(`[data-ask="${kind} /${repository}/pull/${pull}"]`);
const current = (page: Page) => page.locator("[data-ask][data-current]");

for (const [name, world] of Object.entries(NEEDS_STATES)) {
  test(`needs: ${name}`, async ({ page }) => {
    await show(page, "/", world);
    await stills(page, `needs/${name}`);
  });
}

test("the overview has a column per kind, the longest waiting first, and keys move and open", async ({ page }) => {
  await show(page, "/", NEEDS_STATES.overview!);
  const kinds = await page.locator(".ny-col").evaluateAll((cols) => cols.map((c) => (c as HTMLElement).dataset.kind));
  expect(kinds).toEqual(["merge", "look", "accept", "stuck", "conflict"]);
  await expect(page.locator("[data-kind='look'] [data-ask]").first()).toContainText("a new pricing table");
  await page.keyboard.press("2");
  await expect(current(page)).toContainText("a new pricing table");
  await page.keyboard.press("j");
  await expect(current(page)).toContainText("save the profile");
  await page.keyboard.press("Enter");
  // A look opens the review of its pictures.
  await expect(page).toHaveURL((url) => url.pathname === `/${REPOSITORY}/pull/1` && url.hash === "#review");
});

test("a merge leads to its page, where a person merges it", async ({ page }) => {
  await show(page, "/", NEEDS_STATES.overview!);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === `/${REPOSITORY}/pull/137`);
});

test("a click anywhere on a card opens it, and its GitHub link its pull request", async ({ page, context }) => {
  await context.route("https://github.com/**", (route) => route.fulfill({ contentType: "text/html", body: "<!doctype html><title>GitHub</title>" }));
  await show(page, "/", NEEDS_STATES.overview!);
  const accept = card(page, "accept", 3);
  const opened = page.waitForEvent("popup");
  await accept.getByRole("link", { name: "GitHub" }).click();
  expect((await opened).url()).toBe(`https://github.com/${REPOSITORY}/pull/3`);
  // The title's link lies over the whole card, so the mouse presses it where the words are.
  await accept.locator(".ny-card-ask").click({ force: true });
  await expect(page).toHaveURL((url) => url.pathname === `/${REPOSITORY}/pull/3`);
});

test("asks come and go when a person returns to the page, and the title counts them", async ({ page }) => {
  await show(page, "/", NEEDS_STATES["one-ask"]!);
  await expect(page).toHaveTitle("(1) Needs you · Fearlezz");
  await serve(page, NEEDS_STATES.overview!);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page).toHaveTitle("(7) Needs you · Fearlezz");
  await serve(page, NEEDS_STATES.empty!);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
  await expect(page.getByText("CI proves 1 change of yours. 1 change of yours needs more work first.")).toBeVisible();
  await expect(page).toHaveTitle("Needs you · Fearlezz");
  await page.keyboard.press("r");
  await expect(page).toHaveURL((url) => url.pathname === "/repositories");
});

test("a read that changes nothing keeps the focus where it was", async ({ page }) => {
  await show(page, "/", NEEDS_STATES.overview!);
  const link = card(page, "accept", 3).getByRole("link", { name: "GitHub" });
  await link.focus();
  const read = page.waitForResponse("**/api/v2/home");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await read;
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await expect(link).toBeFocused();
});

test("workflows to start are one quiet line of links to GitHub, in no count", async ({ page }) => {
  await show(page, "/", NEEDS_STATES.starts!);
  const line = page.getByRole("region", { name: "Workflows to start on GitHub" });
  const link = line.getByRole("link", { name: `${REPOSITORY} #300: docs: fix typo 1`, exact: true });
  // The title is in its name, so nothing says it a second time.
  await expect(link).toHaveAccessibleDescription("");
  await expect(link).toHaveAttribute("href", `https://github.com/${REPOSITORY}/pull/300`);
  await expect(page).toHaveTitle("(7) Needs you · Fearlezz");
  await expect(page.locator("[data-ask]")).toHaveCount(7);
  // A read that changes nothing keeps the focus in it.
  await link.focus();
  const read = page.waitForResponse("**/api/v2/home");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await read;
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  await expect(link).toBeFocused();
});

test("with only workflows to start, no page says that nothing needs the person", async ({ page }) => {
  await show(page, "/", NEEDS_STATES["starts-only"]!);
  await expect(page.getByRole("heading", { name: "Only workflows to start" })).toBeVisible();
  await expect(page.getByText("Nothing needs you")).toHaveCount(0);
  await expect(page).toHaveTitle("Needs you · Fearlezz");
  await show(page, "/repositories", NEEDS_STATES["starts-only"]!);
  await expect(page.locator("[data-inbox]")).toHaveText("Only workflows to start");
});

test("workflows the host could not read are said to be unknown, in no count, until they are read", async ({ page }) => {
  const world = NEEDS_STATES["starts-unread"]!;
  const home = world.home as Home;
  await show(page, "/", world);
  const line = page.getByRole("region", { name: "Workflows to start on GitHub" });
  await expect(page.getByRole("heading", { name: "Workflows may wait to start" })).toBeVisible();
  await expect(line.getByRole("status")).toHaveText(`Some may wait in ${REPOSITORY}. Fearlezz keeps checking.`);
  await expect(line.getByRole("link")).toHaveCount(0);
  await expect(page.getByText("Nothing needs you")).toHaveCount(0);
  // Signing in again reads nothing sooner.
  await expect(page.getByText(/sign (in|out)/i)).toHaveCount(0);
  await expect(page).toHaveTitle("Needs you · Fearlezz");
  // A read that GitHub answered: nothing held, and the page says so.
  await serve(page, { home: { ...home, starts_unread: [] } });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.getByRole("heading", { name: "Nothing needs you" })).toBeVisible();
  await expect(line).toHaveCount(0);

  await show(page, "/repositories", world);
  await expect(page.locator("[data-inbox]")).toHaveText("Workflows may wait to start");
  // They are no asks, so how many of those there are is still known.
  await expect(page.locator(".bp-footer")).toContainText("asks0");
});

test("a workflow to start keeps the focus while others may wait that the host could not read", async ({ page }) => {
  const world = NEEDS_STATES.starts!;
  const home = world.home as Home;
  await show(page, "/", world);
  const link = page.locator("[data-start]").first();
  await link.focus();
  for (const starts_unread of [[REPOSITORY], []]) {
    await serve(page, { home: { ...home, starts_unread } });
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(page.locator("[data-starts-unread]")).toHaveCount(starts_unread.length);
    await expect(link).toBeFocused();
  }
  await expect(page.locator("[data-ask]")).toHaveCount(7);
});

for (const from of ["link", "button"]) {
  test(`the focus stays in the line when all it shows are too old to show, from a ${from}`, async ({ page }) => {
    const world = NEEDS_STATES["starts-many"]!;
    const home = world.home as Home;
    await show(page, "/", world);
    const line = page.locator("[data-starts]");
    await (from === "link" ? line.locator("[data-start]").nth(1) : line.getByRole("button")).focus();
    await serve(page, { home: { ...home, starts: [], starts_unread: [REPOSITORY] } });
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(line.locator("[data-start]")).toHaveCount(0);
    await expect(line.getByRole("status")).toBeFocused();
    // Read again, they are back, and so is the focus.
    await serve(page, world);
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(line.locator("[data-start]")).toHaveCount(5);
    await expect(line.locator("[data-start]").first()).toBeFocused();
    // Somebody elsewhere on the page stays there.
    const elsewhere = page.locator("[data-ask] [data-pull]").first();
    await elsewhere.focus();
    await serve(page, { home: { ...home, starts: [], starts_unread: [REPOSITORY] } });
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(line.locator("[data-start]")).toHaveCount(0);
    await expect(elsewhere).toBeFocused();
  });
}

test("many workflows to start stay one line, the rest a step away", async ({ page }) => {
  await show(page, "/", NEEDS_STATES["starts-many"]!);
  await expect(page.locator("[data-start]:visible")).toHaveCount(5);
  const rest = page.locator("[data-starts]").getByRole("button");
  await expect(rest).toHaveText("3 more");
  await expect(rest).toHaveAttribute("aria-expanded", "false");
  // It looks like something to press, as the links beside it do, closed and open.
  await expect(rest).toHaveCSS("text-decoration-line", "underline");
  await rest.press("Enter");
  await expect(page.locator("[data-start]:visible")).toHaveCount(8);
  await expect(rest).toHaveAttribute("aria-expanded", "true");
  await expect(rest).toHaveText("Show fewer");
  await expect(rest).toHaveCSS("text-decoration-line", "underline");
  await expect(rest).toBeFocused();
  await expect(page).toHaveURL((url) => url.pathname === "/");
  await stills(page, "needs/starts-open");
  await rest.press("Enter");
  await expect(page.locator("[data-start]:visible")).toHaveCount(5);
});

test("a workflow to start keeps the focus when one before it leaves", async ({ page }) => {
  const world = NEEDS_STATES["starts-many"]!;
  const home = world.home as Home;
  await show(page, "/", world);
  await page.locator("[data-starts]").getByRole("button").click();
  const sixth = page.locator("[data-start]").nth(5);
  await expect(sixth).toHaveAttribute("href", home.starts[5]!.url);
  await sixth.focus();
  await serve(page, { home: { ...home, starts: home.starts.slice(1) } });
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.locator("[data-start]")).toHaveCount(7);
  const fifth = page.locator("[data-start]").nth(4);
  await expect(fifth).toHaveAttribute("href", home.starts[5]!.url);
  await expect(fifth).toBeFocused();
});

for (const opened of [false, true]) {
  test(`the focus goes to the last of the workflows to start when "${opened ? "Show fewer" : "more"}" leaves, and only then`, async ({ page }) => {
    const world = NEEDS_STATES["starts-many"]!;
    const home = world.home as Home;
    const links = page.locator("[data-start]");
    const rest = page.locator("[data-starts]").getByRole("button");
    /** The page reads again, and only the first `n` still wait. */
    const left = async (n: number, shown: number) => {
      await serve(page, { home: { ...home, starts: home.starts.slice(0, n) } });
      await page.evaluate(() => window.dispatchEvent(new Event("focus")));
      await expect(links).toHaveCount(shown);
      await expect(rest).toHaveCount(n > 5 ? 1 : 0);
    };
    await show(page, "/", world);
    if (opened) await rest.click();
    await rest.focus();
    // One less, and the control stays with its focus.
    await left(7, opened ? 7 : 5);
    if (!opened) await expect(rest).toHaveText("2 more");
    await expect(rest).toBeFocused();
    await left(5, 5);
    await expect(links.last()).toBeFocused();
    // Somebody elsewhere on the page stays there when it leaves.
    await left(8, opened ? 8 : 5);
    const elsewhere = page.locator("[data-ask] [data-pull]").first();
    await elsewhere.focus();
    await left(5, 5);
    await expect(elsewhere).toBeFocused();
  });
}

test("the workflows to start keep the focus and stay open when the last ask leaves and a first one comes", async ({ page }) => {
  const world = NEEDS_STATES["starts-many"]!;
  const home = world.home as Home;
  const links = page.locator("[data-start]");
  const rest = page.locator("[data-starts]").getByRole("button");
  /** The page reads again and shows what the host says now, under `headline`. */
  const reads = async (more: Partial<Home>, headline: string) => {
    await serve(page, { home: { ...home, ...more } });
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(page.locator("[data-headline]")).toHaveText(headline);
  };
  /** Every way the page may look, from asks to none and back. */
  const everyWay = async (stays: () => Promise<void>) => {
    await stays();
    await reads({ asks: [] }, "Only workflows to start");
    await stays();
    await reads({ asks: [], unsure: 1 }, "Not known right now");
    await stays();
    await reads({ asks: [], finding: true }, "Finding your repositories");
    await stays();
    await reads({}, "Needs you");
    await stays();
  };
  await show(page, "/", world);

  await links.nth(1).focus();
  await everyWay(async () => {
    await expect(links).toHaveCount(5);
    await expect(links.nth(1)).toBeFocused();
  });
  // Opened, the rest stays open, also the link in it that has the focus, then its button.
  await rest.click();
  await links.nth(6).focus();
  await everyWay(async () => {
    await expect(links).toHaveCount(8);
    await expect(rest).toHaveAttribute("aria-expanded", "true");
    await expect(links.nth(6)).toBeFocused();
  });
  await rest.focus();
  await everyWay(async () => {
    await expect(rest).toHaveText("Show fewer");
    await expect(rest).toBeFocused();
  });
});

test("repositories GitHub did not answer about are said, never shown as nothing waiting", async ({ page }) => {
  await show(page, "/", NEEDS_STATES["unsure-some"]!);
  await expect(page.locator("[data-unsure]")).toContainText("GitHub did not answer about 1 repository");
  await expect(page.locator("[data-ask]")).toHaveCount(1);
  await show(page, "/", NEEDS_STATES["unsure-all"]!);
  await expect(page.getByRole("alert")).toContainText("GitHub did not answer about 2 repositories");
  await expect(page.locator("[data-empty]")).toHaveCount(0);
});

test("someone whose repositories are still being found is told so, and sees what waits once found", async ({ page }) => {
  await show(page, "/", NEEDS_STATES.finding!);
  await expect(page.getByRole("heading", { name: "Finding your repositories" })).toBeVisible();
  await expect(page.locator("[data-empty]")).toHaveCount(0);
  await serve(page, NEEDS_STATES["one-ask"]!);
  // The page asks again by itself, sooner than it does once all is found.
  await expect(page.locator("[data-ask]")).toHaveCount(1, { timeout: 10_000 });
});

test("a host that cannot say is never shown as nothing waiting", async ({ page }) => {
  await serve(page, NEEDS_STATES.overview!);
  const down = (route: { fulfill: (answer: { status: number; json: unknown }) => Promise<void> }) => route.fulfill({ status: 503, json: { error: "down" } });
  await page.route("**/api/v2/home", down);
  await page.goto("/");
  await settled(page, false);
  await expect(page.getByRole("alert")).toContainText("Not known right now");
  await expect(page.locator("[data-empty]")).toHaveCount(0);
  await stills(page, "needs/unread");
  // Back up, the page fills by itself; down again, it keeps what it knew and says Offline.
  await page.unroute("**/api/v2/home", down);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.locator("[data-ask]")).toHaveCount(7);
  await page.route("**/api/v2/home", down);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.locator(".bp-live")).toHaveText("Offline");
  await expect(page.locator("[data-ask]")).toHaveCount(7);
});
