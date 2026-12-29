// Your settings (`/settings`), reached from your name in the band: where you are signed in, with
// Sign out per CLI and everywhere else; the shares you made, to take back; push to your browsers
// and which kinds of ask push, and how a push looks. Stills are `settings/<state>/<theme>`; the
// project is the viewport.

import { type Locator, type Page, type Route, expect, test } from "@playwright/test";
import type { AskKind } from "../src/proof";
import { type World, browserId, pushIn, serve, settled, show } from "./host";
import { HERE_ENDPOINT, REPOSITORY_PATH, REPOSITORY_STATES, SETTINGS_STATES, WORK, WORK_PATH } from "./states";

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

test("the right column is what pushes and how a push looks, and nothing comes later", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.full!);
  await expect(page.locator(".st-col").nth(1).locator(":scope > section")).toHaveCount(2);
  await expect(page.locator("[data-what-pushes]")).toBeVisible();
  await expect(page.locator("[data-push-looks]")).toBeVisible();
  await expect(page.getByText(/quiet time|comes later/i)).toHaveCount(0);
});

test("with push off, P turns it on here and hands the host this browser's subscription", async ({ page }) => {
  await pushIn(page, HERE_ENDPOINT, false);
  await show(page, "/settings", SETTINGS_STATES.full!);
  const push = page.locator("[data-push]");
  await expect(push).toContainText("Only what needs you");
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toBeVisible();
  await expect(push.getByRole("button", { name: /Send a test/ })).toHaveCount(0);
  const subscribed = page.waitForRequest((r) => r.url().endsWith("/api/v2/push/browsers"));
  await page.keyboard.press("p");
  expect((await subscribed).postDataJSON()).toMatchObject({ endpoint: HERE_ENDPOINT });
});

test("a host without a key says notifications are not set up, and offers no button", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES["push-not-set-up"]!);
  const push = page.locator("[data-push]");
  await expect(push.locator("[data-why]")).toContainText("Notifications are not set up on this host yet");
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toHaveCount(0);
});

test("with push on, the browsers are listed, this one marked, and T sends a test", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES["push-on"]!);
  const push = page.locator("[data-push]");
  await expect(push.locator("[data-browser]")).toHaveCount(2);
  await expect(push.locator("[data-browser]").first()).toContainText("this one");
  await expect(push.locator("[data-browser]").nth(1)).toContainText("Home screen app");
  await expect(push.locator("[data-browser]").nth(1)).toContainText("iPhone · added 2h ago");
  await expect(push.locator("[data-phone-note]")).toContainText("add this page to its home screen");
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toHaveCount(0);
  const tested = page.waitForRequest((r) => r.url().endsWith("/api/v2/push/test"));
  await page.keyboard.press("t");
  await tested;
  await expect(push.locator("[data-test-said]")).toHaveText("Sent to 2 browsers.");
});

test("Turn off turns push off in that browser", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES["push-on"]!);
  const phone = page.locator("[data-browser]").nth(1);
  const id = await phone.getAttribute("data-browser");
  const off = page.waitForRequest((r) => r.url().endsWith(`/api/v2/push/browsers/${id}/off`));
  await phone.getByRole("button", { name: "Turn off" }).click();
  await off;
});

test("signing this browser out turns push off here first", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES["push-on"]!);
  const here = await page.locator("[data-browser]").first().getAttribute("data-browser");
  const off = page.waitForRequest((r) => r.url().endsWith(`/api/v2/push/browsers/${here}/off`));
  await page.locator("[data-place='browser']").getByRole("link", { name: "Sign out" }).click();
  await off;
  await page.waitForURL((url) => url.pathname === "/logout");
});

test("each kind of ask has a box of its own, and a tick is kept as it is set", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES["push-on"]!);
  const kinds = page.locator("[data-what-pushes]");
  await expect(kinds.locator("[data-kind]")).toHaveCount(5);
  await expect(kinds.locator("[data-kind='conflict'] input")).not.toBeChecked();
  await expect(kinds.locator("[data-kind='merge'] input")).toBeChecked();
  const kept = page.waitForRequest((r) => r.url().endsWith("/api/v2/push/preferences"));
  await kinds.locator("[data-kind='look'] label").click();
  expect((await kept).postDataJSON()).toMatchObject({ off: ["conflict", "look"] });
  await expect(kinds.locator("[data-kind='look'] input")).not.toBeChecked();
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

test("the palette finds push, and runs it", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.full!);
  await page.keyboard.press("/");
  await page.keyboard.type("/no");
  await expect(page.getByRole("option", { name: /^\/quiet/ })).toHaveCount(0);
  await expect(page.getByRole("option", { name: /^\/notify/ })).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === "/settings" && url.hash === "#push");
});

for (const [name, world] of Object.entries(SETTINGS_STATES)) {
  test(`settings page: ${name}`, async ({ page }) => {
    await show(page, "/settings", world);
    await stills(page, `settings/${name}`);
  });
}

// The page scrolls inside the shell, so what pushes and how a push looks get a still
// of their own, scrolled to.
test("settings page: push-on, scrolled to what pushes", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES["push-on"]!);
  await page.locator("[data-what-pushes]").scrollIntoViewIfNeeded();
  await stills(page, "settings/push-on-below");
});

/** Answers `path` of the host as `answer` says for as long as it returns something, then as the
 * world does. */
async function meanwhile(page: Page, path: string, answer: () => { status: number; error: string } | undefined) {
  await page.route(
    (url) => url.pathname === path,
    (route) => {
      const said = answer();
      return said ? route.fulfill({ status: said.status, json: { error: said.error } }) : route.fallback();
    },
  );
}

/** Where Turn off asks the host. */
const OFF = /\/api\/v2\/push\/browsers\/[^/]+\/off$/;

/** Opens the settings of `world` with the host's answers as `before` sets them. */
async function open(page: Page, world: World, before: () => Promise<void>) {
  await serve(page, world);
  await before();
  await page.goto("/settings");
  await settled(page, false);
}

/** The whole of `part` is in view of the page's scrolling region. */
const inView = async (part: Locator) => await expect(part).toBeInViewport({ ratio: 1 });

test("the head says only who sees the page while nothing needs mending", async ({ page }) => {
  for (const state of ["full", "push-on", "push-not-set-up"]) {
    await show(page, "/settings", SETTINGS_STATES[state]!);
    await expect(page.locator(".st-head p")).toHaveText("Only you see this page.");
  }
});

test("push made with a key the host no longer has says so, and turns on again from the keyboard", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES["push-stale"]!);
  await expect(page.locator("[data-next-step]")).toContainText("Push no longer reaches this browser.");
  const push = page.locator("[data-push]");
  await expect(push.locator("[data-why]")).toContainText("Turn push on again");
  await expect(push.locator("[data-browser]").first()).toContainText("this one");
  // The step's link leads to the card, also on a phone where it starts below the fold.
  await page.locator("[data-next-step] a").focus();
  await page.keyboard.press("Enter");
  await inView(push.locator("[data-turn-on]"));
  const old = await push.locator("[data-browser]").first().getAttribute("data-browser");
  const subscribed = page.waitForRequest((r) => r.url().endsWith("/api/v2/push/browsers"));
  const off = page.waitForRequest((r) => r.url().endsWith(`/api/v2/push/browsers/${old}/off`));
  await page.keyboard.press("p");
  expect((await subscribed).postDataJSON()).toMatchObject({ endpoint: `${HERE_ENDPOINT}-again` });
  // The browser it was before never takes a push again, so its row goes, and nothing is left to
  // mend.
  await off;
  await expect(push.locator(`[data-browser="${old}"]`)).toHaveCount(0);
  await expect(push.locator("[data-browser]")).toHaveCount(2);
  await expect(push.locator("[data-why]")).toHaveCount(0);
  await expect(page.locator(".st-head p")).toHaveText("Only you see this page.");
});

test("a test push with a key the host no longer has says to turn push on again, not to wait", async ({ page }) => {
  await open(page, SETTINGS_STATES["push-stale"]!, async () => {
    await page.route((url) => url.pathname === "/api/v2/push/test", (route) => route.fulfill({ json: { sent: 1, gone: 0, failed: 1 } }));
  });
  const push = page.locator("[data-push]");
  await expect(push.getByRole("button", { name: /Turn push on again/ })).toBeVisible();
  await page.keyboard.press("t");
  await expect(push.locator("[data-test-said]")).toHaveText("Sent to 1 browser. 1 could not be reached. Turn push on again here.");
});

test("turning push on again that fails leaves no row of the browser it was", async ({ page }) => {
  await open(page, SETTINGS_STATES["push-stale"]!, () => meanwhile(page, "/api/v2/push/browsers", () => ({ status: 500, error: "the proof host failed; try again" })));
  const push = page.locator("[data-push]");
  await page.keyboard.press("p");
  await expect(push.getByRole("alert")).toHaveText("The proof host failed; try again.");
  await expect(push.locator("[data-browser]")).toHaveCount(1);
  await expect(push.locator("[data-browser]")).toContainText("Home screen app");
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toBeVisible();
});

for (const [state, name] of [
  ["full", "for the first time"],
  ["push-stale", "again"],
] as const) {
  test(`turning push on ${name} whose answer got lost goes by what the host says is on`, async ({ page }) => {
    await open(page, SETTINGS_STATES[state]!, async () => {
      const world = SETTINGS_STATES[state]!;
      // The host keeps the browser, but its answer never arrives.
      await page.route((url) => url.pathname === "/api/v2/push/browsers", async (route) => {
        const browser = { id: browserId(route.request().postDataJSON().endpoint), name: "Chrome", platform: "Linux", added: Date.now() };
        await page.route((url) => url.pathname === "/api/v2/push", (again) => again.fulfill({ json: { ...world.push, browsers: [browser] } }));
        await route.abort();
      });
      if (state === "full") await pushIn(page, HERE_ENDPOINT, false);
    });
    const push = page.locator("[data-push]");
    await push.locator("[data-turn-on]").focus();
    await page.keyboard.press("Enter");
    await expect(push.locator("[data-turn-on]")).toHaveCount(0);
    await expect(push.locator("[data-browser]")).toHaveCount(1);
    await expect(push.locator("[data-browser]")).toContainText("this one");
    await expect(push).toBeFocused();
    await expect(push.getByRole("alert")).toHaveCount(0);
  });
}

test("turning push on that never reached the host says so, and can be pressed again", async ({ page }) => {
  let down = true;
  await open(page, SETTINGS_STATES.full!, async () => {
    await pushIn(page, HERE_ENDPOINT, false);
    await page.route((url) => url.pathname === "/api/v2/push/browsers", (route) => (down ? route.abort() : route.fallback()));
  });
  const push = page.locator("[data-push]");
  const on = push.locator("[data-turn-on]");
  await on.click();
  await expect(push.getByRole("alert")).toHaveText("The host could not be reached; try again.");
  await expect(on).toBeEnabled();
  await expect(push.locator("[data-browser]")).toHaveCount(0);
  down = false;
  await on.click();
  await expect(push.locator("[data-browser]")).toContainText("this one");
  await expect(push.getByRole("alert")).toHaveCount(0);
});

test("turning push on while nothing can say whether it worked keeps the doubt in view", async ({ page }) => {
  let down = false;
  await open(page, SETTINGS_STATES.full!, async () => {
    await pushIn(page, HERE_ENDPOINT, false);
    await page.route((url) => /^\/api\/v2\/push(\/browsers)?$/.test(url.pathname), (route) => (down ? route.abort() : route.fallback()));
  });
  const push = page.locator("[data-push]");
  await expect(push.locator("[data-turn-on]")).toBeVisible();
  down = true;
  await push.locator("[data-turn-on]").click();
  await expect(push.locator("[data-push-failed]")).toBeVisible();
  await expect(push.getByRole("alert")).toHaveText("The host could not be reached; try again.");
});

test("Turn off waits while push is being turned on again here", async ({ page }) => {
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await open(page, SETTINGS_STATES["push-stale"]!, async () => {
    await page.route((url) => url.pathname === "/api/v2/push/browsers", async (route) => {
      await held;
      return route.fallback();
    });
  });
  const push = page.locator("[data-push]");
  const asked = page.waitForRequest((r) => r.url().endsWith("/api/v2/push/browsers"));
  await push.locator("[data-turn-on]").click();
  await asked;
  // The row of the browser it was still stands; pressing it now would end the new push.
  for (const off of await push.locator("[data-turn-off]").all()) await expect(off).toBeDisabled();
  answer();
  await expect(push.locator("[data-turn-on]")).toHaveCount(0);
  await expect(push.locator("[data-turn-off]").first()).toBeEnabled();
});

test("P turns nothing on while the browsers could not be loaded", async ({ page }) => {
  let down = false;
  await open(page, SETTINGS_STATES.full!, async () => {
    await pushIn(page, HERE_ENDPOINT, false);
    await page.route((url) => /^\/api\/v2\/push(\/browsers)?$/.test(url.pathname), (route) => (down ? route.abort() : route.fallback()));
  });
  // The first thing a press does is ask to show notifications.
  const asked = () => page.evaluate(() => (window as unknown as { asked: number }).asked);
  await page.evaluate(() => {
    const held = window as unknown as { asked: number };
    held.asked = 0;
    Notification.requestPermission = async () => {
      held.asked += 1;
      return "granted";
    };
  });
  const push = page.locator("[data-push]");
  await expect(push.locator("[data-turn-on]")).toBeVisible();
  down = true;
  await page.keyboard.press("p");
  await expect(push.getByRole("alert")).toBeVisible();
  await page.keyboard.press("p");
  expect(await asked()).toBe(1);
});

test("a press whose answer got lost while the sign in ended leads to signing in again", async ({ page }) => {
  let ended = false;
  const refused = () => (ended ? { status: 401, error: "sign in first" } : undefined);
  await open(page, SETTINGS_STATES["push-on"]!, async () => {
    await page.route(OFF, (route) => route.abort());
    await meanwhile(page, "/api/v2/push", refused);
    await meanwhile(page, "/api/v2/settings", refused);
  });
  ended = true;
  await page.locator("[data-turn-off]").first().click();
  await expect(page.getByText("Sign in to see your settings.")).toBeVisible();
});

for (const [how, says, fail] of [
  ["whose answer got lost", "The host could not be reached; try again.", (route: Route) => route.abort()],
  // The host may fail once it has kept the save.
  ["the host failed on", "The proof host failed; try again.", (route: Route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } })],
] as const) {
  test(`a tick ${how} shows what the host kept, and the next one keeps it`, async ({ page }) => {
    const world = SETTINGS_STATES["push-on"]!;
    let off = world.push!.off;
    let keeps = true;
    let sent: string[] = [];
    await open(page, world, async () => {
      await page.route((url) => url.pathname === "/api/v2/push", (route) => route.fulfill({ json: { ...world.push, off } }));
      await page.route((url) => url.pathname === "/api/v2/push/preferences", (route) => {
        sent = route.request().postDataJSON().off;
        if (keeps) off = route.request().postDataJSON().off;
        return fail(route);
      });
    });
    const kinds = page.locator("[data-what-pushes]");
    /** Resolves once the page has the list it read after a tick, and drew what it makes of it. */
    const read = async () => {
      await (await page.waitForResponse((r) => new URL(r.url()).pathname === "/api/v2/push")).finished();
      await page.evaluate(() => new Promise((done) => setTimeout(() => requestAnimationFrame(done))));
    };
    let again = read();
    await kinds.locator("[data-kind='look'] label").click();
    await again;
    await expect(kinds.locator("[data-kind='look'] input")).not.toBeChecked();
    await expect(kinds.getByRole("alert")).toHaveCount(0);
    // One the host never kept goes back, and says so.
    keeps = false;
    again = read();
    await kinds.locator("[data-kind='merge'] label").click();
    await again;
    expect(sent, "what was kept before goes along").toContain("look");
    await expect(kinds.getByRole("alert")).toHaveText(says);
    await expect(kinds.locator("[data-kind='merge'] input")).toBeChecked();
    await expect(kinds.locator("[data-kind='look'] input")).not.toBeChecked();
  });
}

test("a tick the host refused goes back alone, and leaves the browsers as they are now", async ({ page }) => {
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await open(page, SETTINGS_STATES["push-on"]!, async () => {
    await page.route((url) => url.pathname === "/api/v2/push/preferences", async (route) => {
      await held;
      return route.fulfill({ status: 403, json: { error: "not from here" } });
    });
  });
  const kinds = page.locator("[data-what-pushes]");
  const phone = page.locator("[data-browser]", { hasText: "Home screen app" });
  await kinds.locator("[data-kind='look'] label").click();
  await phone.getByRole("button", { name: "Turn off" }).click();
  await expect(phone).toHaveCount(0);
  // The list read meanwhile knows nothing of the tick yet, which stands until its answer.
  await expect(kinds.locator("[data-kind='look'] input")).not.toBeChecked();
  answer();
  await expect(kinds.getByRole("alert")).toHaveText("Not from here.");
  await expect(kinds.locator("[data-kind='look'] input")).toBeChecked();
  await expect(phone).toHaveCount(0);
});

for (const [how, fail] of [
  ["the host refused", (route: Route) => route.fulfill({ status: 403, json: { error: "not from here" } })],
  ["the host failed on", (route: Route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } })],
  ["never reached the host", (route: Route) => route.abort()],
] as const) {
  test(`a tick that ${how} leaves the one after it as the host keeps it`, async ({ page }) => {
    let answer = () => {};
    const held = new Promise<void>((done) => (answer = done));
    let first = true;
    await open(page, SETTINGS_STATES["push-on"]!, async () => {
      await page.route((url) => url.pathname === "/api/v2/push/preferences", async (route) => {
        if (!first) return route.fallback();
        first = false;
        await held;
        return fail(route);
      });
    });
    const kinds = page.locator("[data-what-pushes]");
    await kinds.locator("[data-kind='look'] label").click();
    await kinds.locator("[data-kind='merge'] label").click();
    await expect(kinds.locator("[data-kind='merge'] input")).not.toBeChecked();
    const kept = page.waitForResponse((r) => r.url().endsWith("/api/v2/push/preferences") && r.ok());
    answer();
    expect((await kept).request().postDataJSON()).toMatchObject({ off: ["conflict", "merge"] });
    await expect(kinds.locator("[data-kind='look'] input")).toBeChecked();
    await expect(kinds.locator("[data-kind='merge'] input")).not.toBeChecked();
    // The one that was not kept still says so after the other was.
    await expect(kinds.getByRole("alert")).toBeVisible();
  });
}

for (const [how, late] of [
  ["fails", (route: Route) => route.abort()],
  ["still says what was before", (route: Route, was: object) => route.fulfill({ json: was })],
] as const) {
  test(`a tick made while the list is read again keeps the failed one that was kept, also when that read ends after a newer one and ${how}`, async ({ page }) => {
    const world = SETTINGS_STATES["push-on"]!;
    let off = world.push!.off;
    const saves: AskKind[][] = [];
    let end = () => {};
    const held = new Promise<void>((done) => (end = done));
    let reads = 0;
    await open(page, world, async () => {
      await page.route((url) => url.pathname === "/api/v2/push", async (route) => {
        const now = { ...world.push, off };
        // The read after the failed save is the slow one.
        if (saves.length && ++reads === 1) {
          await held;
          return late(route, now);
        }
        return route.fulfill({ json: now });
      });
      await page.route((url) => url.pathname === "/api/v2/push/preferences", (route) => {
        const given = route.request().postDataJSON().off;
        saves.push(given);
        if (saves.length === 1) return route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } });
        off = given;
        return route.fulfill({ json: { off } });
      });
    });
    const kinds = page.locator("[data-what-pushes]");
    await kinds.locator("[data-kind='look'] label").click();
    await expect.poll(() => reads).toBe(1);
    // The host keeps the failed save only now.
    off = saves[0]!;
    await kinds.locator("[data-kind='merge'] label").click();
    const newer = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/v2/push");
    await page.locator("[data-browser]", { hasText: "Home screen app" }).getByRole("button", { name: "Turn off" }).click();
    await (await newer).finished();
    end();
    await expect.poll(() => saves.length, "the tick made meanwhile is sent").toBe(2);
    expect([...saves[1]!].sort()).toEqual(["conflict", "look", "merge"]);
    await expect(kinds.locator("[data-kind='look'] input")).not.toBeChecked();
    await expect(kinds.locator("[data-kind='merge'] input")).not.toBeChecked();
    await expect(kinds.getByRole("alert")).toHaveCount(0);
  });
}

test("a tick that got lost says so, also when a newer read of the browsers overtakes its own", async ({ page }) => {
  const reads: (() => void)[] = [];
  let hold = false;
  await open(page, SETTINGS_STATES["push-on"]!, async () => {
    await page.route((url) => url.pathname === "/api/v2/push/preferences", (route) => route.abort());
    await page.route((url) => url.pathname === "/api/v2/push", async (route) => {
      if (hold) await new Promise<void>((done) => void reads.push(done));
      return route.fallback();
    });
  });
  hold = true;
  const kinds = page.locator("[data-what-pushes]");
  await kinds.locator("[data-kind='look'] label").click();
  await expect.poll(() => reads.length).toBe(1);
  await page.locator("[data-browser]").nth(1).getByRole("button", { name: "Turn off" }).click();
  await expect.poll(() => reads.length).toBe(2);
  reads[0]!();
  await expect(kinds.getByRole("alert")).toBeVisible();
  reads[1]!();
  await expect(page.locator("[data-browser]")).toHaveCount(1);
  await expect(kinds.locator("[data-kind='look'] input")).toBeChecked();
  await expect(kinds.getByRole("alert")).toBeVisible();
});

test("a tick from the keyboard while the host cannot be reached keeps the focus on its card", async ({ page }) => {
  let down = false;
  await open(page, SETTINGS_STATES["push-on"]!, async () => {
    await page.route((url) => /^\/api\/v2\/push(\/preferences)?$/.test(url.pathname), (route) => (down ? route.abort() : route.fallback()));
  });
  down = true;
  const kinds = page.locator("[data-what-pushes]");
  await kinds.locator("[data-kind='look'] input").focus();
  await page.keyboard.press("Space");
  await expect(kinds).toContainText("What pushes could not be loaded.");
  await expect(kinds.getByRole("alert")).toHaveText("The host could not be reached; try again.");
  await expect(kinds).toBeFocused();
  await expect(kinds).toHaveAccessibleName("What pushes");
});

/** Leaves the browser's question whether it may show notifications open until `allow`. */
async function prompted(page: Page) {
  await page.addInitScript(() => {
    Notification.requestPermission = () => new Promise((done) => ((window as unknown as { allow: () => void }).allow = () => done("granted")));
  });
}

const allow = (page: Page) => page.evaluate(() => (window as unknown as { allow: () => void }).allow());

test("Turn off refused while this browser asks to show notifications still says so once push is on", async ({ page }) => {
  await open(page, SETTINGS_STATES["push-stale"]!, async () => {
    await prompted(page);
    await page.route(OFF, (route) => (route.request().url().includes(browserId(HERE_ENDPOINT)) ? route.fallback() : route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } })));
  });
  const push = page.locator("[data-push]");
  await push.locator("[data-turn-on]").click();
  await push.locator("[data-browser]", { hasText: "Home screen app" }).getByRole("button", { name: "Turn off" }).click();
  await expect(push.getByRole("alert")).toHaveText("The proof host failed; try again.");
  await allow(page);
  await expect(push.locator("[data-turn-on]")).toHaveCount(0);
  await expect(push.getByRole("alert")).toHaveText("The proof host failed; try again.");
});

test("Allow turns push on, also when the browsers could not be read meanwhile", async ({ page }) => {
  let down = false;
  await open(page, SETTINGS_STATES["push-stale"]!, async () => {
    await prompted(page);
    await page.route((url) => /^\/api\/v2\/push(\/browsers\/.*)?$/.test(url.pathname), (route) => (down ? route.abort() : route.fallback()));
  });
  const push = page.locator("[data-push]");
  await push.locator("[data-turn-on]").click();
  down = true;
  await push.locator("[data-browser]").nth(1).getByRole("button", { name: "Turn off" }).click();
  await expect(push.locator("[data-push-failed]")).toBeVisible();
  down = false;
  await allow(page);
  await expect(push.locator("[data-browser]", { hasText: "this one" })).toHaveCount(1);
  await expect(push.locator("[data-turn-on]")).toHaveCount(0);
  await expect(push.locator("[data-why]")).toHaveCount(0);
});

for (const [what, reached] of [
  ["worked all the same is no longer called failed", true],
  ["did not work still says so", false],
] as const) {
  test(`Turn off that ${what} once Allow finds the browsers again`, async ({ page }) => {
    const world = SETTINGS_STATES["push-stale"]!;
    const phone = world.push!.browsers[1]!;
    let browsers = world.push!.browsers;
    let down = false;
    await open(page, world, async () => {
      await prompted(page);
      await page.route((url) => url.pathname === "/api/v2/push", (route) => (down ? route.abort() : route.fulfill({ json: { ...world.push, browsers } })));
      await page.route((url) => url.pathname === "/api/v2/push/browsers", (route) => {
        const mine = { ...world.push!.browsers[0]!, id: browserId(route.request().postDataJSON().endpoint) };
        browsers = [mine, ...browsers.slice(1)];
        return route.fulfill({ json: mine });
      });
      // Its answer never arrives, whether the host turned it off or not.
      await page.route(OFF, (route) => {
        if (!route.request().url().includes(phone.id)) return route.fulfill({ json: {} });
        if (reached) browsers = browsers.filter((b) => b.id !== phone.id);
        return route.abort();
      });
    });
    const push = page.locator("[data-push]");
    await push.locator("[data-turn-on]").click();
    down = true;
    await push.locator("[data-browser]").nth(1).getByRole("button", { name: "Turn off" }).click();
    await expect(push.locator("[data-push-failed]")).toBeVisible();
    await expect(push.getByRole("alert")).toHaveText("The host could not be reached; try again.");
    down = false;
    await allow(page);
    await expect(push.locator("[data-browser]").first()).toContainText("this one");
    await expect(push.locator("[data-turn-on]")).toHaveCount(0);
    await expect(push.locator("[data-browser]")).toHaveCount(reached ? 1 : 2);
    await expect(push.getByRole("alert")).toHaveCount(reached ? 0 : 1);
  });
}

test("ticks not sent yet go out as the page is put away", async ({ page }) => {
  const sent: string[][] = [];
  await open(page, SETTINGS_STATES["push-on"]!, async () => {
    await page.addInitScript(() => {
      const held = window as unknown as { outlives: string[] };
      held.outlives = [];
      const ask = window.fetch.bind(window);
      window.fetch = ((path: RequestInfo, init?: RequestInit) => {
        if (init?.keepalive) held.outlives.push(String(init.body));
        return ask(path, init);
      }) as typeof fetch;
    });
    // The first is never answered, so the second still waits for it.
    await page.route((url) => url.pathname === "/api/v2/push/preferences", (route) => void sent.push(route.request().postDataJSON().off));
  });
  const kinds = page.locator("[data-what-pushes]");
  await kinds.locator("[data-kind='look'] label").click();
  await kinds.locator("[data-kind='merge'] label").click();
  await expect.poll(() => sent).toEqual([["conflict", "look"]]);
  // A phone may end a page in the background without another word, so hidden is when it must go.
  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await expect.poll(() => sent).toEqual([["conflict", "look"], ["conflict", "look", "merge"]]);
  // Both arrive also when the page is gone by then.
  expect(await page.evaluate(() => (window as unknown as { outlives: string[] }).outlives.length)).toBe(2);
});

test("what went out as the page was put away stays kept when the page lives on", async ({ page }) => {
  const sent: string[][] = [];
  const answers: (() => void)[] = [];
  await open(page, SETTINGS_STATES["push-on"]!, () =>
    page.route((url) => url.pathname === "/api/v2/push/preferences", async (route) => {
      const { off } = route.request().postDataJSON();
      sent.push(off);
      await new Promise<void>((done) => void answers.push(done));
      return route.fulfill({ json: { off } });
    }).then(() => {}),
  );
  const kinds = page.locator("[data-what-pushes]");
  for (const kind of ["look", "merge", "accept"]) await kinds.locator(`[data-kind='${kind}'] label`).click();
  await expect.poll(() => sent.length).toBe(1);
  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  const all = ["conflict", "look", "merge", "accept"];
  await expect.poll(() => sent).toEqual([["conflict", "look"], all]);
  // The host answers the first; what waits goes on only after the early list, and never as less.
  const first = page.waitForResponse((r) => r.url().endsWith("/api/v2/push/preferences"));
  answers[0]!();
  await (await first).finished();
  await page.evaluate(() => new Promise((done) => setTimeout(() => requestAnimationFrame(done))));
  expect(sent).toHaveLength(2);
  answers[1]!();
  await expect.poll(() => sent).toEqual([["conflict", "look"], all, all]);
  answers[2]!();
  for (const kind of all) await expect(kinds.locator(`[data-kind='${kind}'] input`)).not.toBeChecked();
});

test("each tick is newer to the host than those before it, also after leaving the settings and coming back", async ({ page }) => {
  const turns: { page: string; n: number }[] = [];
  await open(page, SETTINGS_STATES["push-on"]!, () =>
    page.route((url) => url.pathname === "/api/v2/push/preferences", (route) => {
      turns.push(route.request().postDataJSON().turn);
      return route.fallback();
    }).then(() => {}),
  );
  const tick = async (kind: string) => {
    const kept = page.waitForResponse((r) => r.url().endsWith("/api/v2/push/preferences"));
    await page.locator(`[data-what-pushes] [data-kind='${kind}'] label`).click();
    await (await kept).finished();
  };
  await tick("look");
  await tick("merge");
  await page.locator("a[href='/']:visible").first().click();
  await expect(page).toHaveURL((url) => url.pathname === "/");
  await page.goBack();
  await expect(page).toHaveURL((url) => url.pathname === "/settings");
  await settled(page, false);
  await tick("accept");
  expect(turns).toHaveLength(3);
  expect(turns[1]!.page, "one page's saves are told apart by their number").toBe(turns[0]!.page);
  // The host passes over a save whose number is not above the last one of the same page.
  const last = new Map<string, number>();
  for (const { page: name, n } of turns) {
    expect(n, `${name} in ${JSON.stringify(turns)}`).toBeGreaterThan(last.get(name) ?? 0);
    last.set(name, n);
  }
});

test("a tick that waits goes out as a link leaves the settings, shows after coming back, and is older than the next one", async ({ page }) => {
  const world = SETTINGS_STATES["push-on"]!;
  let off = world.push!.off;
  await open(page, world, async () => {
    // Playwright hears nothing of what a page sends while it is left, so the page notes it itself.
    await page.addInitScript(() => {
      const ask = window.fetch.bind(window);
      window.fetch = ((path: RequestInfo, init?: RequestInit) => {
        if (path === "/api/v2/push/preferences") {
          const sent = JSON.parse(sessionStorage.getItem("sent") ?? "[]") as object[];
          sessionStorage.setItem("sent", JSON.stringify([...sent, { ...JSON.parse(String(init?.body)), outlives: init?.keepalive }]));
        }
        return ask(path, init);
      }) as typeof fetch;
    });
    await page.route((url) => url.pathname === "/api/v2/push", (route) => route.fulfill({ json: { ...world.push, off } }));
    // The first is never answered, so the second still waits for it as the page is left.
    await page.route((url) => url.pathname === "/api/v2/push/preferences", () => {});
  });
  type Save = { off: AskKind[]; turn: { page: string; n: number; after: string[] }; outlives: boolean };
  const sent = () => page.evaluate(() => JSON.parse(sessionStorage.getItem("sent") ?? "[]") as Save[]);
  const kinds = page.locator("[data-what-pushes]");
  await kinds.locator("[data-kind='look'] label").click();
  await kinds.locator("[data-kind='merge'] label").click();
  expect((await sent()).map((save) => save.off)).toEqual([["conflict", "look"]]);
  await page.locator("a[href='/']:visible").first().click();
  await expect(page).toHaveURL((url) => url.pathname === "/");
  const saves = await sent();
  expect(saves.map((save) => save.off)).toEqual([["conflict", "look"], ["conflict", "look", "merge"]]);
  expect(saves.every((save) => save.outlives), "each arrives though the page is gone").toBe(true);
  // The host keeps the last one, also when the first arrives after it.
  const { page: left, n } = saves[0]!.turn;
  expect(saves[1]!.turn).toEqual({ page: left, n: n + 1, after: [] });
  off = saves[1]!.off;
  await page.goBack();
  await expect(page).toHaveURL((url) => url.pathname === "/settings");
  await settled(page, false);
  for (const kind of ["look", "merge"]) await expect(kinds.locator(`[data-kind='${kind}'] input`)).not.toBeChecked();
  // Neither was answered, so the next one says that both come too late from here on.
  await kinds.locator("[data-kind='accept'] label").click();
  const next = (await sent())[2]!;
  expect(next.off).toEqual(["conflict", "look", "merge", "accept"]);
  expect(next.turn).toEqual({ page: expect.not.stringMatching(left), n: 1, after: [left] });
});

test("a tick sent once more as a link leaves the settings is older than the next one, though the host answered it before", async ({ page }) => {
  const turns: { page: string; n: number; after: string[] }[] = [];
  await open(page, SETTINGS_STATES["push-on"]!, async () => {
    await page.route((url) => url.pathname === "/api/v2/push/preferences", (route) => {
      const { off, turn } = route.request().postDataJSON();
      turns.push(turn);
      // The first is never answered, so the tick after it waits for as long as the page lives.
      return turns.length > 1 ? route.fulfill({ json: { off } }) : undefined;
    });
  });
  const kinds = page.locator("[data-what-pushes]");
  await kinds.locator("[data-kind='look'] label").click();
  await kinds.locator("[data-kind='merge'] label").click();
  await expect.poll(() => turns.length).toBe(1);
  // Seen again after another tab was, the page has an answer to the last save it sent.
  const answered = page.waitForResponse((r) => r.url().endsWith("/api/v2/push/preferences"));
  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    document.dispatchEvent(new Event("visibilitychange"));
    delete (document as { visibilityState?: string }).visibilityState;
  });
  await (await answered).finished();
  await page.evaluate(() => new Promise((done) => setTimeout(() => requestAnimationFrame(done))));
  await page.locator("a[href='/']:visible").first().click();
  await expect(page).toHaveURL((url) => url.pathname === "/");
  await page.goBack();
  await expect(page).toHaveURL((url) => url.pathname === "/settings");
  await settled(page, false);
  await kinds.locator("[data-kind='accept'] label").click();
  await expect.poll(() => turns.at(-1)).toEqual({ page: expect.not.stringMatching(turns[0]!.page), n: 1, after: [turns[0]!.page] });
});

test("ticks that change nothing still lead to signing in again once the sign in ended", async ({ page }) => {
  let ended = false;
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  const refused = () => (ended ? { status: 401, error: "sign in first" } : undefined);
  await open(page, SETTINGS_STATES["push-on"]!, async () => {
    await meanwhile(page, "/api/v2/settings", refused);
    await page.route((url) => url.pathname === "/api/v2/push/preferences", async (route) => {
      if (ended) return route.fulfill({ status: 401, json: { error: "sign in first" } });
      await held;
      ended = true;
      return route.fallback();
    });
  });
  const kinds = page.locator("[data-what-pushes]");
  await kinds.locator("[data-kind='merge'] label").click();
  // Off and on again while the first waits: together they ask for what the host keeps already.
  await kinds.locator("[data-kind='look'] label").click();
  await kinds.locator("[data-kind='look'] label").click();
  answer();
  await expect(page.getByText("Sign in to see your settings.")).toBeVisible();
});

test("a tick that worked though its answer got lost hides no refusal before it, and says nothing later", async ({ page }) => {
  const world = SETTINGS_STATES["push-on"]!;
  let off = world.push!.off;
  let down = false;
  let refuse = true;
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await open(page, world, async () => {
    await page.route((url) => url.pathname === "/api/v2/push", (route) => (down ? route.abort() : route.fulfill({ json: { ...world.push, off } })));
    await page.route((url) => url.pathname === "/api/v2/push/preferences", async (route) => {
      if (refuse) {
        refuse = false;
        await held;
        return route.fulfill({ status: 403, json: { error: "not from here" } });
      }
      off = route.request().postDataJSON().off;
      return route.abort();
    });
    await page.route(OFF, (route) => route.abort());
  });
  const kinds = page.locator("[data-what-pushes]");
  const read = () => page.waitForResponse((r) => new URL(r.url()).pathname === "/api/v2/push");
  await kinds.locator("[data-kind='look'] label").click();
  await kinds.locator("[data-kind='merge'] label").click();
  let again = read();
  answer();
  await (await again).finished();
  await page.evaluate(() => new Promise((done) => setTimeout(() => requestAnimationFrame(done))));
  await expect(kinds.locator("[data-kind='look'] input")).toBeChecked();
  await expect(kinds.locator("[data-kind='merge'] input")).not.toBeChecked();
  await expect(kinds.getByRole("alert")).toHaveText("Not from here.");
  // One that worked is over: a list that cannot be read later does not bring its error back.
  again = read();
  await kinds.locator("[data-kind='accept'] label").click();
  await (await again).finished();
  await expect(kinds.getByRole("alert")).toHaveCount(0);
  down = true;
  await page.locator("[data-turn-off]").first().click();
  await expect(kinds).toContainText("What pushes could not be loaded.");
  await expect(kinds.getByRole("alert")).toHaveCount(0);
});

test("a tick that worked after all is no longer called failed once the browsers are read again", async ({ page }) => {
  const world = SETTINGS_STATES["push-stale"]!;
  let off = world.push!.off;
  let down = false;
  await open(page, world, async () => {
    await prompted(page);
    await page.route((url) => url.pathname === "/api/v2/push", (route) => (down ? route.abort() : route.fulfill({ json: { ...world.push, off } })));
    await page.route((url) => url.pathname === "/api/v2/push/preferences", (route) => {
      off = route.request().postDataJSON().off;
      return route.abort();
    });
  });
  const kinds = page.locator("[data-what-pushes]");
  await page.locator("[data-turn-on]").click();
  down = true;
  await kinds.locator("[data-kind='look'] label").click();
  await expect(kinds.getByRole("alert")).toHaveText("The host could not be reached; try again.");
  down = false;
  await allow(page);
  await expect(kinds.locator("[data-kind='look'] input")).not.toBeChecked();
  await expect(kinds.getByRole("alert")).toHaveCount(0);
});

test("a browser can be turned off while this one still asks to show notifications", async ({ page }) => {
  await open(page, SETTINGS_STATES["push-stale"]!, () => prompted(page));
  const push = page.locator("[data-push]");
  await push.locator("[data-turn-on]").click();
  await expect(push.locator("[data-turn-on]")).toBeDisabled();
  const phone = push.locator("[data-browser]", { hasText: "Home screen app" });
  await phone.getByRole("button", { name: "Turn off" }).click();
  await expect(phone).toHaveCount(0);
  // Also the row of the browser this one was, after which it is turned on as if for the first time.
  await push.getByRole("button", { name: "Turn off" }).click();
  await expect(push.locator("[data-browser]")).toHaveCount(0);
  await allow(page);
  await expect(push.locator("[data-browser]")).toContainText("this one");
  await expect(push.locator("[data-turn-on]")).toHaveCount(0);
  await expect(push.getByRole("alert")).toHaveCount(0);
});

test("a share or a CLI that is gone already leaves the page, with nothing to say", async ({ page }) => {
  let settings = SETTINGS_STATES.full!.settings!;
  await open(page, SETTINGS_STATES.full!, async () => {
    await page.route((url) => url.pathname === "/api/v2/settings", (route) => route.fulfill({ json: settings }));
    await meanwhile(page, "/api/v2/shares/a1/revoke", () => ({ status: 404, error: "not found" }));
    await meanwhile(page, "/api/v2/settings/sign-out", () => ({ status: 404, error: "not found" }));
  });
  settings = { ...settings, shares: settings.shares.filter((s) => s.id !== "a1") };
  await page.locator("[data-share='a1']").getByRole("button", { name: "Revoke" }).click();
  await expect(page.locator("[data-share='a1']")).toHaveCount(0);
  settings = { ...settings, clis: settings.clis.filter((c) => c.id !== 2) };
  await page.locator("[data-cli='2']").getByRole("button", { name: "Sign out" }).click();
  await expect(page.locator("[data-cli='2']")).toHaveCount(0);
  await expect(page.getByRole("alert")).toHaveCount(0);
});

const ENDS = [
  { what: "Revoke", path: "/api/v2/shares/a1/revoke", card: "[data-shares]", button: "[data-share='a1'] [data-revoke]", row: "[data-share='a1']" },
  { what: "a CLI's Sign out", path: "/api/v2/settings/sign-out", card: "[data-signed-in]", button: "[data-cli='2'] [data-sign-out-cli]", row: "[data-cli='2']" },
  { what: "Sign out everywhere else", path: "/api/v2/settings/sign-out", card: "[data-signed-in]", button: "[data-sign-out-others]", row: "[data-cli]" },
] as const;

/** The settings once the host took the press of `what`. */
const endedBy = (what: (typeof ENDS)[number]["what"], had: NonNullable<World["settings"]>) => {
  if (what === "Revoke") return { ...had, shares: had.shares.filter((s) => s.id !== "a1") };
  return { ...had, clis: what === "Sign out everywhere else" ? [] : had.clis.filter((c) => c.id !== 2) };
};

for (const end of ENDS) {
  /** Presses `end`, whose answer gets lost, with what the host then says of the settings; the card
   * it is on, how often the host heard the press, and how often the settings were read since. */
  const press = async (page: Page, then: (route: Route, had: NonNullable<World["settings"]>) => Promise<void>) => {
    const had = SETTINGS_STATES.full!.settings!;
    let heard = 0;
    let read = 0;
    await open(page, SETTINGS_STATES.full!, async () => {
      await page.route((url) => url.pathname === "/api/v2/settings", (route) => {
        if (!heard) return route.fulfill({ json: had });
        read += 1;
        return then(route, had);
      });
      await page.route((url) => url.pathname === end.path, (route) => {
        heard += 1;
        return route.abort();
      });
    });
    await page.locator(end.button).click();
    return { card: page.locator(end.card), heard: () => heard, read: () => read };
  };

  test(`${end.what} that worked though its answer got lost goes by what the host lists, and is sent once`, async ({ page }) => {
    const { card, heard } = await press(page, (route, had) => route.fulfill({ json: endedBy(end.what, had) }));
    await expect(page.locator(end.row)).toHaveCount(0);
    if (end.what === "Sign out everywhere else") {
      // Other browsers are not listed, so no list says that they were signed out.
      await expect(card.getByRole("alert")).toHaveText("The host could not be reached; try again.");
      await expect(page.locator(end.button)).toBeEnabled();
    } else await expect(page.getByRole("alert")).toHaveCount(0);
    expect(heard()).toBe(1);
  });

  for (const [how, then] of [
    ["the host still lists it", (route: Route, had: object) => route.fulfill({ json: had })],
    ["the host stays out of reach", (route: Route) => route.abort()],
  ] as const) {
    test(`${end.what} whose answer got lost says so while ${how}, and the page stands`, async ({ page }) => {
      const { card, heard, read } = await press(page, then);
      await expect(card.getByRole("alert")).toHaveText("The host could not be reached; try again.");
      await expect(page.locator(end.row).first()).toBeVisible();
      await expect(page.locator(end.button)).toBeEnabled();
      expect(read()).toBe(1);
      expect(heard()).toBe(1);
    });
  }

  test(`${end.what} whose answer got lost as the sign in ended leads to signing in again`, async ({ page }) => {
    const { heard } = await press(page, (route) => route.fulfill({ status: 401, json: { error: "sign in first" } }));
    await expect(page.getByText("Sign in to see your settings.")).toBeVisible();
    expect(heard()).toBe(1);
  });
}

for (const [what, path] of [
  ["the browsers", "/api/v2/push"],
  ["the host's key", "/api/v2/push/key"],
] as const) {
  test(`notifications whose load failed (${what}) say so, and Try again loads them`, async ({ page }) => {
    let down = true;
    await open(page, SETTINGS_STATES.full!, () => meanwhile(page, path, () => (down ? { status: 500, error: "the proof host failed; try again" } : undefined)));
    await expect(page.locator("[data-next-step]")).toContainText("Your notifications could not be loaded.");
    const push = page.locator("[data-push]");
    const again = push.getByRole("button", { name: "Try again" });
    await expect(again).toBeVisible();
    await expect(push.getByRole("button", { name: /Turn on push here/ })).toHaveCount(0);
    // The rest of the page stands.
    await expect(page.locator("[data-signed-in]")).toBeVisible();
    down = false;
    await again.focus();
    await page.keyboard.press("Enter");
    await expect(push.getByRole("button", { name: /Turn on push here/ })).toBeVisible();
    await expect(page.locator("[data-next-step]")).toHaveCount(0);
    // The button that was pressed is gone, so the focus stays on its card.
    await expect(push).toBeFocused();
  });
}

test("Try again that fails again says so each time, and keeps the focus on its button", async ({ page }) => {
  await open(page, SETTINGS_STATES.full!, () => meanwhile(page, "/api/v2/push", () => ({ status: 500, error: "the proof host failed; try again" })));
  const failed = page.locator("[data-push-failed]");
  await expect(failed).toContainText("Your browsers could not be loaded.");
  const again = failed.getByRole("button", { name: "Try again" });
  await again.focus();
  await page.keyboard.press("Enter");
  await expect(failed).toContainText("Still not loaded. Try again in a moment.");
  await expect(again).toBeFocused();
});

test("Try again after the sign in ended leads to signing in again", async ({ page }) => {
  let ended = false;
  await open(page, SETTINGS_STATES.full!, async () => {
    await meanwhile(page, "/api/v2/push", () => (ended ? { status: 401, error: "sign in first" } : { status: 500, error: "the proof host failed; try again" }));
    await meanwhile(page, "/api/v2/settings", () => (ended ? { status: 401, error: "sign in first" } : undefined));
  });
  const again = page.locator("[data-push]").getByRole("button", { name: "Try again" });
  await expect(again).toBeVisible();
  ended = true;
  await again.click();
  await expect(page.getByText("Sign in to see your settings.")).toBeVisible();
});

test("Try again that loads while Jump is open leaves the focus in Jump", async ({ page }) => {
  let down = true;
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await open(page, SETTINGS_STATES.full!, async () => {
    await page.route(
      (url) => url.pathname === "/api/v2/push",
      async (route) => {
        if (down) return route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } });
        await held;
        return route.fallback();
      },
    );
  });
  const push = page.locator("[data-push]");
  const again = push.getByRole("button", { name: "Try again" });
  await expect(again).toBeVisible();
  down = false;
  await again.click();
  await page.keyboard.press("/");
  const field = page.getByRole("combobox");
  await expect(field).toBeFocused();
  answer();
  await expect(push.locator("[data-no-browsers]")).toHaveCount(1);
  await expect(push.locator("[data-push-failed]")).toHaveCount(0);
  await expect(field).toBeFocused();
  // The button Jump was opened from is gone, so closing it leads to the card.
  await page.keyboard.press("Escape");
  await expect(push).toBeFocused();
});

test("a press that takes its own button away keeps the focus on its card", async ({ page }) => {
  let settings = SETTINGS_STATES["push-stale"]!.settings!;
  await open(page, SETTINGS_STATES["push-stale"]!, async () => {
    await page.route((url) => url.pathname === "/api/v2/settings", (route) => route.fulfill({ json: settings }));
    await page.route((url) => /^\/api\/v2\/(shares\/a1\/revoke|settings\/sign-out)$/.test(url.pathname), (route) => route.fulfill({ json: {} }));
  });
  const push = page.locator("[data-push]");
  await push.locator("[data-turn-on]").focus();
  await page.keyboard.press("Enter");
  await expect(push.locator("[data-turn-on]")).toHaveCount(0);
  await expect(push).toBeFocused();
  const phone = push.locator("[data-browser]", { hasText: "Home screen app" });
  await phone.getByRole("button", { name: "Turn off" }).focus();
  await page.keyboard.press("Enter");
  await expect(phone).toHaveCount(0);
  await expect(push).toBeFocused();
  settings = { ...settings, shares: settings.shares.filter((s) => s.id !== "a1") };
  await page.locator("[data-share='a1']").getByRole("button", { name: "Revoke" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-share='a1']")).toHaveCount(0);
  await expect(page.locator("[data-shares]")).toBeFocused();
  settings = { ...settings, clis: settings.clis.filter((c) => c.id !== 2) };
  await page.locator("[data-cli='2']").getByRole("button", { name: "Sign out" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-cli='2']")).toHaveCount(0);
  await expect(page.locator("[data-signed-in]")).toBeFocused();
});

test("a card that takes the focus says its name", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES.full!);
  await expect(page.locator("[data-push]")).toHaveAccessibleName("Push to your browsers");
  await expect(page.locator("[data-signed-in]")).toHaveAccessibleName("Signed in places");
  await expect(page.locator("[data-shares]")).toHaveAccessibleName("Shares you made");
});

test("the keys P and T keep the focus where the button they press was", async ({ page }) => {
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await open(page, SETTINGS_STATES["push-stale"]!, async () => {
    await page.route(
      (url) => url.pathname === "/api/v2/push/test",
      async (route) => {
        await held;
        return route.fallback();
      },
    );
  });
  const push = page.locator("[data-push]");
  await push.locator("[data-turn-on]").focus();
  await page.keyboard.press("p");
  await expect(push.locator("[data-turn-on]")).toHaveCount(0);
  await expect(push).toBeFocused();
  // Send a test stays, so it has the focus again once it can be pressed.
  const test = push.locator("[data-send-test]");
  await test.focus();
  await page.keyboard.press("t");
  await expect(test).toBeDisabled();
  await expect(test).not.toBeFocused();
  answer();
  await expect(push.locator("[data-test-said]")).toBeVisible();
  await expect(test).toBeFocused();
});

test("a key pressed with nothing in focus leaves it so", async ({ page }) => {
  await show(page, "/settings", SETTINGS_STATES["push-on"]!);
  await page.keyboard.press("t");
  await expect(page.locator("[data-test-said]")).toBeVisible();
  await expect(page.locator("[data-send-test]")).toBeEnabled();
  expect(await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => done(document.activeElement?.tagName))))).toBe("BODY");
});

test("a test push that finds the last browser gone leaves the focus on the card", async ({ page }) => {
  const world = SETTINGS_STATES["push-on"]!;
  let browsers = world.push!.browsers.slice(1);
  await open(page, world, async () => {
    await page.route((url) => url.pathname === "/api/v2/push", (route) => route.fulfill({ json: { ...world.push, browsers } }));
    await page.route((url) => url.pathname === "/api/v2/push/test", (route) => {
      browsers = [];
      return route.fulfill({ json: { sent: 0, gone: 1, failed: 0 } });
    });
  });
  const push = page.locator("[data-push]");
  await push.locator("[data-send-test]").focus();
  await page.keyboard.press("Enter");
  await expect(push.locator("[data-send-test]")).toHaveCount(0);
  await expect(push).toBeFocused();
});

test("Turn on push here waits while Turn off is still at work in this browser", async ({ page }) => {
  await serve(page, SETTINGS_STATES["push-on"]!);
  await page.goto("/settings");
  await settled(page, false);
  // The browser takes its time to forget its push.
  await page.evaluate(async () => {
    const held = window as unknown as { forget: () => void };
    const waits = new Promise<void>((done) => (held.forget = done));
    const subscription = (await (await navigator.serviceWorker.getRegistration("/"))!.pushManager.getSubscription())!;
    const forget = subscription.unsubscribe.bind(subscription);
    subscription.unsubscribe = async () => {
      await waits;
      return forget();
    };
  });
  const push = page.locator("[data-push]");
  await push.locator("[data-browser]").first().getByRole("button", { name: "Turn off" }).click();
  const on = push.locator("[data-turn-on]");
  await expect(on).toBeVisible();
  await expect(on).toBeDisabled();
  await page.evaluate(() => (window as unknown as { forget: () => void }).forget());
  await expect(on).toBeEnabled();
});

test("Turn off that the host refused leaves push on here, so nothing is left behind", async ({ page }) => {
  await serve(page, SETTINGS_STATES["push-on"]!);
  await page.route(OFF, (route) => route.fulfill({ status: 500, json: { error: "the proof host failed; try again" } }));
  await page.goto("/settings");
  await settled(page, false);
  const push = page.locator("[data-push]");
  const mine = push.locator("[data-browser]").first();
  await expect(mine).toContainText("this one");
  await mine.getByRole("button", { name: "Turn off" }).click();
  await expect(push.getByRole("alert")).toHaveText("The proof host failed; try again.");
  await expect(mine).toContainText("this one");
  await expect(mine.getByRole("button", { name: "Turn off" })).toBeFocused();
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toHaveCount(0);
  // The browser itself still takes pushes, as the row says, and Turn off can be pressed again.
  expect(await page.evaluate(async () => (await (await navigator.serviceWorker.getRegistration("/"))?.pushManager.getSubscription()) != null)).toBe(true);
  await page.unroute(OFF);
  await mine.getByRole("button", { name: "Turn off" }).click();
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toBeVisible();
  await expect(push.getByRole("alert")).toHaveCount(0);
});

test("Turn off whose answer got lost goes by what the host says is on", async ({ page }) => {
  await serve(page, SETTINGS_STATES["push-on"]!);
  // The host turns it off, but its answer never arrives.
  await page.route(OFF, async (route) => {
    const list = SETTINGS_STATES["push-on"]!.push!;
    await page.route((url) => url.pathname === "/api/v2/push", (again) => again.fulfill({ json: { ...list, browsers: list.browsers.slice(1) } }));
    await route.abort();
  });
  await page.goto("/settings");
  await settled(page, false);
  const push = page.locator("[data-push]");
  await push.locator("[data-browser]").first().getByRole("button", { name: "Turn off" }).click();
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toBeVisible();
  await expect(push.locator("[data-browser]")).toHaveCount(1);
  await expect(push.getByRole("alert")).toHaveCount(0);
});

test("Turn off while the host cannot be reached says so, until trying again finds it", async ({ page }) => {
  let down = false;
  await serve(page, SETTINGS_STATES["push-on"]!);
  await page.route(OFF, (route) => route.abort());
  await page.route((url) => url.pathname === "/api/v2/push", (route) => (down ? route.abort() : route.fallback()));
  await page.goto("/settings");
  await settled(page, false);
  const push = page.locator("[data-push]");
  down = true;
  await push.locator("[data-browser]").first().getByRole("button", { name: "Turn off" }).click();
  await expect(push.locator("[data-push-failed]")).toBeVisible();
  await expect(push.getByRole("alert")).toHaveText("The host could not be reached; try again.");
  down = false;
  await push.getByRole("button", { name: "Try again" }).click();
  // Push is still on here, with nothing left to say of the press before.
  await expect(push.locator("[data-browser]").first()).toContainText("this one");
  await expect(push.getByRole("alert")).toHaveCount(0);
});

test("settings that could not be loaded say how trying again went", async ({ page }) => {
  let down = true;
  await open(page, SETTINGS_STATES.full!, () => meanwhile(page, "/api/v2/settings", () => (down ? { status: 500, error: "the proof host failed; try again" } : undefined)));
  const failed = page.locator("[data-fill]");
  await expect(failed).toContainText("Your settings could not be loaded.");
  const again = failed.getByRole("button", { name: "Try again" });
  await again.focus();
  await page.keyboard.press("Enter");
  await expect(failed.getByRole("status")).toHaveText("Still not loaded. Try again in a moment.");
  await expect(again).toBeFocused();
  down = false;
  await page.keyboard.press("Enter");
  await expect(page.locator("[data-signed-in]")).toBeVisible();
  // The button went with what failed, so the keyboard goes on from the head of the page.
  await expect(page.getByRole("heading", { name: "Your settings" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.locator("[data-signed-in]").getByRole("link", { name: "Sign out" })).toBeFocused();
});

test("trying the settings again once the sign in ended keeps the keyboard beside Sign in", async ({ page }) => {
  let answer = { status: 500, error: "the proof host failed; try again" };
  await open(page, SETTINGS_STATES.full!, () => meanwhile(page, "/api/v2/settings", () => answer));
  await page.locator("[data-fill]").getByRole("button", { name: "Try again" }).focus();
  answer = { status: 401, error: "sign in first" };
  await page.keyboard.press("Enter");
  await expect(page.getByText("Sign in to see your settings.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Your settings" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("link", { name: "Sign in" })).toBeFocused();
});

test("notifications blocked for the site say how to allow them, and notice when they are", async ({ page }) => {
  await pushIn(page, HERE_ENDPOINT, false);
  await page.addInitScript(() => {
    Object.defineProperty(Notification, "permission", { configurable: true, get: () => (window as unknown as { allowed?: boolean }).allowed ? "granted" : "denied" });
  });
  await show(page, "/settings", SETTINGS_STATES.full!);
  const push = page.locator("[data-push]");
  await expect(push.locator("[data-why]")).toContainText("Allow them in this browser's site settings");
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toHaveCount(0);
  await page.evaluate(() => {
    (window as unknown as { allowed: boolean }).allowed = true;
    window.dispatchEvent(new Event("focus"));
  });
  await expect(push.getByRole("button", { name: /Turn on push here/ })).toBeVisible();
  await expect(push.locator("[data-why]")).toHaveCount(0);
});

test("a write that failed says so beside its own button, in view", async ({ page }) => {
  await open(page, SETTINGS_STATES["push-on"]!, () => meanwhile(page, "/api/v2/push/test", () => ({ status: 500, error: "the proof host failed; try again" })));
  const push = page.locator("[data-push]");
  await push.getByRole("button", { name: /Send a test/ }).click();
  await expect(push.getByRole("alert")).toHaveText("The proof host failed; try again.");
  await inView(push.getByRole("alert"));
  // The page still holds everything else.
  await expect(page.locator("[data-signed-in]")).toBeVisible();
});

test("a sign in that ended while the page was open leads to signing in again", async ({ page }) => {
  let ended = false;
  const refused = () => (ended ? { status: 401, error: "sign in first" } : undefined);
  await open(page, SETTINGS_STATES["push-on"]!, async () => {
    await meanwhile(page, "/api/v2/push/test", refused);
    await meanwhile(page, "/api/v2/settings", refused);
  });
  ended = true;
  await page.keyboard.press("t");
  await expect(page.getByText("Sign in to see your settings.")).toBeVisible();
  await expect(page.getByRole("link", { name: "Sign in" })).toHaveAttribute("href", "/login?next=%2Fsettings");
});

test("Jump offers a sign in and no works once the settings say the sign in ended", async ({ page }) => {
  let ended = false;
  await open(page, SETTINGS_STATES["push-on"]!, () => meanwhile(page, "/api/v2/settings", () => (ended ? { status: 401, error: "sign in first" } : undefined)));
  const theirs = page.getByRole("option", { name: /(Work|Repository)$/ });
  const signIn = page.getByRole("option", { name: /^Sign in\b/ });
  await page.keyboard.press("/");
  await expect(theirs).not.toHaveCount(0);
  await expect(signIn).toHaveCount(0);
  await page.keyboard.press("Escape");
  ended = true;
  // The CLI is gone already, so the settings are read again, and only that read says it.
  await page.route((url) => url.pathname === "/api/v2/settings/sign-out", (route) => route.fulfill({ status: 404, json: { error: "no such sign in" } }));
  await page.locator("[data-sign-out-cli]").first().click();
  await expect(page.getByText("Sign in to see your settings.")).toBeVisible();
  await page.keyboard.press("/");
  await expect(signIn).toHaveCount(1);
  await expect(theirs).toHaveCount(0);
});

test("what the host said of the person before the sign in ended brings no works back to Jump", async ({ page }) => {
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await open(page, SETTINGS_STATES.full!, async () => {
    await meanwhile(page, "/api/v2/settings", () => ({ status: 401, error: "sign in first" }));
    await page.route((url) => url.pathname === "/api/v2/home", async (route) => {
      await held;
      return route.fallback();
    });
  });
  await expect(page.getByText("Sign in to see your settings.")).toBeVisible();
  const late = page.waitForResponse((r) => new URL(r.url()).pathname === "/api/v2/home");
  answer();
  await (await late).finished();
  // The band names the person once that answer is in.
  await expect(page.locator("[data-me]")).toHaveText("mara");
  await page.keyboard.press("/");
  await expect(page.getByRole("option", { name: /^Sign in\b/ })).toHaveCount(1);
  await expect(page.getByRole("option", { name: /(Work|Repository)$/ })).toHaveCount(0);
});

for (const { what, press } of [
  { what: "a test push", press: (page: Page) => page.keyboard.press("t") },
  { what: "a sign out", press: (page: Page) => page.locator("[data-sign-out-cli]").first().click() },
]) {
  test(`Jump drops the works once ${what} says the sign in ended, also when the settings cannot be read`, async ({ page }) => {
    let ended = false;
    await open(page, SETTINGS_STATES["push-on"]!, async () => {
      for (const path of ["/api/v2/push/test", "/api/v2/settings/sign-out"]) await meanwhile(page, path, () => ({ status: 401, error: "sign in first" }));
      await meanwhile(page, "/api/v2/settings", () => (ended ? { status: 500, error: "the proof host failed; try again" } : undefined));
    });
    ended = true;
    await press(page);
    await expect(page.getByText("Your settings could not be loaded.")).toBeVisible();
    await page.keyboard.press("/");
    await expect(page.getByRole("option", { name: /^Sign in\b/ })).toHaveCount(1);
    await expect(page.getByRole("option", { name: /(Work|Repository)$/ })).toHaveCount(0);
  });
}

/** Opens the page GitHub sends a person back to after a sign in that did not finish, with what
 * the host puts in it. */
async function sentBack(page: Page, data: object) {
  await page.route(
    (url) => url.pathname === "/callback",
    async (route) => {
      const answer = await route.fetch();
      const html = await answer.text();
      await route.fulfill({ response: answer, status: 400, body: html.replace("</body>", `<script type="application/json" id="data">${JSON.stringify(data)}</script></body>`) });
    },
  );
  await serve(page, { home: "signed-out" });
  await page.goto("/callback?error=access_denied&state=s3cret");
  await settled(page, false);
}

test("a sign in that did not finish says why and starts again, back to where it began", async ({ page }) => {
  await sentBack(page, { kind: "sign-in-failed", why: "you stopped the sign in on GitHub", next: "/seamlezz/site/pull/12" });
  await expect(page.getByRole("heading", { name: "The sign in did not finish" })).toBeVisible();
  await expect(page.getByText("You stopped the sign in on GitHub.")).toBeVisible();
  // What GitHub sent along leaves the address, so a copied link holds none of it.
  await expect(page).toHaveURL((url) => url.pathname === "/callback" && url.search === "");
  const again = page.getByRole("link", { name: "Sign in again" });
  await expect(again).toHaveAttribute("href", "/login?next=%2Fseamlezz%2Fsite%2Fpull%2F12");
  await stills(page, "sign-in/failed");
});

test("settings page: notifications that could not be loaded", async ({ page }) => {
  await open(page, SETTINGS_STATES.full!, () => meanwhile(page, "/api/v2/push", () => ({ status: 500, error: "the proof host failed; try again" })));
  await expect(page.locator("[data-next-step]")).toBeVisible();
  await stills(page, "settings/push-failed");
});
