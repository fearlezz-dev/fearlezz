// The accept of a weaker proof on a work's page: its button only asks, in place, and only Accept in
// that question accepts, exactly what was shown when it was asked. The repository page's Admin asks
// the same way (repository.look.ts).

import { type Page, type Route, type WebSocketRoute, expect, test } from "@playwright/test";
import type { Review, Snapshot, WorkChange } from "../src/proof";
import { BESIDE_ENTER, enterDown, enterUp } from "./enter";
import { serve, settled } from "./host";
import { limits, noted } from "./limits";
import { SPACE_MOVES, holdSpace } from "./space";
import { WORK, WORK_PATH } from "./states";

/** Stills of the window in each theme, once every pencil layer drew at its final size. */
async function stills(page: Page, screen: string) {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  for (const theme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: theme });
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

/** The work's page for an admin, with a weaker proof (run r2): `accepted` is each accept sent and
 * `shown` what each said was shown, which never leave the page, `now` changes the review as the host
 * would, and `yes` goes to Accept itself and presses it. */
async function asking(page: Page) {
  const world = structuredClone(WORK["weaker-proof"]!.world);
  const live = world.live as Extract<typeof world.live, { kind: "snapshot" }> & Snapshot;
  const review = live.review!;
  // Another finished run of the commit, which the review may come to name instead.
  live.runs.push({ ...structuredClone(live.runs[0]!), id: "r3", opened: live.runs[0]!.opened - 60 });
  await serve(page, world);
  // Beside the fake host's own connection, so that a test may drop it; it then opens again.
  let socket: WebSocketRoute;
  await page.routeWebSocket(/\/live\//, (opened) => {
    socket = opened;
    opened.send(JSON.stringify(live));
  });
  await page.goto(WORK_PATH);
  await settled(page, false);
  const accepted: string[] = [];
  const shown: unknown[] = [];
  await page.route("**/accept", (route) => {
    accepted.push(new URL(route.request().url()).pathname);
    shown.push(route.request().postDataJSON());
    return route.fulfill({ status: 201, json: {} });
  });
  let seq = live.seq;
  const tell = (change: WorkChange) => socket.send(JSON.stringify({ kind: "work", seq: ++seq, change }));
  const confirm = page.locator("[data-accept-confirm]");
  return {
    review,
    accepted,
    shown,
    now: (part: Partial<Review>) => tell({ kind: "review", review: { ...review, ...part } }),
    drop: () => socket.close(),
    ask: page.locator("[data-accept]"),
    confirm,
    cancel: confirm.locator("[data-accept-no]"),
    yes: confirm.locator("[data-accept-yes]"),
    card: page.locator("[data-accept-card]"),
  };
}

const ACCEPT = "/api/v2/runs/r2/accept";
/** Long enough for an accept that must not be sent to show. */
const quiet = (page: Page) => page.waitForTimeout(100);

test("the work's page asks before it accepts, on Cancel, and names what would be accepted", async ({ page }) => {
  const { review, accepted, shown, ask, confirm, cancel, yes, card } = await asking(page);
  await ask.click();
  await expect(cancel).toBeFocused();
  await expect(ask).toHaveCount(0);
  await expect(confirm).toHaveAccessibleName("Accept the weaker proof");
  await expect(confirm).toHaveAccessibleDescription(`Accept 2 weaker parts of ${review.head.slice(0, 7)}? Its proof job runs again. tests runs another command, no longer runs on macos no_proof newly says docs/** needs no proof`);
  await expect(confirm.locator("li")).toHaveText(["tests runs another command, no longer runs on macos", "no_proof newly says docs/** needs no proof"]);
  await stills(page, "work/weaker-proof-confirm");
  await quiet(page);
  expect(accepted).toEqual([]);
  await yes.click();
  await expect.poll(() => accepted).toEqual([ACCEPT]);
  expect(shown).toEqual([{ head: review.head, weakened: review.weakened }]);
  await expect(confirm).toHaveCount(0);
  // Taken: until the review says so there is nothing more to ask, so it is never sent twice.
  await expect(card.locator("[data-accept-sent]")).toHaveText("Accepted. Its proof job runs again.");
  await expect(ask).toBeDisabled();
});

test("a held Esc takes the work page's question back and does not leave the page", async ({ page }) => {
  const { accepted, ask, confirm, card } = await asking(page);
  await ask.click();
  for (let i = 0; i < 4; i++) await page.keyboard.down("Escape");
  await page.keyboard.up("Escape");
  await expect(confirm).toHaveCount(0);
  await expect(card).toBeFocused();
  await quiet(page);
  expect(new URL(page.url()).pathname).toBe(WORK_PATH);
  expect(accepted).toEqual([]);
});

for (const key of ["Enter", "Escape"] as const) {
  test(`${key} on Cancel takes the work page's question back and stays on the page`, async ({ page }) => {
    const { accepted, ask, confirm, cancel, card } = await asking(page);
    await ask.press("Enter");
    await expect(cancel).toBeFocused();
    await page.keyboard.press(key);
    await expect(confirm).toHaveCount(0);
    await expect(card).toBeFocused();
    await expect(ask).toBeEnabled();
    await quiet(page);
    expect(accepted).toEqual([]);
    expect(new URL(page.url()).pathname).toBe(WORK_PATH);
  });
}

test("one step back from Cancel is the work page's Accept, whose Enter accepts", async ({ page }) => {
  const { accepted, ask, confirm, cancel, yes, card } = await asking(page);
  await ask.press("Enter");
  await expect(cancel).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(yes).toBeFocused();
  await page.keyboard.press("Enter");
  await expect.poll(() => accepted).toEqual([ACCEPT]);
  await expect(confirm).toHaveCount(0);
  await expect(card).toBeFocused();
});

test("on the work's page Enter with the focus nowhere or on another button accepts nothing", async ({ page }) => {
  const { accepted, ask, confirm } = await asking(page);
  await ask.click();
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("Enter");
  const change = page.locator("[data-show-change]").first();
  await change.press("Enter");
  await expect(change).toHaveAttribute("aria-expanded", "true");
  await quiet(page);
  expect(accepted).toEqual([]);
  await expect(confirm).toHaveCount(1);
});

test("a held Enter on the work's page asks and never confirms, and a new press does", async ({ page }) => {
  const { accepted, ask, confirm, yes } = await asking(page);
  await ask.focus();
  // Down again without coming up is the key repeating, as a held one does.
  await page.keyboard.down("Enter");
  await expect(confirm).toHaveCount(1);
  for (let i = 0; i < 3; i++) await page.keyboard.down("Enter");
  await yes.focus();
  for (let i = 0; i < 3; i++) await page.keyboard.down("Enter");
  await quiet(page);
  expect(accepted).toEqual([]);
  await expect(confirm).toHaveCount(1);
  await page.keyboard.up("Enter");
  await page.keyboard.press("Enter");
  await expect.poll(() => accepted).toEqual([ACCEPT]);
});

for (const [how, letGoOn] of Object.entries(SPACE_MOVES)) {
  test(`Space held on Cancel and let go on the work page's Accept, by ${how}, accepts nothing, and a new press does`, async ({ page }) => {
    const { review, accepted, shown, ask, confirm, cancel, yes } = await asking(page);
    await ask.press("Space");
    await expect(cancel).toBeFocused();
    await letGoOn(page, yes);
    // An accept would have ended the question at once.
    await expect(confirm).toHaveCount(1);
    await expect(yes).toBeFocused();
    // A press of its own accepts once, also held, as it is let go.
    await holdSpace(page);
    await expect(confirm).toHaveCount(1);
    expect(accepted).toEqual([]);
    await page.keyboard.up("Space");
    await expect(confirm).toHaveCount(0);
    await expect.poll(() => accepted).toEqual([ACCEPT]);
    expect(shown).toEqual([{ head: review.head, weakened: review.weakened }]);
  });
}

test("Space asks on the work's page as it is let go, and on Cancel, also held, takes the question back", async ({ page }) => {
  const { accepted, ask, confirm, cancel, card } = await asking(page);
  for (const times of [1, 4]) {
    await ask.focus();
    await holdSpace(page, times);
    await expect(confirm).toHaveCount(0);
    await page.keyboard.up("Space");
    await expect(cancel).toBeFocused();
    await holdSpace(page, times);
    await expect(confirm).toHaveCount(1);
    await page.keyboard.up("Space");
    await expect(confirm).toHaveCount(0);
    await expect(card).toBeFocused();
  }
  expect(accepted).toEqual([]);
});

for (const beside of Object.keys(BESIDE_ENTER) as (keyof typeof BESIDE_ENTER)[]) {
  test(`${beside} and Enter held while the focus comes to the work page's Accept accept nothing, and a new press does`, async ({ page }) => {
    const { accepted, ask, confirm, yes } = await asking(page);
    await ask.click();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await enterDown(page, beside, 2);
    await yes.focus();
    await enterDown(page, beside, 3, true);
    await page.waitForTimeout(100);
    expect(accepted).toEqual([]);
    await expect(confirm).toHaveCount(1);
    await enterUp(page);
    // Pressed on Accept itself it is a yes, as it is on any button.
    await enterDown(page, beside);
    await enterUp(page);
    await expect.poll(() => accepted).toEqual([ACCEPT]);
    await expect(confirm).toHaveCount(0);
  });
}

test("while the work page asks, the foot says Esc cancels, until the question ends", async ({ page, isMobile }) => {
  const { review, now, ask, confirm } = await asking(page);
  const foot = page.locator(".bp-shell-keys");
  const usual = ["S share", "/ jump or run", "Esc overview"];
  const asked = ["S share", "/ jump or run", "Esc cancel"];
  await expect(foot).toBeVisible({ visible: !isMobile });
  await expect(foot.locator("span")).toHaveText(usual);
  await ask.click();
  await expect(confirm).toHaveCount(1);
  await expect(foot.locator("span")).toHaveText(asked);
  await page.keyboard.press("Escape");
  await expect(confirm).toHaveCount(0);
  await expect(foot.locator("span")).toHaveText(usual);
  await ask.click();
  await expect(foot.locator("span")).toHaveText(asked);
  // Other weakenings end the question by themselves.
  now({ weakened: review.weakened.slice(0, 1) });
  await expect(confirm).toHaveCount(0);
  await expect(foot.locator("span")).toHaveText(usual);
});

test("the palette over the work page's question has the keys, and the question stays", async ({ page }) => {
  const { accepted, ask, confirm, yes } = await asking(page);
  await ask.click();
  await yes.focus();
  await page.keyboard.press("/");
  const palette = page.getByRole("dialog");
  await expect(palette).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(palette).toHaveCount(0);
  await expect(confirm).toHaveCount(1);
  await quiet(page);
  expect(accepted).toEqual([]);
});

// Each part of what an accept is of may change by itself while it is asked about.
for (const [name, part] of [
  ["a newer commit", { head: "b".repeat(40) }],
  ["other weakenings", { weakened: [{ check: "clippy", hows: ["is turned off"] }] }],
  ["the same parts weakened otherwise", { weakened: [{ check: "tests", hows: ["it runs another command"], was: "a", now: "b" }] }],
  ["another run to accept", { to_accept: "r3" }],
  ["no run to accept", { to_accept: null }],
  ["an accept another admin gave", { accept: { head: "", weakened: [], by: "mara", at: 0 } }],
] satisfies [string, Partial<Review>][]) {
  test(`${name} ends the work page's question, and Enter accepts nothing`, async ({ page }) => {
    const { review, accepted, now, ask, confirm, yes } = await asking(page);
    await ask.click();
    await yes.focus();
    now("accept" in part ? { accept: { ...part.accept, head: review.head, weakened: review.weakened } } : part);
    await expect(confirm).toHaveCount(0);
    // The focus its button had stays in the page.
    await expect(page.locator("body")).not.toBeFocused();
    await page.keyboard.press("Enter");
    await quiet(page);
    expect(accepted).toEqual([]);
    // It does not come back with the proof it was about.
    now({});
    await expect(ask).toBeEnabled();
    await expect(confirm).toHaveCount(0);
  });
}

test("a review that says the same proof again keeps the work page's question", async ({ page }) => {
  const { accepted, now, ask, confirm, cancel, yes } = await asking(page);
  await ask.click();
  now({ conflict: "release" });
  await expect(page.locator("[data-conflict]").first()).toBeVisible();
  await expect(confirm).toHaveCount(1);
  await expect(cancel).toBeFocused();
  await yes.click();
  await expect.poll(() => accepted).toEqual([ACCEPT]);
});

test("a live connection that drops ends the work page's question", async ({ page }) => {
  const { accepted, drop, ask, confirm, yes, card } = await asking(page);
  await ask.click();
  await yes.focus();
  drop();
  await expect(confirm).toHaveCount(0);
  await expect(card).toBeFocused();
  await page.keyboard.press("Enter");
  await quiet(page);
  expect(accepted).toEqual([]);
});

// Who looks may have signed out, or lost the role, elsewhere: coming back to the page asks again.
for (const [name, answer, stays] of [
  ["signed out", { json: { login: null } }, false],
  ["no longer an admin", { json: { login: "mara", role: "write" } }, false],
  ["not known since the host does not answer", { status: 500, json: { error: "the proof host failed; try again" } }, true],
] as const) {
  test(`a person who is ${name} is asked to accept nothing on the work's page`, async ({ page }) => {
    const { accepted, ask, confirm, cancel } = await asking(page);
    await ask.click();
    await expect(cancel).toBeFocused();
    await page.route("**/api/v2/viewer/**", (route) => route.fulfill(answer));
    await page.evaluate(() => window.dispatchEvent(new Event("focus")));
    await expect(confirm).toHaveCount(0);
    await expect(ask).toHaveCount(stays ? 1 : 0);
    await expect(page.locator("body")).not.toBeFocused();
    await page.keyboard.press("Enter");
    await quiet(page);
    expect(accepted).toEqual([]);
  });
}

test("the host is asked who looks as the work page's question opens", async ({ page }) => {
  const { accepted, ask, confirm } = await asking(page);
  await page.route("**/api/v2/viewer/**", (route) => route.fulfill({ json: { login: null } }));
  await ask.click();
  await expect(confirm).toHaveCount(0);
  await expect(ask).toHaveCount(0);
  await quiet(page);
  expect(accepted).toEqual([]);
});

test("the host is asked who looks again while the work page's question stays open", async ({ page }) => {
  const { ask, confirm } = await asking(page);
  // The question's timer of 20 seconds runs when the test says so.
  await page.evaluate(() => {
    const real = window.setInterval.bind(window);
    const due: (() => void)[] = [];
    window.setInterval = ((run: () => void, every?: number) => (every === 20_000 ? due.push(run) : real(run, every))) as typeof window.setInterval;
    Object.assign(window, { passTwentySeconds: () => due.forEach((run) => run()) });
  });
  const opened = page.waitForResponse("**/api/v2/viewer/**");
  await ask.click();
  await opened;
  await expect(confirm).toHaveCount(1);
  await page.route("**/api/v2/viewer/**", (route) => route.fulfill({ json: { login: "jonas", role: "write" } }));
  await quiet(page);
  await expect(confirm).toHaveCount(1);
  await page.evaluate(() => (window as unknown as { passTwentySeconds: () => void }).passTwentySeconds());
  await expect(confirm).toHaveCount(0);
  await expect(ask).toHaveCount(0);
});

/** Holds each time the host is asked who looks, until the test answers it: `asked` are those so far, and
 * `back` comes back to the page, which asks once more. */
async function heldLooks(page: Page) {
  const asked: Route[] = [];
  await page.route("**/api/v2/viewer/**", (route) => void asked.push(route));
  const come = async (does: () => Promise<unknown>) => {
    const before = asked.length;
    await does();
    await expect.poll(() => asked.length).toBe(before + 1);
    return asked[before]!;
  };
  return { asks: come, back: () => come(() => page.evaluate(() => window.dispatchEvent(new Event("focus")))) };
}

const ADMIN_LOOKS = { json: { login: "mara", role: "admin" } };
const WRITER_LOOKS = { json: { login: "mara", role: "write" } };
const FAILS = { status: 500, json: { error: "the proof host failed; try again" } };
/** How long the page waits for the host to say again who looks. */
const LOOK_MS = 10_000;

// Answers may come in another order than the page asked for them: the last one asked for is true.
test("an older answer that comes after the role was lost gives the work page's accept to nobody", async ({ page }) => {
  const { accepted, ask, confirm, card } = await asking(page);
  const { asks, back } = await heldLooks(page);
  const older = await asks(() => ask.click());
  const newer = await back();
  await newer.fulfill(WRITER_LOOKS);
  await expect(confirm).toHaveCount(0);
  await expect(card.locator("[data-cannot]")).toHaveText("Needs an admin.");
  await older.fulfill(ADMIN_LOOKS);
  await quiet(page);
  await expect(ask).toHaveCount(0);
  await expect(confirm).toHaveCount(0);
  await page.keyboard.press("Enter");
  await quiet(page);
  expect(accepted).toEqual([]);
});

for (const [name, late] of [
  ["says the person is no longer an admin", (older: Route) => older.fulfill(WRITER_LOOKS)],
  ["fails", (older: Route) => older.fulfill(FAILS)],
  ["never comes", undefined],
] as const) {
  for (const newer of ["the same question", "a newer question"] as const) {
    test(`an older answer that ${name} leaves ${newer} of the work's page open once a later one said admin`, async ({ page }) => {
      const { accepted, ask, confirm, cancel, yes } = await asking(page);
      const pass = await limits(page, LOOK_MS);
      const { asks, back } = await heldLooks(page);
      const older = await asks(() => ask.click());
      let later: Route;
      if (newer === "a newer question") {
        await cancel.click();
        await expect(confirm).toHaveCount(0);
        await quiet(page);
        expect(accepted).toEqual([]);
        later = await asks(() => ask.click());
      } else later = await back();
      const said = page.waitForResponse("**/api/v2/viewer/**");
      await later.fulfill(ADMIN_LOOKS);
      await said;
      await quiet(page);
      await (late ? late(older) : pass());
      await quiet(page);
      await expect(confirm).toHaveCount(1);
      expect(accepted).toEqual([]);
      await yes.click();
      await expect.poll(() => accepted).toEqual([ACCEPT]);
    });
  }
}

// A slow host must not show a person who is signed in as signed out.
test("the first look at who looks at a work has no time limit, and one for a question has", async ({ page }) => {
  await serve(page, WORK["weaker-proof"]!.world);
  const set = await noted(page);
  await page.goto(WORK_PATH);
  await settled(page, false);
  const ask = page.locator("[data-accept]");
  await expect(ask).toBeEnabled();
  expect(await set()).toEqual([]);
  await ask.click();
  await expect(page.locator("[data-accept-confirm]")).toHaveCount(1);
  expect(await set()).toEqual([LOOK_MS]);
});

for (const when of ["as the question opens", "while the question stays open"] as const) {
  test(`a host that never says who looks ${when} ends the work page's question`, async ({ page }) => {
    const { accepted, ask, confirm, cancel, yes, card } = await asking(page);
    const pass = await limits(page, LOOK_MS);
    const { asks, back } = await heldLooks(page);
    const first = await asks(() => ask.click());
    if (when === "while the question stays open") {
      const said = page.waitForResponse("**/api/v2/viewer/**");
      await first.fulfill(ADMIN_LOOKS);
      await said;
      await back();
    }
    await yes.focus();
    await quiet(page);
    await expect(confirm).toHaveCount(1);
    await pass();
    await expect(confirm).toHaveCount(0);
    await expect(card).toBeFocused();
    await page.keyboard.press("Enter");
    await quiet(page);
    expect(accepted).toEqual([]);
    // Nobody said the role is lost, so it may be asked anew, and stays once the host answers.
    const again = await asks(() => ask.click());
    await again.fulfill(ADMIN_LOOKS);
    await quiet(page);
    await expect(cancel).toBeFocused();
    expect(accepted).toEqual([]);
  });
}

test("an accept the host refuses says why on the work's page, and may be asked again", async ({ page }) => {
  const { accepted, ask, confirm, yes, card } = await asking(page);
  const why = "this run weakens something else than was shown, so nothing was accepted";
  let refuse = true;
  await page.route("**/accept", (route) => (refuse ? route.fulfill({ status: 409, json: { error: why } }) : route.fallback()));
  await ask.click();
  await yes.click();
  await expect(card.getByRole("alert")).toHaveText(why);
  await expect(ask).toBeEnabled();
  refuse = false;
  await ask.click();
  await expect(card.getByRole("alert")).toHaveCount(0);
  await expect(confirm).toHaveCount(1);
  await yes.click();
  await expect.poll(() => accepted).toEqual([ACCEPT]);
});

test("an accept under way is not asked again on the work's page", async ({ page }) => {
  const { ask, confirm, yes } = await asking(page);
  let answer = () => {};
  const held = new Promise<void>((resolve) => (answer = resolve));
  let sent = 0;
  await page.route("**/accept", async (route) => {
    sent++;
    await held;
    await route.fulfill({ status: 201, json: {} });
  });
  await ask.click();
  await yes.dblclick();
  await expect(confirm).toHaveCount(0);
  await expect(ask).toBeDisabled();
  answer();
  await expect(page.locator("[data-accept-sent]")).toBeVisible();
  expect(sent).toBe(1);
});

// Wherever a second click or tap comes, it never finds Accept: that shares no column with the button
// that asked, also with larger text.
for (const [width, height, text] of [
  [1440, 900, 1], [1280, 500, 1], [1024, 768, 1.4], [901, 700, 1], [721, 600, 1], [720, 600, 1],
  [390, 844, 1.4], [360, 568, 1], [320, 568, 1], [320, 568, 1.4],
] as const) {
  test(`the work page's Accept lies beside the button that asked at ${width} by ${height}${text > 1 ? `, text ${text} times as large` : ""}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const { accepted, ask, confirm, cancel, yes, card } = await asking(page);
    if (text > 1) await page.addStyleTag({ content: `[data-accept-card] .bp-btn { font-size: ${14.5 * text}px !important; } [data-accept-card] p, [data-accept-card] li, .accept-ask { font-size: ${15 * text}px !important; }` });
    await ask.scrollIntoViewIfNeeded();
    const button = (await ask.boundingBox())!;
    await ask.click();
    await expect(cancel).toBeInViewport({ ratio: 1 });
    const at = (await yes.boundingBox())!;
    expect(Math.max(at.x - (button.x + button.width), button.x - (at.x + at.width)), "columns between the two").toBeGreaterThanOrEqual(8);
    const [no, around] = [(await cancel.boundingBox())!, (await card.boundingBox())!];
    expect(Math.max(at.x + at.width, no.x + no.width)).toBeLessThanOrEqual(around.x + around.width);
    // Its words and its list, as they are drawn, end before its answers or the card do.
    const words = await confirm.evaluate((e) => {
      const range = document.createRange();
      return [e.querySelector("#accept-means")!, e.querySelector("ul")!].map((part) => {
        range.selectNodeContents(part);
        const { right, bottom } = range.getBoundingClientRect();
        return { right, bottom };
      });
    });
    for (const w of words) expect(w.right <= at.x || (w.bottom <= at.y && w.right <= around.x + around.width), "the words lie apart from the answers").toBe(true);
    await page.keyboard.press("Escape");
    // A double click, then two slow ones, in the same place.
    for (const late of [false, true]) {
      await ask.scrollIntoViewIfNeeded();
      const b = (await ask.boundingBox())!;
      const spot = [b.x + b.width / 2, b.y + b.height / 2] as const;
      if (late) {
        await page.mouse.click(...spot);
        await page.waitForTimeout(700);
        await page.mouse.click(...spot);
      } else await page.mouse.dblclick(...spot);
      await quiet(page);
      expect(accepted).toEqual([]);
      await expect(confirm).toHaveCount(1);
      await expect(cancel).toBeFocused();
      await page.keyboard.press("Escape");
    }
  });
}

// The question gives its place back, and what is below moves up to where its answers were.
for (const width of [1280, 720, 360]) {
  test(`a double click on an answer of the work's page is of that answer alone at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 700 });
    const { accepted, ask, confirm, cancel, yes } = await asking(page);
    const change = page.locator("[data-show-change]").first();
    for (const answer of [cancel, yes]) {
      await ask.click();
      await answer.dblclick();
      await quiet(page);
      await expect(confirm).toHaveCount(0);
      expect(accepted).toEqual(answer === yes ? [ACCEPT] : []);
      expect(page.url()).toMatch(new RegExp(`${WORK_PATH}$`));
      await expect(change).toHaveAttribute("aria-expanded", "false");
    }
    // The next click is one of its own again.
    await change.click();
    await expect(change).toHaveAttribute("aria-expanded", "true");
  });
}

test("the second click of a double click is no answer on the work page's Accept itself", async ({ page }) => {
  const { accepted, ask, confirm, cancel, yes } = await asking(page);
  await ask.click();
  const kept = await yes.evaluate((e) => {
    const second = { bubbles: true, cancelable: true, detail: 2 };
    const down = e.dispatchEvent(new MouseEvent("mousedown", second));
    e.dispatchEvent(new MouseEvent("click", second));
    return !down;
  });
  expect(kept, "the press is kept from moving the focus").toBe(true);
  await quiet(page);
  expect(accepted).toEqual([]);
  await expect(confirm).toHaveCount(1);
  await expect(cancel).toBeFocused();
});

test.describe("on a wide touch screen", () => {
  test.use({ hasTouch: true, viewport: { width: 1024, height: 768 } });

  for (const [name, wait] of [["a double tap", 0], ["two slow taps", 1200]] as const) {
    test(`${name} on the work page's Accept only asks`, async ({ page }) => {
      const { accepted, ask, confirm, cancel } = await asking(page);
      const b = (await ask.boundingBox())!;
      for (const at of [3, b.height / 2, b.height - 3]) {
        const spot = [b.x + b.width / 2, b.y + at] as const;
        await page.touchscreen.tap(...spot);
        await expect(confirm).toHaveCount(1);
        await page.waitForTimeout(wait);
        await page.touchscreen.tap(...spot);
        await quiet(page);
        expect(accepted).toEqual([]);
        await expect(confirm).toHaveCount(1);
        await expect(cancel).toBeFocused();
        await page.keyboard.press("Escape");
        await expect(confirm).toHaveCount(0);
      }
    });
  }
});
