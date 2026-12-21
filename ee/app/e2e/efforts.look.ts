// The board's tree of efforts and an effort's page: efforts nest and fold, each session says its
// latest word, S asks a session for its status and the answer opens under its row (asked and
// waiting, idle, ended, reported itself), a full send mark shows on its row and F asks to turn
// it off; Enter opens an effort, whose parts are on the left and the part picked on the right.
// Stills are `board/<state>/<theme>` and `effort/<state>/<theme>`; the project is the viewport.

import { type Page, expect, test } from "@playwright/test";
import { NOW, serve, settled, show } from "./host";
import { ENDED, NOTIFY, REDRAW, ROUTER, TRACK_BOARD, TRACK_EFFORT } from "./track";

const THEMES = ["light", "dark"] as const;

async function stills(page: Page, screen: string) {
  await page.evaluate(() => document.fonts.ready);
  for (const theme of THEMES) {
    await page.emulateMedia({ colorScheme: theme });
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    await expect(page).toHaveScreenshot([...screen.split("/"), `${theme}.png`]);
  }
}

/** Opens effort `id`'s page; its pictures load only once a part with a work is picked. */
async function effort(page: Page, id: number) {
  await serve(page, TRACK_EFFORT);
  await page.goto(`/-/efforts/${id}`);
  await settled(page, false);
}

/** Waits until every thumbnail the picked part shows has loaded: they load lazily, so on a
 * phone only once scrolled to, as a person would; then the page goes back to its top. */
async function thumbs(page: Page) {
  await page.locator("[data-pictures]").scrollIntoViewIfNeeded();
  await expect(page.locator("[data-pictures] img").first()).toBeVisible();
  await page.waitForFunction(() => [...document.querySelectorAll<HTMLImageElement>("[data-pictures] img")].every((i) => i.complete && i.naturalWidth > 0));
  await page.evaluate(() => document.querySelectorAll(".bp-shell-body, .bp-shell-content, .bp-side").forEach((e) => e.scrollTo(0, 0)));
}

/** Makes the row of `session` current, by keys. */
async function onRow(page: Page, session: string) {
  const row = page.locator(`.b-line:has([data-session="${session}"])`);
  for (let i = 0; i < 30 && (await row.getAttribute("data-current")) === null; i++) await page.keyboard.press("j");
  await expect(row).toHaveAttribute("data-current", "");
}

test("board: efforts nest, and each session says its latest word", async ({ page }) => {
  await show(page, "/board", TRACK_BOARD.tree!);
  await expect(page.locator("[data-row='e1']")).toContainText("Host redesign");
  await expect(page.locator(".b-line:has([data-session='redraw'])")).toContainText("Drawing the stuck sheet in pen. 3m");
  await expect(page.locator(".b-line:has([data-session='flaky']) .b-mark")).toContainText("merge");
  await stills(page, "board/tree");
});

test("board: h and l fold an effort and open it again", async ({ page }) => {
  await show(page, "/board", TRACK_BOARD.tree!);
  await page.keyboard.press("h");
  await expect(page.locator("[data-row='e2']")).toHaveCount(0);
  await page.keyboard.press("l");
  await expect(page.locator("[data-row='e2']")).toBeVisible();
});

test("board: S asks a session at work, which answers after its current step, then reports itself", async ({ page }) => {
  const socket = await serve(page, TRACK_BOARD.tree!);
  await page.goto("/board");
  await settled(page, false);
  await onRow(page, REDRAW.key.id);
  const asked = page.waitForRequest((r) => r.url().endsWith("/api/track/v1/status"));
  await page.keyboard.press("s");
  expect((await asked).postDataJSON()).toEqual({ session: REDRAW.key });
  await expect(page.locator("[data-status='asked']")).toContainText("It answers after its current step.");
  await stills(page, "board/status-asked");
  socket.send({ kind: "sessions", now: NOW * 1000, sessions: [{ ...REDRAW, word: { session: REDRAW.key, words: "Look check passed; opening the PR next.", at: NOW * 1000 + 1000 } }] });
  await expect(page.locator("[data-status='reported']")).toContainText("Look check passed; opening the PR next.");
});

test("board: S on an idle session says it cannot answer, with its last word", async ({ page }) => {
  const world = { ...TRACK_BOARD.tree!, track: { ...TRACK_BOARD.tree!.track, status: { [ROUTER.key.id]: { status: "idle" as const, last_word: "Firmware built; flashing needs the router in reach." } } } };
  await show(page, "/board", world);
  await onRow(page, ROUTER.key.id);
  await page.keyboard.press("s");
  await expect(page.locator("[data-status='idle']")).toContainText("Idle: it can't answer until you write to it.");
  await stills(page, "board/status-idle");
});

test("board: S on an ended session says it was not asked, and one that reported itself says what", async ({ page }) => {
  const world = {
    ...TRACK_BOARD.tree!,
    track: {
      ...TRACK_BOARD.tree!.track,
      status: {
        [ENDED.key.id]: { status: "ended" as const, last_word: "Released 0.9.1 and its notes." },
        [NOTIFY.key.id]: { status: "reported" as const, words: "Waiting on your answer about email; drafted both.", at: NOW * 1000 - 4 * 60_000 },
      },
    },
  };
  await show(page, "/board", world);
  await onRow(page, NOTIFY.key.id);
  await page.keyboard.press("s");
  await expect(page.locator("[data-status='reported']")).toContainText("Reported itself 4m ago:");
  await onRow(page, ENDED.key.id);
  await page.keyboard.press("s");
  await expect(page.locator("[data-status='ended']")).toContainText("Ended, so it was not asked.");
  await stills(page, "board/status-reported-and-ended");
});

test("board: a session under full send is marked, and F asks to turn it off", async ({ page }) => {
  await show(page, "/board", TRACK_BOARD["full-send"]!);
  await expect(page.locator(".b-line:has([data-session='redraw']) [data-full-send]")).toHaveText("full send");
  await onRow(page, REDRAW.key.id);
  await page.keyboard.press("f");
  await expect(page.locator("[data-full-send-off]")).toContainText("Turn off full send for Work page redraw?");
  await stills(page, "board/full-send-off");
  const ended = page.waitForRequest((r) => r.url().endsWith("/api/track/v1/full-send"));
  await page.keyboard.press("Enter");
  expect((await ended).postDataJSON()).toEqual({ session: REDRAW.key, approve: false });
});

test("board: Enter on an effort opens its page", async ({ page }) => {
  await show(page, "/board", TRACK_BOARD.tree!);
  await page.keyboard.press("j");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL((url) => url.pathname === "/-/efforts/2");
});

test("effort: its parts on the left with their links, the part picked on the right", async ({ page }) => {
  await effort(page, 2);
  await expect(page.locator("[data-headline]")).toHaveText("UX overhaul");
  await expect(page.locator("[data-part='e8']")).toContainText("waits on s5 waits and inbox");
  // A part with no agent says so where its proof and pictures would be.
  await expect(page.locator("[data-picked='e7'] [data-proof]")).toHaveText("No agent attached.");
  await page.keyboard.press("j");
  const picked = page.locator("[data-picked='e5']");
  await expect(picked).toContainText("Settings and the repository's admin section");
  await expect(picked.locator("[data-proof]")).toHaveText("passed6 checks · 18m · 1 round");
  await expect(picked.locator("[data-pictures]")).toContainText("126, not looked at yet");
  await expect(picked.locator("table")).toContainText("Fixed the 4 notes on pictures.");
  await thumbs(page);
  await stills(page, "effort/part");
});

test("effort: a part whose session has no work on the host says so in a quiet line", async ({ page }) => {
  await effort(page, 2);
  await page.locator(`[data-part='sclaude_code/${NOTIFY.key.id}']`).click();
  const picked = page.locator("[data-picked]");
  await expect(picked.locator("[data-proof]")).toHaveText("No proof on the host yet: no run of its branch has reached it.");
  await expect(picked.locator("[data-pictures]")).toHaveText("No proof on the host yet: no run of its branch has reached it.");
  await expect(picked.locator("a[href]")).toHaveCount(0);
});

test("effort: a session attached to the effort is a part of its own", async ({ page }) => {
  await effort(page, 2);
  await page.locator(`[data-part='sclaude_code/${REDRAW.key.id}']`).click();
  await expect(page.locator("[data-picked]")).toContainText("Drawing the stuck sheet in pen.");
  await expect(page.locator("[data-picked]")).toContainText("full send");
  await expect(page.locator("[data-picked] [data-proof]")).toHaveText("passed4 checks · 12m · 2 rounds");
  await expect(page.locator("[data-picked] [data-pictures]")).toContainText("12, looked by you 1h ago");
  await thumbs(page);
  await stills(page, "effort/session");
});

test("effort: one that is not in the space says so", async ({ page }) => {
  await show(page, "/-/efforts/99", TRACK_BOARD.tree!);
  await expect(page.getByText("This effort is not here")).toBeVisible();
});

test("board: the last row, current with its status open, is whole above the keys", async ({ page }) => {
  await show(page, "/board", TRACK_BOARD.tree!);
  await page.keyboard.press("End");
  await page.keyboard.press("s");
  const node = page.locator(".b-node").last();
  await expect(node.locator("[data-status]")).toBeVisible();
  await page.waitForFunction(() => {
    const side = document.querySelector(".bp-side")!.getBoundingClientRect();
    const node = [...document.querySelectorAll(".b-node")].at(-1)!.getBoundingClientRect();
    const keys = document.querySelector(".bp-shell-keys")!.getBoundingClientRect();
    // A phone shows no keys.
    return node.top >= side.top && node.bottom <= side.bottom && (keys.height === 0 || side.bottom <= keys.top);
  });
});

test("board: a tree longer than its sidebar ends on a fold at a row's edge, counting the rows below", async ({ page }) => {
  await show(page, "/board", TRACK_BOARD.tree!);
  const said = await page.evaluate(() => {
    const side = document.querySelector(".bp-side")!;
    const fold = side.querySelector<HTMLElement>(".bp-side-fold");
    if (!fold) return { fits: side.scrollHeight <= side.clientHeight + 1 };
    const top = fold.getBoundingClientRect().top;
    const rows = [...side.querySelectorAll("[data-item]")].map((row) => row.getBoundingClientRect());
    return {
      cut: rows.filter((row) => row.top < top - 1 && row.bottom > top + 1).length,
      hidden: rows.filter((row) => row.top >= top - 1).length,
      words: fold.textContent,
    };
  });
  // On a phone the tree may fit whole; then there is no fold to judge.
  if ("fits" in said) return expect(said.fits, "a tree with no fold fits its sidebar").toBe(true);
  expect(said.cut, "no row is cut by the fold").toBe(0);
  expect(said.words).toBe(said.hidden === 1 ? "1 more below" : `${said.hidden} more below`);
  await page.keyboard.press("End");
  await expect(page.locator(".bp-side-fold"), "at the tree's end every row fits and the fold goes").toHaveCount(0);
});

test("effort: on a phone the parts show whole, the picked part under them", async ({ page }, info) => {
  test.skip(!info.project.name.includes("mobile"), "a phone's layout");
  await effort(page, 2);
  const parts = await page.evaluate(() => {
    const side = document.querySelector(".bp-side")!;
    return { scrolls: side.scrollHeight > side.clientHeight + 1 };
  });
  expect(parts.scrolls, "the parts list is never cut to scroll on its own").toBe(false);
  await expect(page.locator(".ef-part").last()).toContainText("Notifications design");
});
