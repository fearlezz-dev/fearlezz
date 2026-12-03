// The shell every redrawn page sits in: one palette after `/` that jumps and runs commands, a
// page that never scrolls but for its sidebar, a sidebar that keeps its current item in view,
// and Esc back to the overview. Stills are `shell/<state>/<theme>`; the project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import { NOW, serve, settled, show } from "./host";
import { BOARD_ARRIVAL, BOARD_MANY, BOARD_STATES, HOME_STATES, REPOSITORY, WORK, WORK_PATH } from "./states";

/** The board with a person signed in, so the palette also offers their works and repositories. */
const BOARD = { ...BOARD_STATES.mixed!, ...HOME_STATES.waits! };

const palette = (page: Page) => page.getByRole("dialog", { name: "Jump or run" });

/** Waits until every pencil layer has drawn at its final size. */
async function drawn(page: Page) {
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
}

/** Where the current item sits in its sidebar: its edges against the sidebar's, and how far the
 * sidebar has scrolled. */
async function placed(page: Page) {
  return page.evaluate(() => {
    const side = document.querySelector<HTMLElement>("[data-sidebar]")!;
    const item = side.querySelector<HTMLElement>("[data-current]")!;
    const s = side.getBoundingClientRect();
    const i = item.getBoundingClientRect();
    return { inView: i.top >= s.top - 1 && i.bottom <= s.bottom + 1, scrolled: side.scrollTop, item: item.dataset.session };
  });
}

test("/ opens one palette that jumps to a repository", async ({ page }) => {
  await show(page, "/board", BOARD);
  await page.keyboard.press("/");
  await expect(palette(page)).toBeVisible();
  await expect(palette(page).getByRole("combobox")).toBeFocused();
  // Pages, works and repositories, in one list.
  for (const name of ["Overview", "Board", "feat/profile-save", "seamlezz/infra"]) {
    await expect(palette(page).getByRole("option", { name })).toBeVisible();
  }
  await page.keyboard.type("infra");
  await expect(palette(page).getByRole("option")).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === "/seamlezz/infra");
});

test("the palette jumps to a work, moving with the arrows", async ({ page }) => {
  await show(page, "/board", BOARD);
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
  await show(page, "/board", BOARD);
  await page.keyboard.press("/");
  await page.keyboard.type("copy link");
  await page.keyboard.press("Enter");
  await expect(palette(page)).toBeHidden();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toMatch(/\/board$/);
  await expect(page).toHaveURL((url) => url.pathname === "/board");
});

test("Esc closes the palette and stays on the page", async ({ page }) => {
  await show(page, "/board", BOARD);
  await page.keyboard.press("/");
  await expect(palette(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(palette(page)).toBeHidden();
  await expect(page).toHaveURL((url) => url.pathname === "/board");
});

test("the palette opens on pages that do not sit in the shell yet", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("/");
  await expect(palette(page)).toBeVisible();
  await page.keyboard.type("board");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === "/board");
});

test("Esc returns to the overview", async ({ page }) => {
  await show(page, "/board", BOARD);
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === "/");
});

test("Esc first closes what the work page opened, then returns to the overview", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("?");
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === WORK_PATH);
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === "/");
});

test("the page never scrolls; only the sidebar does", async ({ page }) => {
  await show(page, "/board", BOARD_MANY);
  const sizes = () =>
    page.evaluate(() => {
      const side = document.querySelector<HTMLElement>("[data-sidebar]")!;
      return { page: document.documentElement.scrollHeight - window.innerHeight, scrolled: window.scrollY, side: side.scrollHeight - side.clientHeight };
    });
  const before = await sizes();
  expect(before.page).toBeLessThanOrEqual(0);
  expect(before.side).toBeGreaterThan(0);
  await page.mouse.move(40, 40);
  await page.mouse.wheel(0, 2000);
  await page.keyboard.press("End");
  expect((await sizes()).scrolled).toBe(0);
});

test("a sidebar keeps its current item in view as it moves", async ({ page }) => {
  await show(page, "/board", BOARD_MANY);
  expect(await placed(page)).toEqual({ inView: true, scrolled: 0, item: "many-2" });
  for (let i = 0; i < 23; i++) await page.keyboard.press(i % 2 ? "j" : "ArrowDown");
  const bottom = await placed(page);
  expect(bottom.item).toBe("many-23");
  expect(bottom.inView).toBe(true);
  expect(bottom.scrolled).toBeGreaterThan(0);
  for (let i = 0; i < 23; i++) await page.keyboard.press(i % 2 ? "k" : "ArrowUp");
  expect(await placed(page)).toEqual({ inView: true, scrolled: 0, item: "many-2" });
});

test("Enter opens the current session's work", async ({ page }) => {
  const world = BOARD_STATES.mixed!;
  await serve(page, world);
  await page.goto("/board");
  await settled(page, false);
  // The session waiting longest comes first, and it is on a work.
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === WORK_PATH);
});

test("shell: the palette open", async ({ page }) => {
  await show(page, "/board", BOARD);
  await page.keyboard.press("/");
  await expect(palette(page)).toBeVisible();
  for (const theme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await drawn(page);
    await expect(page).toHaveScreenshot(["shell", "palette", `${theme}.png`]);
  }
});

test("shell: a long sidebar moved to its end", async ({ page }) => {
  await show(page, "/board", BOARD_MANY);
  await page.keyboard.press("End");
  for (const theme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await drawn(page);
    await expect(page).toHaveScreenshot(["shell", "sidebar-end", `${theme}.png`]);
  }
});

test("the current row stays on its session when another joins above it", async ({ page }) => {
  const socket = await serve(page, BOARD_STATES.mixed!);
  await page.goto("/board");
  await settled(page, false);
  await page.keyboard.press("j");
  const before = await placed(page);
  socket.send({ kind: "sessions", now: NOW * 1000, sessions: [BOARD_ARRIVAL] });
  await expect(page.locator('[data-session="arrives"]')).toBeVisible();
  expect((await placed(page)).item).toBe(before.item);
});

test("Esc never leaves words a person has not sent", async ({ page }) => {
  await show(page, WORK_PATH, WORK["waits-for-you"]!.world);
  await page.keyboard.press("n");
  await page.locator("[data-compose] textarea").fill("The button is cut off");
  await page.locator("body").click({ position: { x: 2, y: 2 } });
  await page.keyboard.press("Escape");
  await expect(page).toHaveURL((url) => url.pathname === WORK_PATH);
});

test("the palette keeps its keys after a click inside it", async ({ page }) => {
  await show(page, "/board", BOARD);
  await page.keyboard.press("/");
  await page.keyboard.type("zzz");
  await palette(page).getByText("Nothing matches").click();
  await page.keyboard.press("Escape");
  await expect(palette(page)).toBeHidden();
});
