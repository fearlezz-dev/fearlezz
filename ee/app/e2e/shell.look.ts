// The shell every redrawn page sits in: one palette after `/` that jumps and runs commands, a
// page of which only the main region scrolls, how many asks wait beside the overview's name, and
// Esc back to the overview. Stills are `shell/<state>/<theme>`; the project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import { serve, settled, show } from "./host";
import { NEEDS_STATES, REPOSITORY, SETTINGS_STATES, WORK, WORK_PATH } from "./states";

/** The settings of a person signed in, so the palette also offers their works and repositories. */
const SETTINGS = SETTINGS_STATES.full!;

const palette = (page: Page) => page.getByRole("dialog", { name: "Jump or run" });

/** Waits until every pencil layer has drawn at its final size. */
async function drawn(page: Page) {
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
}

test("/ opens one palette that jumps to a repository", async ({ page }) => {
  await show(page, "/settings", SETTINGS);
  await page.keyboard.press("/");
  await expect(palette(page)).toBeVisible();
  await expect(palette(page).getByRole("combobox")).toBeFocused();
  // Pages, works and repositories, in one list.
  for (const name of ["Needs you", "Repositories", "feat/profile-save", "seamlezz/infra"]) {
    await expect(palette(page).getByRole("option", { name })).toBeVisible();
  }
  await page.keyboard.type("infra");
  await expect(palette(page).getByRole("option")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === "/seamlezz/infra");
});

test("the palette jumps to a work, moving with the arrows", async ({ page }) => {
  await show(page, "/settings", SETTINGS);
  await page.keyboard.press("/");
  await page.keyboard.type("save profile");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowUp");
  await expect(palette(page).getByRole("option", { selected: true })).toHaveText(/feat\/profile-save/);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === `/${REPOSITORY}/pull/1`);
});

test("the palette runs a command and closes", async ({ page, context }) => {
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await show(page, "/settings", SETTINGS);
  await page.keyboard.press("/");
  await page.keyboard.type("copy link");
  await page.keyboard.press("Enter");
  await expect(palette(page)).toBeHidden();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toMatch(/\/settings$/);
  await expect(page).toHaveURL((url) => url.pathname === "/settings");
});

test("Esc closes the palette and stays on the page", async ({ page }) => {
  await show(page, "/settings", SETTINGS);
  await page.keyboard.press("/");
  await expect(palette(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(palette(page)).toBeHidden();
  await expect(page).toHaveURL((url) => url.pathname === "/settings");
});

test("the palette opens on pages that do not sit in the shell yet", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("/");
  await expect(palette(page)).toBeVisible();
  await page.keyboard.type("repositories");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === "/repositories");
});

test("Esc returns to the overview", async ({ page }) => {
  await show(page, "/settings", SETTINGS);
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === "/");
});

test("Esc first closes what the work page opened, then returns to the overview", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  // What the work page opens is its review, over it.
  await page.keyboard.press("r");
  await expect(page.locator("[data-review]")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
  await expect(page).toHaveURL((url) => url.pathname === WORK_PATH && url.hash === "");
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === "/");
});

test("the page never scrolls; only its main region does", async ({ page }) => {
  await show(page, "/", NEEDS_STATES.many!);
  const sizes = () =>
    page.evaluate(() => {
      const main = document.querySelector<HTMLElement>(".bp-shell-content")!;
      return { page: document.documentElement.scrollHeight - window.innerHeight, scrolled: window.scrollY, main: main.scrollHeight - main.clientHeight };
    });
  const before = await sizes();
  expect(before.page).toBeLessThanOrEqual(0);
  expect(before.main).toBeGreaterThan(0);
  await page.mouse.move(40, 40);
  await page.mouse.wheel(0, 2000);
  await page.keyboard.press("End");
  expect((await sizes()).scrolled).toBe(0);
});

test("every page says how many asks wait, beside the overview's name", async ({ page, isMobile }) => {
  await show(page, "/settings", SETTINGS);
  const place = page.locator(isMobile ? ".bp-tab[href='/']" : ".bp-menu-item[href='/']");
  await expect(place).toHaveAttribute("aria-label", "Needs you, 2 asks");
  await expect(place.locator("[data-asks]")).toHaveText("2");
});

test("shell: the palette open", async ({ page }) => {
  await show(page, "/settings", SETTINGS);
  await page.keyboard.press("/");
  await expect(palette(page)).toBeVisible();
  for (const theme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await drawn(page);
    await expect(page).toHaveScreenshot(["shell", "palette", `${theme}.png`]);
  }
});

test("Esc never leaves words a person has not sent", async ({ page }) => {
  await show(page, `${WORK_PATH}#review`, WORK["waits-for-you"]!.world);
  await page.keyboard.press("n");
  await page.locator("[data-compose] textarea").fill("The button is cut off");
  await page.locator("body").click({ position: { x: 2, y: 2 } });
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === WORK_PATH);
  await expect(page.locator("[data-compose] textarea")).toHaveValue("The button is cut off");
});

test("the palette keeps its keys after a click inside it", async ({ page }) => {
  await show(page, "/settings", SETTINGS);
  await page.keyboard.press("/");
  await page.keyboard.type("zzz");
  await palette(page).getByText("Nothing matches").click();
  await page.keyboard.press("Escape");
  await expect(palette(page)).toBeHidden();
});

test("on a phone the palette is a sheet from the bottom that Close closes", async ({ page, isMobile }) => {
  test.skip(!isMobile, "only a phone shows the sheet");
  await show(page, "/settings", SETTINGS);
  await page.locator("[data-jump]").click();
  const sheet = await palette(page).boundingBox();
  const window = page.viewportSize()!;
  expect(Math.round(sheet!.y + sheet!.height)).toBe(window.height);
  expect(sheet!.width).toBe(window.width);
  await palette(page).locator("[data-close]").click();
  await expect(palette(page)).toBeHidden();
});

test("on a phone a swipe down closes the palette, and a short one puts it back", async ({ page, isMobile }) => {
  test.skip(!isMobile, "only a phone shows the sheet");
  await show(page, "/settings", SETTINGS);
  await page.locator("[data-jump]").click();
  const handle = (await palette(page).locator(".bp-palette-grab").boundingBox())!;
  const swipe = async (by: number) => {
    await page.mouse.move(handle.x + 40, handle.y + 8);
    await page.mouse.down();
    await page.mouse.move(handle.x + 40, handle.y + 8 + by, { steps: 6 });
    await page.mouse.up();
  };
  await swipe(30);
  await expect(palette(page)).toBeVisible();
  await expect(palette(page)).not.toHaveAttribute("style", /translateY/);
  await swipe(200);
  await expect(palette(page)).toBeHidden();
});

test("the phone sheet closes with an X that says Close to a screen reader", async ({ page, isMobile }) => {
  test.skip(!isMobile, "only a phone shows the sheet");
  await show(page, "/settings", SETTINGS);
  await page.locator("[data-jump]").click();
  const close = palette(page).getByRole("button", { name: "Close" });
  await expect(close.locator('[data-icon="cross"]')).toBeVisible();
  await close.click();
  await expect(palette(page)).toBeHidden();
});

test("the phone sheet's X is big enough for a thumb", async ({ page, isMobile }) => {
  test.skip(!isMobile, "only a phone shows the sheet");
  await show(page, "/settings", SETTINGS);
  await page.locator("[data-jump]").click();
  const size = (await palette(page).getByRole("button", { name: "Close" }).boundingBox())!;
  expect(size.width).toBeGreaterThanOrEqual(44);
  expect(size.height).toBeGreaterThanOrEqual(44);
});

test("Jump leads to the settings by touch and by key, on a phone too", async ({ page }) => {
  await show(page, "/repositories", SETTINGS);
  await page.keyboard.press("/");
  await page.keyboard.type("sett");
  await expect(palette(page).getByRole("option")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === "/settings");
  // Nothing typed, it is among the first lines, so a phone shows it without scrolling.
  await page.locator("[data-jump]").click();
  const settings = palette(page).getByRole("option", { name: /^Settings/ });
  await expect(settings).toBeInViewport({ ratio: 1 });
  await settings.click();
  await expect(page).toHaveURL((url) => url.pathname === "/settings");
});

test("signed out, Jump offers a sign in that leads back here", async ({ page }) => {
  await serve(page, { ...SETTINGS, home: "signed-out" });
  await page.route((url) => url.pathname === "/login", (route) => route.fulfill({ contentType: "text/html", body: "<!doctype html><title>GitHub</title>" }));
  await page.goto("/settings");
  await settled(page, false);
  await page.keyboard.press("/");
  await page.keyboard.type("sign in");
  await expect(palette(page).getByRole("option").first()).toHaveText(/^Sign in/);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === "/login" && url.searchParams.get("next") === "/settings");
});

test("when the host cannot say who is signed in, Jump says so and Try again fills it", async ({ page }) => {
  await serve(page, SETTINGS);
  let down = true;
  await page.route((url) => url.pathname === "/api/v2/home", (route) => (down ? route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }) : route.fallback()));
  await page.goto("/settings");
  await settled(page, false);
  await page.keyboard.press("/");
  const again = palette(page).getByRole("option", { name: /^Try again/ });
  await expect(again).toContainText("your works and repositories could not be loaded");
  // Nobody is told to sign in who may be signed in already.
  await expect(palette(page).getByText("Sign in first.")).toHaveCount(0);
  // One that fails again says so, and stays the current line.
  while ((await again.getAttribute("aria-selected")) !== "true") await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(palette(page).getByRole("status")).toHaveText("Still not loaded. Try again in a moment.");
  await expect(again).toHaveAttribute("aria-selected", "true");
  down = false;
  await page.keyboard.type("try");
  await page.keyboard.press("Enter");
  await expect(palette(page)).toBeVisible();
  await page.getByRole("combobox").fill("");
  await expect(palette(page).getByRole("option", { name: "feat/profile-save" })).toBeVisible();
  await expect(again).toHaveCount(0);
});

test("signing out everywhere else from Jump says when it did not happen", async ({ page }) => {
  await serve(page, SETTINGS);
  await page.route((url) => url.pathname === "/api/v2/settings/sign-out", (route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }));
  await page.goto("/settings");
  await settled(page, false);
  await page.keyboard.press("/");
  await page.keyboard.type("everywhere");
  await page.keyboard.press("Enter");
  await expect(palette(page).getByRole("status")).toHaveText("Not signed out elsewhere: the proof host failed; try again.");
});

test("signing out everywhere else from Jump once the sign in ended leads to signing in again", async ({ page }) => {
  await serve(page, SETTINGS);
  await page.route((url) => url.pathname === "/api/v2/settings/sign-out", (route) => route.fulfill({ status: 401, json: { error: "sign in to sign out" } }));
  await page.goto("/settings");
  await settled(page, false);
  await page.keyboard.press("/");
  await page.keyboard.type("everywhere");
  await page.keyboard.press("Enter");
  await expect(palette(page).getByRole("status")).toHaveText("Not signed out elsewhere: sign in to sign out.");
  await page.getByRole("combobox").fill("sign in");
  await expect(palette(page).getByRole("option").first()).toHaveText(/^Sign in/);
});

test("signing out everywhere else from Jump whose answer got lost claims neither", async ({ page }) => {
  await serve(page, SETTINGS);
  await page.route((url) => url.pathname === "/api/v2/settings/sign-out", (route) => route.abort());
  await page.goto("/settings");
  await settled(page, false);
  await page.keyboard.press("/");
  await page.keyboard.type("everywhere");
  await page.keyboard.press("Enter");
  await expect(palette(page).getByRole("status")).toHaveText("Not known whether it signed out elsewhere: the host could not be reached; try again.");
});

test("Jump opened again asks once more who is signed in when the host could not say", async ({ page }) => {
  await serve(page, SETTINGS);
  let down = true;
  await page.route((url) => url.pathname === "/api/v2/home", (route) => (down ? route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }) : route.fallback()));
  await page.goto("/settings");
  await settled(page, false);
  const asked = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/v2/home");
  await page.keyboard.press("/");
  await (await asked).finished();
  await expect(palette(page).getByRole("option", { name: /^Try again/ })).toBeVisible();
  await page.keyboard.press("Escape");
  down = false;
  await page.keyboard.press("/");
  await expect(palette(page).getByRole("option", { name: "feat/profile-save" })).toBeVisible();
  await expect(palette(page).getByRole("option", { name: /^Try again/ })).toHaveCount(0);
});
