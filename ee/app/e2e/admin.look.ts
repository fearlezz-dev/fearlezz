// Section 6 of a repository's page, Admin: what the automation could not settle by itself.
// Stuck work with Check again (R), a weaker proof to accept (A, admins only), what GitHub is owed
// with Send now, and who may review, each block designed when it is empty; one all clear strip
// when nothing waits. Stills are `admin/<state>/<theme>`, taken after key 6; the project is the
// viewport.

import { type Page, expect, test } from "@playwright/test";
import { show } from "./host";
import { ADMIN_FULL, ADMIN_STATES, REPOSITORY_PATH } from "./states";

const THEMES = ["light", "dark"] as const;

async function stills(page: Page, screen: string) {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

const section = (page: Page) => page.locator('[data-section="admin"]');

test("stuck work leads, each row says why, and R checks the first one again", async ({ page }) => {
  await show(page, REPOSITORY_PATH, ADMIN_STATES.full!);
  await page.keyboard.press("6");
  const admin = section(page);
  await expect(admin.getByText("2 stuck")).toBeVisible();
  await expect(admin.getByText("pull 142 · feat: notes on a moment of a film")).toBeVisible();
  await expect(admin.getByText("Review still says CI is proving · the proof job ended 41m ago · nothing heard since")).toBeVisible();
  // One filled Check again, on the first row, which R presses; the others are outlined.
  await expect(admin.locator("[data-check-again]")).toHaveCount(1);
  await expect(admin.getByRole("button", { name: /Check again/ })).toHaveCount(2);
  const asked = page.waitForRequest((r) => r.url().endsWith("/api/v2/check") && r.method() === "POST");
  await page.keyboard.press("r");
  expect((await asked).postDataJSON()).toEqual({ repository: "seamlezz/fearlezz", branch: "feat/notes-on-films" });
});

test("a weaker proof shows its TOML before and after, and only an admin may accept it", async ({ page }) => {
  await show(page, REPOSITORY_PATH, ADMIN_STATES.full!);
  const admin = section(page);
  await expect(admin.getByText("weaker", { exact: true })).toBeVisible();
  await expect(admin.getByText("runs another command, no longer runs on macos", { exact: true })).toBeVisible();
  await expect(admin.locator("[data-admin-accept]")).toBeEnabled();
  await expect(admin.getByText('run = "cargo test --workspace"')).toBeVisible();
  await expect(admin.getByText('run = "cargo test -p fearlezz"')).toBeVisible();
});

test("a weaker proof no run may be accepted for says why, and A asks nothing", async ({ page }) => {
  const weaker = ADMIN_FULL.weaker.map(({ run: _, ...w }) => w);
  await show(page, REPOSITORY_PATH, { ...ADMIN_STATES.full!, admin: { ...ADMIN_FULL, weaker } });
  await page.keyboard.press("6");
  const admin = section(page);
  await expect(admin.locator("[data-admin-accept]")).toBeDisabled();
  await expect(admin.locator("[data-accept-none]")).toContainText("No CI run can be accepted now");
  // Checking the work again is enough for a review from before it named a run, so that comes first.
  await expect(admin.locator("[data-accept-none]")).toContainText(/run \/check all again in Admin.*a minute.* Push again only when this stays/);
  await expect(admin.locator("[data-admin-accept] kbd")).toHaveCount(0);
  await page.keyboard.press("a");
  await expect(admin.locator("[data-accept-confirm]")).toHaveCount(0);
  // The palette lists the command and says why it does not run.
  await page.keyboard.press("/");
  await page.keyboard.type("accept");
  const command = page.getByRole("option", { name: "/accept 137" });
  await expect(command).toHaveAttribute("aria-disabled", "true");
  await expect(command).toContainText("no CI run can be accepted now");
});

test("a record GitHub refused is not said to be tried again", async ({ page }) => {
  const owed = { check_runs: 0, comments: 0, tried_at: null, error: null, next_at: null, blocked: [{ kind: "comment", pull: 137, why: "GitHub answered 403" }] };
  await show(page, REPOSITORY_PATH, { ...ADMIN_STATES.full!, admin: { ...ADMIN_FULL, owed } });
  await page.keyboard.press("6");
  await expect(section(page).locator("[data-owed]")).toContainText("GitHub answered 403");
  await expect(section(page).locator("[data-owed]")).not.toContainText("Fearlezz tries");
});

test("A asks to confirm in place, the TOML still shown; Esc takes it back and Enter on Accept accepts", async ({ page }) => {
  await show(page, REPOSITORY_PATH, ADMIN_STATES.full!);
  await page.keyboard.press("6");
  const admin = section(page);
  let accepted = 0;
  page.on("request", (r) => {
    if (r.url().endsWith("/accept")) accepted += 1;
  });
  // A, the button and /accept each only ask.
  await page.keyboard.press("a");
  const confirm = admin.locator("[data-accept-confirm]");
  await expect(confirm).toContainText(`Accept 1 weaker part of ${ADMIN_FULL.weaker[0]!.head.slice(0, 7)}? Its proof job runs again.`);
  await expect(admin.getByText('run = "cargo test -p fearlezz"')).toBeVisible();
  await stills(page, "admin/accept-confirm");
  await page.keyboard.press("Escape");
  await expect(confirm).toHaveCount(0);
  await expect(page).toHaveURL((url) => url.pathname === REPOSITORY_PATH);
  await admin.locator("[data-admin-accept]").click();
  await expect(confirm).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("/");
  await page.keyboard.type("accept 137");
  await page.keyboard.press("Enter");
  await expect(confirm).toBeVisible();
  expect(accepted).toBe(0);
  const asked = page.waitForRequest((r) => r.url().endsWith("/api/v2/runs/r7/accept"));
  await confirm.locator("[data-accept-yes]").press("Enter");
  await asked;
});

test("what GitHub is owed says when it tries next, and Send now tries at once", async ({ page }) => {
  await show(page, REPOSITORY_PATH, ADMIN_STATES.full!);
  const owed = section(page).locator("[data-owed]");
  await expect(owed).toContainText("2 check runs, 1 comment");
  await expect(owed).toContainText("last try 3m ago: GitHub answered 502");
  await expect(owed).toContainText("next try in 2m, by itself");
  const sent = page.waitForRequest((r) => r.url().endsWith("/api/v2/owed/send"));
  await owed.locator("[data-send-now]").click();
  expect((await sent).postDataJSON()).toEqual({ repository: "seamlezz/fearlezz" });
});

test("a person who may only look sees every tool dashed with why", async ({ page }) => {
  await show(page, REPOSITORY_PATH, ADMIN_STATES["read-only"]!);
  const admin = section(page);
  for (const button of await admin.getByRole("button", { name: /Check again/ }).all()) await expect(button).toBeDisabled();
  await expect(admin.locator("[data-send-now]")).toBeDisabled();
  await expect(admin.getByText("Needs write access on GitHub.").first()).toBeVisible();
  // R leaves the page alone: there is nothing it may press.
  await page.evaluate(() => document.addEventListener("keydown", (e) => (document.body.dataset.taken = String(e.defaultPrevented))));
  await page.keyboard.press("r");
  await expect(page.locator("body")).toHaveAttribute("data-taken", "false");
  // The palette lists the command and says why it does not run.
  await page.keyboard.press("/");
  await page.keyboard.type("check again 142");
  await expect(page.getByRole("option", { name: /check again 142/ })).toContainText("Needs write access on GitHub.");
});

test("nothing waiting is one all clear strip with Check all again", async ({ page }) => {
  await show(page, REPOSITORY_PATH, ADMIN_STATES["all-clear"]!);
  const admin = section(page);
  await expect(admin.getByText("all clear")).toBeVisible();
  await expect(admin.getByText("Nothing stuck, nothing owed, nothing to accept")).toBeVisible();
  await expect(admin).toContainText("Last looked 3m ago, at 14 open works.");
  const asked = page.waitForRequest((r) => r.url().endsWith("/api/v2/check"));
  await admin.getByRole("button", { name: /Check all again/ }).click();
  expect((await asked).postDataJSON()).toEqual({ repository: "seamlezz/fearlezz" });
});

for (const [name, world] of Object.entries(ADMIN_STATES)) {
  test(`admin section: ${name}`, async ({ page }) => {
    await show(page, REPOSITORY_PATH, world);
    await page.keyboard.press("6");
    await stills(page, `admin/${name}`);
  });
}
