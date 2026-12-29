// A repository's page in the shell: six sections drawn from what the host stores (open work
// from the listing, time, health and checks from the stored health, releases, admin), keys 1 to 6 that
// jump to them, and a page that never scrolls but for its one region. Stills are
// `repository/<state>/<theme>`, and `repository/<state>/<section>/<theme>` after a jump; the
// project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import type { Listed, Listing } from "../src/proof";
import { serve, settled, show } from "./host";
import { ADMIN_STATES, REPOSITORY_PATH, REPOSITORY_STATES, WRITER } from "./states";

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
  // 5: the published releases, newest first, each leading to its page on GitHub.
  const releases = page.locator('[data-section="releases"]');
  expect(await releases.locator("[data-release]").evaluateAll((r) => r.map((e) => (e as HTMLElement).dataset.release))).toEqual(["v1.5.0-rc.1", "v1.4.0", "v1.3.2"]);
  await expect(releases.locator('[data-release="v1.4.0"] a')).toHaveAttribute("href", "https://github.com/seamlezz/fearlezz/releases/tag/v1.4.0");
  // Its tag is said once when it has no name of its own.
  await expect(releases.locator('[data-release="v1.3.2"] a')).toHaveText("v1.3.2");
  await expect(releases.locator(".bp-mark")).toHaveText(["pre-release"]);
  await expect(releases.locator("[data-all-releases]")).toHaveCount(0);
});

/** The steps the top of the page gives, by their kind. */
const steps = (page: Page) => page.locator("[data-guide] [data-step]").evaluateAll((s) => s.map((e) => (e as HTMLElement).dataset.step));

test("the top says what needs action, and leads there", async ({ page }) => {
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES.attention! });
  expect(await steps(page)).toEqual(["branch", "change", "more", "admin"]);
  const guide = page.locator("[data-guide]");
  await expect(guide.locator('[data-step="branch"] a')).toHaveAttribute("href", `${REPOSITORY_PATH}/tree/main`);
  await expect(guide.locator('[data-step="change"]')).toContainText("5 pictures to look at");
  await expect(guide.locator('[data-step="change"] a')).toHaveAttribute("href", `${REPOSITORY_PATH}/pull/1`);
  // A link says where it leads by itself, not only "See why".
  await expect(guide.getByRole("link", { name: "See why: main" })).toBeVisible();
  // By keyboard: what is on this page is jumped to, and has the focus.
  await guide.locator('[data-step="more"] a').focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("#section-work")).toBeFocused();
  await guide.locator('[data-step="admin"] a').focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("#section-admin")).toBeFocused();
  expect(new URL(page.url()).pathname).toBe(REPOSITORY_PATH);
});

test("the top follows the page as work changes", async ({ page }) => {
  const world = REPOSITORY_STATES["no-open"]!;
  const socket = await serve(page, world);
  await page.goto(REPOSITORY_PATH);
  const guide = page.locator("[data-guide]");
  await expect(guide).toContainText("No change needs action.");
  const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
  const main = listing.works[0]!;
  socket.send({ kind: "work", ...main, seq: main.seq + 1, standing: "failed", word: "failed" });
  await expect(guide.locator('[data-step="branch"]')).toContainText("failed");
  await expect(guide).not.toContainText("No change needs action.");
});

test("a step keeps the keyboard while other work changes", async ({ page }) => {
  const world = REPOSITORY_STATES.attention!;
  const socket = await serve(page, world);
  await page.goto(REPOSITORY_PATH);
  const step = page.locator('[data-guide] [data-step="change"]');
  await step.locator("a").focus();
  const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
  // Another change passes: one less to act on, and the step in hand is still in hand.
  const other = listing.works[2]!;
  socket.send({ kind: "work", ...other, seq: other.seq + 1, standing: "passed", word: "passed" });
  await expect(page.locator('[data-guide] [data-step="more"]')).toContainText("1 more change needs action");
  await expect(step.locator("a")).toBeFocused();
  // And it still says what the change asks now.
  const first = listing.works[1]!;
  socket.send({ kind: "work", ...first, seq: first.seq + 1, waits: ["2 pictures to look at"] });
  await expect(step).toContainText("2 pictures to look at");
  await expect(step.locator("a")).toBeFocused();
});

test("the top never says all is well while Admin is not known", async ({ page }) => {
  const guide = page.locator("[data-guide]");
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES["no-open"]!, admin: ADMIN_STATES["all-clear"]!.admin! });
  await expect(guide.locator("p")).toHaveText("No change needs action.");
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES["no-open"]!);
  await expect(guide.locator("p")).toHaveText("No change needs action. Sign in to see what waits in Admin.");
  // It fails, then answers once it is asked again.
  await page.route("**/api/v2/admin/**", (route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }));
  await page.goto(REPOSITORY_PATH);
  await expect(guide.locator("p")).toHaveText("No change needs action. What waits in Admin could not be loaded.");
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  await page.route("**/api/v2/admin/**", async (route) => {
    await held;
    await route.fulfill({ json: ADMIN_STATES.full!.admin! });
  });
  await page.locator('[data-section="admin"] [data-retry]').click();
  await expect(guide.locator("p")).toHaveText("No change needs action. Admin is still loading.");
  answer();
  await expect(guide.locator('[data-step="admin"]')).toContainText("2 reviews are stuck");
});

test("Admin asked again after it stopped answering says it is loading, and keeps the keyboard", async ({ page }) => {
  const guide = page.locator("[data-guide]");
  const admin = page.locator('[data-section="admin"]');
  const clear = ADMIN_STATES["all-clear"]!.admin!;
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES["no-open"]!, admin: clear });
  // It answered once; reading it again after a check fails.
  await page.route("**/api/v2/admin/**", (route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }));
  await admin.locator("[data-check-all]").click();
  await expect(guide.locator("p")).toHaveText("No change needs action. What waits in Admin could not be loaded.");
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  await page.route("**/api/v2/admin/**", async (route) => {
    await held;
    await route.fulfill({ json: clear });
  });
  await admin.locator("[data-retry]").focus();
  await page.keyboard.press("Enter");
  await expect(guide.locator("p")).toHaveText("No change needs action. Admin is still loading.");
  await expect(admin).not.toContainText("could not be loaded");
  await expect(page.locator("#section-admin")).toBeFocused();
  answer();
  await expect(guide.locator("p")).toHaveText("No change needs action.");
});

test("the top follows Admin while the page stays open", async ({ page }) => {
  const guide = page.locator("[data-guide]");
  const admin = page.locator('[data-section="admin"]');
  const clear = ADMIN_STATES["all-clear"]!.admin!;
  const full = ADMIN_STATES.full!.admin!;
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES["no-open"]!, admin: clear });
  await expect(guide.locator("p")).toHaveText("No change needs action.");
  // A review gets stuck meanwhile: coming back to the page finds it, with nothing pressed.
  const back = () => page.evaluate(() => window.dispatchEvent(new Event("focus")));
  const told = (json: unknown) => page.route("**/api/v2/admin/**", (route) => route.fulfill({ json }));
  await told(full);
  await back();
  await expect(guide.locator('[data-step="admin"]')).toContainText("2 reviews are stuck");
  // Read again, the rows stay and so does the focus on one.
  const button = admin.locator("[data-stuck-work] button").nth(1);
  await button.focus();
  await told({ ...full, stuck: full.stuck.map((s) => ({ ...s, title: `${s.title}, renamed` })), swept: { ...full.swept, open: 15 } });
  await back();
  await expect(admin.locator("[data-stuck-work]").nth(1)).toContainText("renamed");
  await expect(button).toBeFocused();
  // One read that fails keeps what was there, but the top no longer takes it as known.
  await told(clear);
  await back();
  await expect(guide.locator("p")).toHaveText("No change needs action.");
  await page.route("**/api/v2/admin/**", (route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }));
  await back();
  await expect(guide.locator("p")).toHaveText("No change needs action. What waits in Admin could not be loaded.");
  await expect(admin.locator("[data-check-all]")).toBeVisible();
  await told(clear);
  await back();
  await expect(guide.locator("p")).toHaveText("No change needs action.");
});

test("a default branch whose only run stopped has its step, not a fresh sheet", async ({ page }) => {
  const world = REPOSITORY_STATES["no-open"]!;
  const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
  const main = { ...listing.works[0]!, standing: "cancelled" as const, word: "stopped" };
  await show(page, REPOSITORY_PATH, { ...world, live: { ...listing, works: [main] }, health: REPOSITORY_STATES["no-runs"]!.health! });
  await expect(page.locator('[data-guide] [data-step="branch"]')).toContainText("stopped");
  await expect(page.locator('[data-section="admin"]')).toBeVisible();
});

test("a local run of the default branch says only that, passed or failed, where CI's says how it went", async ({ page }) => {
  const world = REPOSITORY_STATES["no-open"]!;
  const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
  const main = listing.works[0]!;
  const top = page.locator("[data-main]");
  const guide = page.locator("[data-guide]");
  // Without motion each change still takes a moment of transition, which ends with a frame: until
  // then the colour is the one before.
  const color = () =>
    top.locator(".rp-main-word").evaluate(async (e) => {
      await Promise.all(e.getAnimations().map((a) => a.finished));
      return getComputedStyle(e).color;
    });
  const socket = await serve(page, world);
  await page.goto(REPOSITORY_PATH);
  let seq = main.seq;
  const now = (standing: "passed" | "failed", source: NonNullable<typeof main.latest>["source"]) =>
    socket.send({ kind: "work", ...main, seq: ++seq, standing, word: standing, latest: { ...main.latest!, source, failed: standing === "failed" ? 1 : 0 } });
  const ci = main.latest!.source;
  const local = { kind: "local" as const, login: "mara" };

  now("failed", ci);
  await expect(top).toHaveAttribute("data-state", "failed");
  await expect(guide.locator('[data-step="branch"]')).toContainText("failed");
  const pen = await color();
  now("passed", ci);
  await expect(top).toHaveAttribute("data-state", "passed");
  const ok = await color();

  for (const standing of ["passed", "failed"] as const) {
    now(standing, ci);
    await expect(top).toHaveAttribute("data-state", standing);
    now(standing, local);
    await expect(top).toHaveAttribute("data-state", "local");
    await expect(top.locator(".rp-main-word")).toHaveText("local run");
    await expect(top).not.toContainText(/passed|failed/);
    expect([pen, ok]).not.toContain(await color());
    await expect(guide.locator('[data-step="branch"]')).toHaveCount(0);
    await expect(guide).toContainText("No change needs action. The newest run of main is a local one, so whether it passes in CI is not known here.");
  }
  await settled(page, false);
  await stills(page, "repository/local-run");
});

for (const who of ["someone signed out", "someone signed in"]) test(`Open work tells a local run from CI's for ${who}`, async ({ page }) => {
  const world = REPOSITORY_STATES.works!;
  const live = world.live as Extract<Listing, { kind: "snapshot" }>;
  const work = live.works.find((w) => w.latest?.source.kind === "local")!;
  const latest = work.latest!;
  const ci = live.works[0]!.latest!.source;
  const one = (n: number, more: Partial<Listed>): Listed => ({ ...work, path: `${work.path}-${n}`, work: { ...work.work, branch: `${work.work.branch}-${n}` }, ...more });
  const passed = one(1, { standing: "passed", word: "passed" });
  const conflicts = one(2, { standing: "passed", word: "passed", conflict: "main" });
  const proven = one(3, { standing: "passed", word: "passed", latest: { ...latest, source: ci } });
  const failed = one(4, { standing: "failed", word: "failed", latest: { ...latest, failed: 2 } });
  const waits = one(5, { standing: "waits", word: "waits for a person", waits: ["1 open note"], notes: 1 });
  const stopped = one(6, { standing: "cancelled", word: "stopped", latest: { ...latest, state: "cancelled" } });
  const running = one(7, { standing: "running", word: "running", latest: { ...latest, state: "running" } });
  const broken = one(8, { standing: "failed", word: "failed", latest: { ...latest, source: ci, failed: 2 } });
  const both = one(9, { standing: "waits", word: "waits for a person", waits: ["3 pictures to look at", "1 open note"], pictures: 3, notes: 1, conflict: "main" });
  const look = one(10, { standing: "waits", word: "waits for a person", waits: ["1 open note"], notes: 1, latest: { ...latest, source: ci } });
  const far = one(11, { ...both, path: `${work.path}-11`, work: { ...work.work, branch: `${work.work.branch}-11` }, conflict: "release/2026-12-hotfixes" });
  const works = [passed, conflicts, proven, failed, waits, stopped, running, broken, both, look, far];
  const at = (w: Listed) => page.locator(`.rp-work[data-listed="${w.path}"]`);
  const mark = (w: Listed) => at(w).locator(".rp-end > .bp-mark");

  await show(page, REPOSITORY_PATH, { ...world, ...(who === "someone signed in" ? { viewer: WRITER } : {}), live: { ...live, works: [...live.works.filter((w) => w.work.branch === live.main), ...works] } });
  for (const w of [passed, conflicts]) {
    await expect(mark(w)).toHaveText("local run");
    await expect(mark(w)).toHaveClass(/bp-mark-quiet/);
    await expect(mark(w)).not.toHaveClass(/is-ok/);
    await expect(at(w)).toHaveAttribute("data-state", "local");
    await expect(at(w)).not.toContainText("passed");
  }
  await expect(at(conflicts)).toContainText("conflicts with main");
  await expect(mark(proven)).toHaveText("passed");
  await expect(mark(proven)).toHaveClass(/bp-mark-strong is-ok/);
  await expect(at(proven)).toHaveAttribute("data-state", "passed");
  // One that needs action still does, drawn as strongly, with the word that it is a local run's.
  await expect(mark(failed)).toHaveText("local run failed");
  await expect(mark(stopped)).toHaveText("local run stopped");
  for (const w of [failed, stopped, broken]) await expect(mark(w)).toHaveClass(/bp-mark-strong/);
  await expect(mark(running)).toHaveText("runs locally");
  await expect(mark(broken)).toHaveText("failed");
  // What waits stays said, with beside it that the run it stands on is a local one; CI's says no more.
  for (const w of [waits, both, look, far]) await expect(mark(w)).toHaveText("waits for a person");
  for (const w of [waits, both, far]) await expect(at(w).locator(".rp-local")).toHaveText("local run");
  await expect(at(both)).toContainText("conflicts with main");
  for (const w of works.filter((w) => ![waits, both, far].includes(w))) await expect(at(w).locator(".rp-local")).toHaveCount(0);
  await expect(page.locator('[data-guide] [data-step="change"] .rp-why')).toHaveText("1 open note, newest run is local");
  // They stay in their groups: what waits, then what failed or conflicts, then the rest.
  expect(await page.locator(".rp-work").evaluateAll((rows) => rows.map((r) => r.getAttribute("data-listed")))).toEqual(
    [waits, both, look, far, conflicts, failed, stopped, broken, running, passed, proven].map((w) => w.path),
  );
  if (who === "someone signed in") await stills(page, "repository/local-work");
  // Each mark lies whole in its row, also just above a phone's width and on a short and narrow one.
  for (const [width, height] of [[1024, 768], [800, 600], [721, 600], [412, 839], [360, 568], [320, 568]] as const) {
    await page.setViewportSize({ width, height });
    // A base with a long name leaves a phone's row little of the title, so only the wider ones have it.
    for (const w of works.filter((w) => width > 720 || w !== far)) for (const label of await at(w).locator(".rp-end .bp-mark").all()) {
      const [row, said] = [(await at(w).boundingBox())!, (await label.boundingBox())!];
      expect(said.x, `${w.word} at ${width}`).toBeGreaterThanOrEqual(row.x);
      expect(said.x + said.width, `${w.word} at ${width}`).toBeLessThanOrEqual(row.x + row.width);
      expect(said.height, `${w.word} on one line at ${width}`).toBeLessThan(32);
      const name = (await at(w).locator(".rp-name").boundingBox())!;
      const apart = said.x >= name.x + name.width || said.y >= name.y + name.height || said.y + said.height <= name.y;
      expect(apart, `${w.word} beside its name at ${width}`).toBe(true);
      expect(name.width, `title of ${w.path} at ${width}`).toBeGreaterThan(80);
      const detail = await at(w).locator(".rp-detail").boundingBox();
      if (detail) expect(said.x, `${w.word} clear of what waits at ${width}`).toBeGreaterThanOrEqual(detail.x + detail.width);
    }
  }
});

test("a change CI left failed is not passed over once a local run of it passed", async ({ page }) => {
  const world = REPOSITORY_STATES["no-open"]!;
  const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
  const main = listing.works[0]!;
  const guide = page.locator("[data-guide]");
  const socket = await serve(page, world);
  await page.goto(REPOSITORY_PATH);
  await expect(guide).toContainText("No change needs action.");
  const change = { ...main, work: { ...main.work, branch: "fix/red", pull: { number: 7, title: "fix: red" } }, path: "/fearlezz-dev/fearlezz/pull/7" };
  const now = (seq: number, standing: "passed" | "failed", source: NonNullable<typeof main.latest>["source"]) =>
    socket.send({ kind: "work", ...change, seq, standing, word: standing, latest: { ...main.latest!, source, failed: standing === "failed" ? 1 : 0 } });

  now(main.seq + 1, "failed", main.latest!.source);
  await expect(guide.locator('[data-step="change"]')).toContainText("fix: red");
  // Sent without `ci_failed`, as by an older host or one that does not know of CI's failure.
  now(main.seq + 2, "passed", { kind: "local", login: "mara" });
  await expect(guide.locator('[data-step="change"]')).toHaveCount(0);
  await expect(guide).toContainText("No change needs action. The newest run of 1 open pull request is a local one, so whether it passes in CI is not known here.");
});

test("a CI failure behind a newer local run is said live, and moves nothing", async ({ page }) => {
  const world = { ...REPOSITORY_STATES["no-open"]!, admin: ADMIN_STATES["all-clear"]!.admin! };
  const main = (world.live as Extract<Listing, { kind: "snapshot" }>).works[0]!;
  const guide = page.locator("[data-guide]");
  const socket = await serve(page, world);
  await page.goto(REPOSITORY_PATH);
  await expect(guide.locator("p")).toHaveText("No change needs action.");
  const local = { ...main.latest!, source: { kind: "local", login: "mara" } } as const;
  let seq = main.seq;
  const send = (n: number, more: Partial<Listed>) =>
    socket.send({ kind: "work", ...main, work: { ...main.work, branch: `fix/${n}`, pull: { number: n, title: `fix: ${n}` } }, path: `${REPOSITORY_PATH}/pull/${n}`, latest: local, ...more, seq: ++seq });
  const row = (n: number) => page.locator(`.rp-work[data-listed="${REPOSITORY_PATH}/pull/${n}"]`);
  const marks = (n: number) => row(n).locator(".rp-end .bp-mark");
  const sum = page.locator('[data-section="work"] .rp-sum');
  const one = "CI failed on 1 open pull request whose newest run is a local one.";

  // As an older host sends it: whether CI passes is not known.
  send(7, {});
  await expect(marks(7)).toHaveText(["local run"]);
  await expect(guide.locator("p")).toHaveText("No change needs action. The newest run of 1 open pull request is a local one, so whether it passes in CI is not known here.");
  const counted = await sum.textContent();
  send(7, { ci_failed: true });
  await expect(marks(7)).toHaveText(["local run", "CI failed"]);
  await expect(guide.locator("p")).toHaveText(one);
  expect(await steps(page)).toEqual([]);
  await expect(sum).toHaveText(counted!);
  await expect(row(7)).toHaveAttribute("data-state", "local");
  // Beside one where it is not known, and one that waits, which says it in its step alone.
  send(8, {});
  await expect(guide.locator("p")).toHaveText(`${one} The newest run of 1 other open pull request is a local one, so whether it passes in CI is not known here.`);
  send(9, { ci_failed: true, standing: "waits", word: "waits for a person", waits: ["1 open note"], notes: 1, conflict: "release/2026-12-hotfixes" });
  await expect(marks(9)).toHaveText(["local run", "waits for a person", "CI failed", "conflicts with release/2026-12-hotfixes"]);
  await expect(guide.locator('[data-step="change"] .rp-why')).toHaveText("1 open note, conflicts with release/2026-12-hotfixes, newest run is local, CI failed");
  expect(await steps(page)).toEqual(["change"]);
  await expect(guide.locator("[data-part]")).toHaveText(`CI also failed on 1 other open pull request whose newest run is a local one. The newest run of 1 other open pull request is a local one, so whether it passes in CI is not known here.`);
  // It is not moved up: it stays below the one that changed last.
  expect(await page.locator(".rp-work").evaluateAll((rows) => rows.map((r) => r.getAttribute("data-work")))).toEqual(["fix/9", "fix/8", "fix/7"]);
  await stills(page, "repository/ci-failed");
  // Each label lies whole in its row at every width, clear of the title.
  for (const width of [1024, 721, 412, 360]) {
    await page.setViewportSize({ width, height: 800 });
    for (const n of [7, 9]) for (const label of await marks(n).all()) {
      const [box, said, name] = [(await row(n).boundingBox())!, (await label.boundingBox())!, (await row(n).locator(".rp-name").boundingBox())!];
      expect(said.x, `in its row at ${width}`).toBeGreaterThanOrEqual(box.x);
      expect(said.x + said.width, `in its row at ${width}`).toBeLessThanOrEqual(box.x + box.width);
      expect(said.x >= name.x + name.width || said.y >= name.y + name.height || said.y + said.height <= name.y, `beside its name at ${width}`).toBe(true);
    }
  }
  // CI proves it again, or a push came: nothing of it is left.
  send(7, {});
  await expect(marks(7)).toHaveText(["local run"]);
  await expect(guide.locator("[data-part]")).toHaveText("The newest runs of 2 other open pull requests are local ones, so whether they pass in CI is not known here.");
});

test("an open work's label follows from a local run to CI's, and a conflict no CI ran for says only that", async ({ page }) => {
  const world = REPOSITORY_STATES["no-open"]!;
  const main = (world.live as Extract<Listing, { kind: "snapshot" }>).works[0]!;
  const socket = await serve(page, world);
  await page.goto(REPOSITORY_PATH);
  const change = { ...main, work: { ...main.work, branch: "fix/red", pull: { number: 7, title: "fix: red" } }, path: `${REPOSITORY_PATH}/pull/7` };
  const row = page.locator(`.rp-work[data-listed="${change.path}"]`);
  const marks = row.locator(".rp-end .bp-mark");
  const local = { ...main.latest!, source: { kind: "local", login: "mara" } } as const;
  let seq = main.seq;
  const says = async (more: Partial<Listed>, words: string[]) => {
    socket.send({ kind: "work", ...change, ...more, seq: ++seq });
    await expect(marks).toHaveText(words);
  };
  await says({ standing: "passed", word: "passed", latest: local }, ["local run"]);
  await says({ standing: "passed", word: "passed" }, ["passed"]);
  await says({ standing: "waits", word: "waits for a person", waits: ["1 open note"], notes: 1, latest: local }, ["local run", "waits for a person"]);
  await says({ standing: "waits", word: "waits for a person", waits: ["1 open note"], notes: 1 }, ["waits for a person"]);
  await says({ standing: "conflict", word: "merge conflict with main", latest: { ...local, failed: 2 } }, ["merge conflict with main"]);
  await expect(row).not.toContainText("failed");
  await expect(page.locator('[data-guide] [data-step="change"] .rp-why')).toHaveText("merge conflict with main");
});

test("a change a local run left failed needs action, and is said to be a local run's", async ({ page }) => {
  const world = REPOSITORY_STATES["no-open"]!;
  const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
  const main = listing.works[0]!;
  const step = page.locator('[data-guide] [data-step="change"]');
  const socket = await serve(page, world);
  await page.goto(REPOSITORY_PATH);
  const change = { ...main, work: { ...main.work, branch: "fix/red", pull: { number: 7, title: "fix: red" } }, path: "/fearlezz-dev/fearlezz/pull/7" };
  const failed = (seq: number, source: NonNullable<typeof main.latest>["source"]) =>
    socket.send({ kind: "work", ...change, seq, standing: "failed", word: "failed", latest: { ...main.latest!, source, failed: 2 } });

  failed(main.seq + 1, { kind: "local", login: "mara" });
  await expect(step.locator(".rp-why")).toHaveText("local run failed");
  await expect(step.getByRole("link")).toHaveAccessibleName("See why: fix: red");
  failed(main.seq + 2, main.latest!.source);
  await expect(step.locator(".rp-why")).toHaveText("failed");
});

test("the sections stay once they were shown", async ({ page }) => {
  const world = REPOSITORY_STATES["no-open"]!;
  const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
  const main = { ...listing.works[0]!, standing: "cancelled" as const, word: "stopped" };
  const socket = await serve(page, { ...world, live: { ...listing, works: [main] }, health: REPOSITORY_STATES["no-runs"]!.health! });
  await page.goto(REPOSITORY_PATH);
  const guide = page.locator("[data-guide]");
  await expect(guide.locator('[data-step="branch"]')).toContainText("stopped");
  // It runs again, so nothing is left to do: the page does not turn into the setup sheet.
  socket.send({ kind: "work", ...main, seq: main.seq + 1, standing: "running", word: "running" });
  await expect(page.locator("[data-main]")).toContainText("running");
  await expect(guide).toContainText("No change needs action.");
  await expect(page.locator('[data-section="admin"]')).toBeVisible();
});

test("the sections stay while the health is asked again", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.unloaded!);
  let asked = 0;
  // Never answers: the page is left asking.
  await page.route("**/api/v2/health/**", () => void asked++);
  await page.locator('[data-section="time"] [data-retry]').click();
  await expect.poll(() => asked).toBe(1);
  await expect(page.locator('[data-section="time"] [data-fill]')).toContainText("Loading");
  await expect(page.locator('[data-section="admin"]')).toBeVisible();
});

// What was to be accepted goes while it is asked about: a check no longer lists it, or the person
// is signed out elsewhere.
for (const [name, gone] of [
  ["gone", { json: ADMIN_STATES["all-clear"]!.admin! }],
  ["hidden by a sign out", { status: 401, json: { error: "sign in first" } }],
] as const) {
  test(`Admin read again by itself never asks to accept what was ${name}`, async ({ page }) => {
    const full = ADMIN_STATES.full!.admin!;
    await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES["no-open"]!, admin: full });
    let end = () => {};
    const held = new Promise<void>((resolve) => (end = resolve));
    await page.route("**/api/v2/check", async (route) => {
      await held;
      await route.fulfill({ status: 202, json: { checked: false } });
    });
    const accepted: string[] = [];
    await page.route("**/accept", (route) => {
      accepted.push(route.request().url());
      return route.fulfill({ json: {} });
    });
    await page.route("**/api/v2/admin/**", (route) => route.fulfill(gone));
    await page.keyboard.press("r");
    await page.keyboard.press("a");
    await expect(page.locator("[data-accept-confirm]")).toHaveCount(1);
    end();
    const weaker = page.locator("[data-weaker-work]");
    await expect(weaker).toHaveCount(0);
    // It is back with a newer run, which nobody asked to accept.
    await page.route("**/api/v2/admin/**", (route) => route.fulfill({ json: { ...full, weaker: full.weaker.map((w) => ({ ...w, run: "r8" })) } }));
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(weaker).toHaveCount(1);
    await expect(page.locator('[data-guide] [data-step="admin"]')).toContainText("2 reviews are stuck");
    await expect(page.locator("[data-accept-confirm]")).toHaveCount(0);
    await page.keyboard.press("Enter");
    await page.waitForTimeout(100);
    expect(accepted).toEqual([]);
  });
}

test("a listing that is full never says all is well", async ({ page }) => {
  const world = REPOSITORY_STATES["no-open"]!;
  const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
  await show(page, REPOSITORY_PATH, { ...world, live: { ...listing, cut: true }, admin: ADMIN_STATES["all-clear"]!.admin! });
  await expect(page.locator("[data-guide] p")).toHaveText("No change listed here needs action, but more may be open than fit here.");
});

for (const [name, state, line] of [
  ["a full listing", "cut-list", "More may be open than fit here."],
  ["Admin not loaded", "admin-lost", "What waits in Admin could not be loaded."],
] as const) {
  test(`with ${name}, the steps say below them that they may not be all`, async ({ page }) => {
    const world = REPOSITORY_STATES.attention!;
    const listing = world.live as Extract<Listing, { kind: "snapshot" }>;
    await serve(page, state === "cut-list" ? { ...world, live: { ...listing, cut: true } } : world);
    if (state === "admin-lost") await page.route("**/api/v2/admin/**", (route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }));
    await page.goto(REPOSITORY_PATH);
    const guide = page.locator("[data-guide]");
    await expect(guide.locator("[data-part]")).toHaveText(line);
    await expect(guide.locator('[data-step="change"]')).toBeVisible();
    const last = (await guide.locator("[data-step]").last().boundingBox())!;
    const part = (await guide.locator("[data-part]").boundingBox())!;
    expect(part.y, "below the last step").toBeGreaterThanOrEqual(last.y + last.height);
    await settled(page, false);
    await stills(page, `repository/${state}`);
  });
}

test("steps that are all there is say nothing below them, and the line goes once Admin loads", async ({ page }) => {
  const world = REPOSITORY_STATES.attention!;
  await show(page, REPOSITORY_PATH, world);
  const guide = page.locator("[data-guide]");
  await expect(guide.locator('[data-step="admin"]')).toBeVisible();
  await expect(guide.locator("[data-part]")).toHaveCount(0);
  const back = () => page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await page.route("**/api/v2/admin/**", (route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }));
  await back();
  await expect(guide.locator("[data-part]")).toHaveText("What waits in Admin could not be loaded.");
  await page.route("**/api/v2/admin/**", (route) => route.fulfill({ json: world.admin! }));
  await back();
  await expect(guide.locator("[data-part]")).toHaveCount(0);
  await expect(guide.locator('[data-step="admin"]')).toBeVisible();
});

test("Admin is read again each minute, once at a time", async ({ page }) => {
  await page.clock.install();
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES["no-open"]!, admin: ADMIN_STATES["all-clear"]!.admin! });
  await expect(page.locator("[data-guide] p")).toHaveText("No change needs action.");
  let reads = 0;
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  await page.route("**/api/v2/admin/**", async (route) => {
    reads++;
    await held;
    await route.fulfill({ json: ADMIN_STATES.full!.admin! });
  });
  await page.clock.runFor(61_000);
  await expect.poll(() => reads).toBe(1);
  // Coming back meanwhile waits for the read under way.
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  answer();
  await expect(page.locator('[data-guide] [data-step="admin"]')).toContainText("2 reviews are stuck");
  expect(reads).toBe(1);
});

test("what is asked to accept never changes under the question", async ({ page }) => {
  const full = ADMIN_STATES.full!.admin!;
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES["no-open"]!, admin: full });
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  await page.route("**/api/v2/admin/**", async (route) => {
    await held;
    await route.fulfill({ json: { ...full, weaker: full.weaker.map((w) => ({ ...w, run: "r8" })) } });
  });
  const accepted: string[] = [];
  await page.route("**/accept", (route) => {
    accepted.push(new URL(route.request().url()).pathname);
    return route.fulfill({ status: 200, json: {} });
  });
  // The page reads Admin again by itself, and a newer run is there by the time it answers.
  const read = page.waitForResponse("**/api/v2/admin/**");
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await page.keyboard.press("a");
  answer();
  await (await read).finished();
  await page.waitForTimeout(100);
  await page.keyboard.press("Enter");
  await expect.poll(() => accepted).toEqual([expect.stringContaining("/r7/")]);
});

test("a check that ends late never takes the focus off the page", async ({ page }) => {
  const admin = page.locator('[data-section="admin"]');
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES["no-open"]!, admin: ADMIN_STATES.full!.admin! });
  let end = () => {};
  const held = new Promise<void>((resolve) => (end = resolve));
  let checks = 0;
  await page.route("**/api/v2/check", async (route) => {
    if (checks++ === 0) await held;
    await route.fulfill({ status: 202, json: { checked: false } });
  });
  await page.route("**/api/v2/admin/**", (route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }));
  // Two at once: the second ends first, and what waits can no longer be read.
  const again = admin.locator("[data-stuck-work] button");
  await again.nth(0).click();
  await expect.poll(() => checks).toBe(1);
  await again.nth(1).click();
  await admin.locator("[data-retry]").focus();
  // The first ends now, and has the section read again, which takes the button away.
  await page.route("**/api/v2/admin/**", (route) => route.fulfill({ json: ADMIN_STATES.full!.admin! }));
  end();
  await expect(again).toHaveCount(2);
  await expect(page.locator("#section-admin")).toBeFocused();
});

test("releases that cannot be shown say why, and are never called none", async ({ page }) => {
  const releases = page.locator('[data-section="releases"]');
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES.works!, releases: { kind: "unavailable" } });
  await expect(releases.locator("[data-fill]")).toHaveText("GitHub does not show Fearlezz the releases here.");
  await expect(releases.locator("[data-retry]")).toHaveCount(0);
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES.works!, releases: { kind: "listed", releases: [], more: false } });
  await expect(releases.locator("[data-fill]")).toHaveText("No release is published yet.");

  // The host cannot say: Try again asks it again, and the keyboard stays in the section.
  await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES.works!, releases: undefined });
  await expect(releases.locator("[data-fill]")).toContainText("The releases could not be loaded.");
  await page.route("**/api/v2/releases/**", (route) => route.fulfill({ json: REPOSITORY_STATES.works!.releases }));
  await releases.locator("[data-retry]").focus();
  await page.keyboard.press("Enter");
  await expect(releases.locator("[data-release]")).toHaveCount(3);
  await expect(page.locator("#section-releases")).toBeFocused();
});

test("more releases than the page lists are one link away", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES.attention!);
  await expect(page.locator("[data-all-releases]")).toHaveAttribute("href", "https://github.com/seamlezz/fearlezz/releases");
});

/** What section 6 says to a person not signed in, with its button. */
const SIGN_IN = "Sign in to see what waits on this repository.Sign in";

/** What section 5 says when nothing is published. */
const NO_RELEASES = "No release is published yet.";

/** The sentences the page's ghosts carry, in order. */
const fills = (page: Page) => page.locator("[data-fill]").allTextContents();

test("an empty section is its ghost, with one sentence", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES["no-open"]!);
  // Nothing open, no job timed: the shapes they will take, each saying what fills it.
  await expect(page.locator('[data-section="work"] [data-empty]')).toBeVisible();
  await expect(page.locator('[data-section="time"] [data-empty]')).toBeVisible();
  expect(await fills(page)).toEqual(["A branch shows here once CI proves it.", "No CI job of these runs was timed.", "No check or test changed its answer by itself.", NO_RELEASES, SIGN_IN]);
  // No check names its job, so the job column goes.
  await expect(page.locator(".rp-jobless")).toHaveCount(1);
  await expect(page.locator(".rp-jobless .rp-job").first()).toBeHidden();
});

test("one cause is said once, on the first section it empties", async ({ page }) => {
  await show(page, REPOSITORY_PATH, REPOSITORY_STATES["no-runs"]!);
  for (const id of ["time", "health", "checks"]) await expect(page.locator(`[data-section="${id}"] [data-empty]`).first()).toBeVisible();
  expect(await fills(page)).toEqual(["Fills after the first CI run.", NO_RELEASES, SIGN_IN]);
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

// Section 5 when GitHub does not show the releases, and when the host could not say.
for (const [name, releases] of [
  ["releases-unavailable", { kind: "unavailable" }],
  ["releases-unloaded", undefined],
] as const) {
  test(`repository page: ${name}`, async ({ page }) => {
    await show(page, REPOSITORY_PATH, { ...REPOSITORY_STATES.works!, releases });
    await page.keyboard.press("5");
    await stills(page, `repository/${name}`);
  });
}
