// Your settings (`/settings`), reached from your name in the band: where you are signed in, with
// Sign out per CLI and everywhere else; the shares you made, to take back; notifications and
// quiet time, shown and marked as coming later. Stills are `settings/<state>/<theme>`; the
// project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import { show } from "./host";
import { REPOSITORY_PATH, REPOSITORY_STATES, SETTINGS_STATES, WORK, WORK_PATH } from "./states";

const THEMES = ["light", "dark"] as const;

async function stills(page: Page, screen: string) {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`], { fullPage: true });
  }
}

test("your name in the band opens your settings", async ({ page }) => {
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES.works!, ...SETTINGS_STATES.full! });
  const me = page.locator("[data-me]");
  await expect(me).toHaveText("mara");
  if (await me.isVisible()) {
    await me.click();
    await expect(page).toHaveURL((url) => url.pathname === "/settings");
    await expect(page.getByRole("heading", { name: "Your settings" })).toBeVisible();
  }
});

test("each CLI says when it was used and when it ends, and signs out alone", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.full!);
  await expect(page.getByText("this one")).toBeVisible();
  await expect(page.getByText("ends after 8h")).toBeVisible();
  // Two CLIs tell apart by which Fearlezz signed in, and when.
  await expect(page.locator("[data-cli='4']")).toContainText("fearlezz 0.9.1");
  await expect(page.locator("[data-cli='4']")).toContainText("signed in 12 days ago · used 3h ago");
  await expect(page.locator("[data-cli='2']")).toContainText("fearlezz 0.8.4");
  await expect(page.locator("[data-cli='2']")).toContainText("signed in 61 days ago · quiet 26 days, ends in 4 days");
  const ended = page.waitForRequest((r) => r.url().endsWith("/api/v2/settings/sign-out"));
  await page.locator("[data-cli='2']").getByRole("button", { name: "Sign out" }).click();
  expect((await ended).postDataJSON()).toEqual({ cli: 2 });
  const elsewhere = page.waitForRequest((r) => r.url().endsWith("/api/v2/settings/sign-out"));
  await page.getByRole("button", { name: "Sign out everywhere else" }).click();
  expect((await elsewhere).postDataJSON()).toEqual({ others: true });
});

test("a share says how often it was opened, and Revoke takes it back", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.full!);
  const shares = page.locator("#shares");
  await expect(shares).toContainText("opened 7 times, last 1h ago");
  await expect(shares).toContainText("not opened yet");
  const revoked = page.waitForRequest((r) => r.url().endsWith("/api/v2/shares/a1/revoke"));
  await shares.locator("[data-share='a1']").getByRole("button", { name: "Revoke" }).click();
  await revoked;
});

test("a share of a repository its maker can no longer see names nothing of it, and still revokes", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.full!);
  const hidden = page.locator("[data-share='c3']");
  await expect(hidden).toHaveAttribute("data-hidden", "");
  await expect(hidden).toContainText("repository you can no longer see");
  await expect(hidden.locator("a")).toHaveCount(0);
  const revoked = page.waitForRequest((r) => r.url().endsWith("/api/v2/shares/c3/revoke"));
  await hidden.getByRole("button", { name: "Revoke" }).click();
  await revoked;
});

test("notifications and quiet time are shown, marked as coming later, and cannot be changed", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.full!);
  await expect(page.getByText("comes later")).toHaveCount(2);
  for (const box of await page.locator(".st-notify input, .st-quiet input").all()) await expect(box).toBeDisabled();
});

test("nothing signed in elsewhere and no shares each say what fills them", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.empty!);
  await expect(page.getByText("No CLI signed in. Run fearlezz setup login so your agent reads your notes on its pictures.")).toBeVisible();
  await expect(page.getByText(/No shares yet\. Press S on a work page/)).toBeVisible();
});

test("S on a work page opens sharing, as the settings page says", async ({ page }) => {
  await show(page, WORK_PATH, WORK.proved!.world);
  await page.keyboard.press("s");
  await expect(page.locator("[data-share]")).toHaveAttribute("aria-expanded", "true");
});

test("the palette finds every setting, and says why the ones that come later do not run", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.full!);
  await page.keyboard.press("/");
  await page.keyboard.type("/qu");
  const options = page.getByRole("option", { name: /^\/quiet/ });
  await expect(options).toHaveCount(3);
  await expect(options.first()).toContainText("comes later");
  await expect(options.first()).toHaveAttribute("aria-disabled", "true");
  await stills(page, "settings/palette-quiet");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Jump or run" })).toBeVisible();
});

for (const [name, world] of Object.entries(SETTINGS_STATES)) {
  test(`settings page: ${name}`, async ({ page }) => {
    await show(page, "/settings", world);
    await stills(page, `settings/${name}`);
  });
}
