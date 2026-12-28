// The host's pages in motion, as films beside the stills: a run arriving live, comparing and
// reviewing with the keys, a note made again on another variant and edited on all of them, full
// screen and zoom, a picture to look at again, a failed run, weaker proof, a new film, sharing.
// Fearlezz compares each film with the same test on the base commit (by what stays on screen), so
// a change to how the pages move shows on the pull request as a changed film.
//
// A film is `<project>/work/<name>/<theme>.webm`, such as `desktop/work/live-run/light.webm`,
// which the proof host groups by screen, viewport and theme, as it does stills.

import { type Page, type Route, type TestInfo, test } from "@playwright/test";
import type { Note, PictureVerdict, Snapshot } from "../src/proof";
import { NOW, type Socket, type World, connecting, saidIn, serve, settled } from "./host";
import { loaded, noting, write } from "./marks";
import { STRIP, WORK, REVIEW_PATH, WORK_PATH } from "./states";
import { type Animated, keepTimes, timing } from "./times";

// Every test here is recorded, at the viewport scaled to fit 800 pixels, its proportions kept,
// with what happens in it noted for Fearlezz to time the film from (marks.ts). A film shows how
// the page moves, so it keeps the motion stills turn off.
test.use({ video: "on", reducedMotion: "no-preference" });
// A test's budget also covers closing its page and saving its film, and saving a film grows with
// the machine's load far more than the test's own steps do, so a film gets three times the stills'
// default budget.
test.describe.configure({ timeout: 90_000 });
const animated = new WeakMap<Page, Animated[]>();
test.beforeEach(async ({ page }) => {
  await noting(page);
  animated.set(page, await timing(page));
});

const pause = (page: Page, ms: number) => page.waitForTimeout(ms);
const snapshotOf = (name: string) => WORK[name]!.world.live as Snapshot & { kind: "snapshot" };

/** Keeps the film of `page` as `work/<name>/<theme>` of the test's project, in the theme the
 * page was shown in, once every animation that ends has ended: a film cut off while an outline is
 * drawn or a part fades in ends on another picture each run. */
async function keep(page: Page, info: TestInfo, name: string) {
  await page.waitForFunction(() =>
    document.getAnimations().every((a) => a.playState !== "running" || a.effect?.getComputedTiming().endTime === Number.POSITIVE_INFINITY),
  );
  await pause(page, 300);
  const theme = (await page.evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches)) ? "dark" : "light";
  await page.close();
  const out = process.env.FEARLEZZ_OUT ?? "e2e";
  const film = `films/${info.project.name}/work/${name}/${theme}.webm`;
  await page.video()?.saveAs(`${out}/${film}`);
  write(page, out, film);
  keepTimes(out, film, info.project.name, animated.get(page) ?? []);
}

/** Shows the stage in full screen, as a person reviewing does: the pictures as large as the
 * film allows, with their review, so a film about pictures shows them rather than the page. */
async function full(page: Page) {
  await page.keyboard.press("f");
  await pause(page, 700);
}

/** Waits while the films on the stage play, until their clock stops at its end. */
async function playsThrough(page: Page) {
  const play = page.locator("[data-stage] [data-play]");
  await test.expect(play).toHaveText("Pause");
  await test.expect(play).not.toHaveText("Pause", { timeout: 15_000 });
  const clock = page.locator("[data-stage] [role=slider]");
  await test.expect(clock).toHaveAttribute("aria-valuenow", (await clock.getAttribute("aria-valuemax"))!);
}

/** The run a request is about, as its address names it. */
const asked = (route: Route) => snapshotOf("waits-for-you").runs.find((r) => new URL(route.request().url()).pathname.includes(`/runs/${r.id}/`))!;

/** Lets the film `play` starts run to `at` seconds and holds the page's clock there, still playing,
 * until what it returns is called: how late a press reaches the page differs from run to run, and
 * the page shows the moment a film is paused at to a hundredth of a second. Only the clock is
 * held: the video itself may run on by the little the player lets it drift. */
async function playsTo(page: Page, at: number, play: () => Promise<void>) {
  await page.evaluate((ms) => {
    const now = performance.now;
    const frame = window.requestAnimationFrame;
    // The player reads the time once, as it starts to play.
    let from: number | undefined;
    performance.now = () => (from ??= now.call(performance));
    window.requestAnimationFrame = (run) => frame.call(window, (t) => run(from === undefined ? t : Math.max(from, Math.min(t, from + ms))));
    Object.assign(window, {
      letGo: () => {
        performance.now = now;
        window.requestAnimationFrame = frame;
      },
    });
  }, at * 1000);
  await play();
  await test.expect(page.locator("[data-stage] [role=slider]")).toHaveAttribute("aria-valuenow", at.toFixed(2));
  return () => page.evaluate(() => (window as unknown as { letGo: () => void }).letGo());
}

/** Answers verdicts and notes as the host does: taken, then streamed to the page. */
async function answers(page: Page, socket: Socket, seq: { n: number }) {
  await page.route("**/api/v2/runs/*/said", async (route) => {
    const run = asked(route);
    const said = saidIn(route.request());
    const verdicts = said.flatMap((s): PictureVerdict[] => (s.say === "looks_right" ? [{ check: s.check, picture: s.picture, key: s.key ?? "", by: "mara", at: NOW, run: run.id, head: run.head }] : []));
    const withdrawn = said.filter((s) => s.say === "take_back").map((s) => ({ check: s.check, picture: s.picture }));
    await route.fulfill({ json: { refused: [] } });
    socket.send({ kind: "work", seq: ++seq.n, change: { kind: "said", verdicts, withdrawn } });
  });
  await page.route("**/api/v2/runs/*/notes", async (route) => {
    const ask = route.request().postDataJSON() as Omit<Note, "id" | "run" | "head" | "by" | "at" | "state">;
    const run = asked(route);
    const note: Note = { ...ask, id: `n${++seq.n}`, run: run.id, head: run.head, by: "mara", at: NOW, state: "open" };
    await route.fulfill({ status: 201, json: { note } });
    socket.send({ kind: "work", seq: ++seq.n, change: { kind: "note", note } });
  });
}

test("film: a run arrives live", async ({ page }, info) => {
  const running = snapshotOf("running");
  const final = snapshotOf("waits-for-you");
  const done = final.runs.find((r) => r.id === running.runs[0]!.id)!;
  // The page opens connecting; the run is sent as it goes.
  const { live: _first, ...world } = WORK["waits-for-you"]!.world;
  const socket = await serve(page, world);
  await page.goto(REVIEW_PATH);
  loaded(page);
  await pause(page, 1200);
  let seq = running.seq;
  socket.send({ ...running, runs: [running.runs[0]] });
  await pause(page, 1000);
  const id = running.runs[0]!.id;
  for (const check of done.checks) {
    const was = running.runs[0]!.checks.find((c) => c.id === check.id);
    if (was?.entry) continue;
    if (was?.started == null) socket.send({ kind: "event", seq: ++seq, run: id, change: { kind: "started", check: check.id, at: NOW } });
    await pause(page, 220);
    socket.send({ kind: "event", seq: ++seq, run: id, change: { kind: "finished", check: check.entry } });
    await pause(page, 200);
  }
  socket.send({
    kind: "event",
    seq: ++seq,
    run: id,
    change: {
      kind: "done",
      checks: done.checks.map((c) => c.entry),
      looks: done.checks.flatMap((c) => (c.look ? [c.look] : [])),
      keys: Object.fromEntries(done.checks.filter((c) => c.keys).map((c) => [c.id, c.keys])),
    },
  });
  socket.send({ kind: "work", seq: ++seq, change: { kind: "review", review: final.review } });
  await settled(page, true);
  await pause(page, 1500);
  await keep(page, info, "live-run");
});

/** Opens the work whose pictures wait, answering verdicts and notes as the host does. */
async function waiting(page: Page) {
  await pointer(page);
  const socket = await serve(page, WORK["waits-for-you"]!.world);
  await answers(page, socket, { n: snapshotOf("waits-for-you").seq + 100 });
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  loaded(page);
  await pause(page, 600);
  await full(page);
}

// Each film stays short, so its script and the recording fit one test's time.
test("film: comparing with the keys", async ({ page }, info) => {
  await waiting(page);
  for (const key of ["2", "3", "4", "5", "1", "t", "v"]) {
    await page.keyboard.press(key);
    await pause(page, 800);
  }
  await keep(page, info, "comparing");
});

test("film: reviewing with the keys", async ({ page }, info) => {
  await waiting(page);
  for (const key of ["y", "y", "y", "?"]) {
    await page.keyboard.press(key);
    await pause(page, 900);
  }
  await keep(page, info, "reviewing");
});

test("film: a note, made again on the other theme", async ({ page }, info) => {
  await waiting(page);
  // Drag a region on the after, where the banner pushes the card down.
  const after = page.locator('[data-stage] [data-side="after"]').first();
  const box = (await after.boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.25, box.y + box.height * 0.12);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.75, box.y + box.height * 0.2, { steps: 12 });
  await page.mouse.up();
  await page.keyboard.type("The banner pushes the card down; show it as a toast.", { delay: 18 });
  await pause(page, 300);
  await page.keyboard.press("Control+Enter");
  await pause(page, 900);
  await page.keyboard.press("t");
  await pause(page, 900);
  await press(page, page.locator("[data-copy-note]"));
  await pause(page, 1400);
  await keep(page, info, "note");
});

/** Opens `world`'s work page for a film, settled. */
/** A pointer the film shows, since a recording draws none: it follows the mouse and rings
 * while a button is down, so a person watching sees what was pressed and dragged. */
async function pointer(page: Page) {
  await page.addInitScript(() => {
    addEventListener("DOMContentLoaded", () => {
      const dot = document.createElement("div");
      dot.setAttribute("aria-hidden", "true");
      dot.style.cssText =
        "position:fixed;left:-9px;top:-9px;width:18px;height:18px;border-radius:50%;z-index:2147483647;pointer-events:none;" +
        "background:rgb(124 92 255 / 0.35);box-shadow:0 0 0 2px rgb(124 92 255 / 0.9);transition:scale 0.12s;translate:-40px -40px";
      document.body.append(dot);
      addEventListener("pointermove", (e: PointerEvent) => (dot.style.translate = `${e.clientX}px ${e.clientY}px`), true);
      addEventListener("pointerdown", () => (dot.style.scale = "0.7"), true);
      addEventListener("pointerup", () => (dot.style.scale = "1"), true);
      // The browser's full screen shows only its element, so the pointer goes along into it.
      document.addEventListener("fullscreenchange", () => (document.fullscreenElement ?? document.body).append(dot));
    });
  });
}

/** Scrolls `target` into view as a person would, moves the pointer to it, and presses it. */
async function press(page: Page, target: import("@playwright/test").Locator) {
  // On a phone the sheet index is pulled up first, as a person would.
  const index = page.locator("[data-open-index]");
  if (!(await target.isVisible()) && (await index.isVisible())) await press(page, index);
  await target.evaluate((el) => el.scrollIntoView({ behavior: "smooth", block: "center" }));
  await pause(page, 700);
  const box = (await target.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 18 });
  await pause(page, 200);
  await page.mouse.down();
  await pause(page, 90);
  await page.mouse.up();
}

async function open(page: Page, world: World, path = REVIEW_PATH) {
  await pointer(page);
  await serve(page, world);
  await page.goto(path);
  await settled(page, !!world.files, connecting(world));
  loaded(page);
  await pause(page, 600);
}

test("film: full screen, zoomed in on the change", async ({ page, isMobile }, info) => {
  await open(page, WORK["waits-for-you"]!.world);
  await page.keyboard.press("f");
  await pause(page, 700);
  const after = (await page.locator('[data-stage] [data-side="after"]').boundingBox())!;
  const at = (x: number, y: number): [number, number] => [after.x + after.width * x, after.y + after.height * y];
  if (isMobile) {
    for (const _ of [1, 2, 3]) {
      await page.keyboard.press("+");
      await pause(page, 500);
    }
  } else {
    // Pinched in on the banner.
    await page.mouse.move(...at(0.3, 0.16));
    await page.keyboard.down("Control");
    for (const _ of [1, 2, 3, 4]) {
      await page.mouse.wheel(0, -80);
      await pause(page, 250);
    }
    await page.keyboard.up("Control");
  }
  await pause(page, 500);
  // Then moved with Space held: along the banner to read it, and down over the card it pushes.
  await page.mouse.move(...at(0.5, 0.5), { steps: 10 });
  await page.keyboard.down(" ");
  await page.mouse.down();
  await page.mouse.move(...at(0.15, 0.5), { steps: 40 });
  await pause(page, 500);
  await page.mouse.move(...at(0.15, 0.2), { steps: 40 });
  await pause(page, 500);
  await page.mouse.move(...at(0.55, 0.3), { steps: 40 });
  await pause(page, 600);
  await page.mouse.up();
  await page.keyboard.up(" ");
  await pause(page, 600);
  await page.keyboard.press("0");
  await pause(page, 600);
  await page.keyboard.press("Escape");
  await pause(page, 800);
  await keep(page, info, "full-screen");
});

test("film: a picture that changed since its look, looked at again", async ({ page }, info) => {
  const world = WORK["look-again"]!.world;
  const socket = await serve(page, world);
  await answers(page, socket, { n: snapshotOf("look-again").seq + 100 });
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  loaded(page);
  await pause(page, 600);
  await full(page);
  await page.keyboard.press("t");
  await pause(page, 1200);
  await page.keyboard.press("y");
  await pause(page, 1400);
  await keep(page, info, "look-again");
});

test("film: a note edited on every note linked with it", async ({ page }, info) => {
  const world = WORK["needs-change"]!.world;
  const live = world.live as Snapshot & { kind: "snapshot" };
  const first = live.notes![0]!;
  await open(page, { ...world, live: { ...live, notes: [first, { ...first, id: "n2", picture: "profile/desktop/dark.png", link: first.id }] } });
  await page.route("**/api/v2/notes/*", (route) => route.fulfill({ json: { notes: [] } }));
  // The page opens on what waits for a look; the note is on the light theme.
  await press(page, page.locator('[data-picture="ee-page-look/profile/desktop/light.png"]'));
  await pause(page, 600);
  await full(page);
  await press(page, page.locator('[data-notes] [data-note="n1"] [data-edit]'));
  await pause(page, 400);
  await page.locator("textarea[data-edit-words]").fill("");
  await page.keyboard.type("Keep the card where it was; show the banner as a toast.", { delay: 15 });
  await pause(page, 500);
  // Saved on every linked note, as the edit offers by default.
  await press(page, page.locator("[data-save-note]"));
  await pause(page, 1200);
  await keep(page, info, "edit-note");
});

test("film: a failed run, read to its cause", async ({ page }, info) => {
  await open(page, WORK.failed!.world);
  const output = page.locator("[data-failure] [data-output] button").first();
  await output.scrollIntoViewIfNeeded();
  await pause(page, 700);
  await output.click();
  await pause(page, 1200);
  const fold = page.locator("[data-fold]").first();
  await fold.scrollIntoViewIfNeeded();
  await fold.click();
  await pause(page, 1200);
  await keep(page, info, "failed");
});

test("film: what the change weakens, opened", async ({ page }, info) => {
  await open(page, WORK["weaker-proof"]!.world);
  const show = page.locator("[data-show-change]").first();
  await show.scrollIntoViewIfNeeded();
  await pause(page, 600);
  await show.click();
  await pause(page, 1500);
  await page.locator("[data-accept]").first().hover();
  await pause(page, 900);
  await keep(page, info, "weaker-proof");
});

test("film: comparing by slider and onion skin", async ({ page }, info) => {
  await open(page, WORK["waits-for-you"]!.world);
  await full(page);
  await page.keyboard.press("2");
  await pause(page, 500);
  const frame = (await page.locator("[data-stage] .slide").boundingBox())!;
  const y = frame.y + frame.height / 2;
  await page.mouse.move(frame.x + frame.width * 0.5, y);
  await page.mouse.down();
  for (const at of [0.15, 0.85, 0.5]) await page.mouse.move(frame.x + frame.width * at, y, { steps: 25 });
  await page.mouse.up();
  await pause(page, 500);
  await page.keyboard.press("3");
  await pause(page, 500);
  await page.locator("[data-stage] [data-scale]").focus();
  for (const key of ["Home", "End", "Shift+ArrowLeft", "Shift+ArrowLeft"]) {
    await page.keyboard.press(key);
    await pause(page, 500);
  }
  await keep(page, info, "slider-onion");
});

test("film: a new film plays at a click, and a drag notes its frame", async ({ page }, info) => {
  await open(page, WORK["no-before"]!.world);
  await press(page, page.locator('[data-picture="ee-page-look/checkout/desktop.webm"]'));
  const layer = page.locator('[data-stage] [data-draw="after"]');
  await pause(page, 600);
  await full(page);
  const letGo = await playsTo(page, 1.2, () => layer.click());
  // Dragged while it plays: it pauses on that frame, and the note marks it.
  const box = (await layer.boundingBox())!;
  await page.mouse.move(box.x + box.width * 0.25, box.y + box.height * 0.3);
  await page.mouse.down();
  await letGo();
  await page.mouse.move(box.x + box.width * 0.6, box.y + box.height * 0.55, { steps: 20 });
  await page.mouse.up();
  await page.locator("textarea[data-words]").pressSequentially("The total jumps here", { delay: 40 });
  await pause(page, 800);
  await keep(page, info, "new-film");
});

test("film: sharing the work", async ({ page }, info) => {
  await open(page, WORK["waits-for-you"]!.world, WORK_PATH);
  await page.locator("[data-share]").click();
  await pause(page, 1500);
  await keep(page, info, "share");
});

test("film: comparing with earlier runs on the strip", async ({ page }, info) => {
  await pointer(page);
  await serve(page, STRIP.world);
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  loaded(page);
  const said = page.locator("[data-pair-says]");
  const dot = (key: string) => page.locator(`[data-strip] [data-dot="${key}"] button`);
  // It opens on the still compared with your look, in the Look again colour.
  await full(page);
  await pause(page, 200);
  await press(page, dot("base"));
  await pause(page, 1200);
  await press(page, dot("r1"));
  await test.expect(said).toHaveAttribute("data-pair-says", "changed");
  await pause(page, 1200);
  await press(page, page.locator("[data-compare-look]"));
  await pause(page, 1200);
  // The film opens on your look too; both films play on one clock, on their own once both can
  // play through, and again at Play: a press while they play would pause them at another
  // moment each run.
  await page.keyboard.press("j");
  await test.expect(said).toHaveAttribute("data-pair-says", "changed");
  await playsThrough(page);
  await press(page, page.locator("[data-stage] [data-play]"));
  await playsThrough(page);
  // The base's pair plays on its own too.
  await press(page, dot("base"));
  await playsThrough(page);
  await pause(page, 600);
  await keep(page, info, "strip-of-runs");
});
