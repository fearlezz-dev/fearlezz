// What needs you (`/` for a signed in person): the overview's columns of asks, where each card
// leads, asks that come and go while it is open, nothing to do, and a host that cannot say.
// Stills are `needs/<state>/<theme>`; the project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import { cutOff } from "./fit";
import { serve, settled, show } from "./host";
import { HOME_STATES, NEEDS_STATES, REPOSITORY } from "./states";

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

test("a merge leads to GitHub in a tab of its own, with its proof one click away", async ({ page, context }) => {
  await context.route("https://github.com/**", (route) => route.fulfill({ contentType: "text/html", body: "<!doctype html><title>GitHub</title>" }));
  await show(page, "/", NEEDS_STATES.overview!);
  const opened = page.waitForEvent("popup");
  await page.keyboard.press("Enter");
  expect((await opened).url()).toBe(`https://github.com/${REPOSITORY}/pull/137`);
  await card(page, "merge", 137).getByRole("link", { name: "Its proof" }).click();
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

test("the repositories page finds a person's repositories without a reload", async ({ page }) => {
  await show(page, "/repositories", NEEDS_STATES.finding!);
  await expect(page.locator("[data-unsure]")).toContainText("still finding your repositories");
  await expect(page.locator("[data-nothing-waits]")).toHaveCount(0);
  await serve(page, HOME_STATES.calm!);
  await expect(page.locator("[data-nothing-waits]")).toBeVisible({ timeout: 10_000 });
  await expect(page.locator("[data-unsure]")).toHaveCount(0);
});

test("the repositories page never says all is done when GitHub did not answer", async ({ page }) => {
  await show(page, "/repositories", HOME_STATES.unsure!);
  await expect(page.locator("[data-unsure]")).toContainText("GitHub did not answer about 1 repository");
  await expect(page.locator("[data-nothing-waits]")).toHaveCount(0);
  await expect(page.getByText("No repository has sent a proof yet")).toHaveCount(0);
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
