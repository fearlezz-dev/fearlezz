// Undo of one's last looks right: it takes back what the person said themselves, never what
// another person said, also when the page has not heard of that yet. Taking back everyone's stays
// what Undo beside a looks right is.

import { type Page, expect, test } from "@playwright/test";
import type { Note, PictureVerdict, Saying, Snapshot, WorkChange } from "../src/proof";
import { NOW, type World, onScreen, pick, saidIn, serve, settled } from "./host";
import { REVIEW_PATH, WORK, WRITER } from "./states";

const CHECK = "ee-page-look";
const LIGHT = "profile/desktop/light.png";
const keyOf = (picture: string) => `${CHECK}/${picture}`;
const ME = WRITER.login!;
const THEM = "jonas";

const stage = (page: Page) => page.locator("[data-stage]");
const verdict = (page: Page, picture: string) => page.locator(`[data-picture="${keyOf(picture)}"]`);
const everyones = (picture: string): Saying => ({ check: CHECK, picture, say: "take_back" });
const mine = (picture: string): Saying => ({ ...everyones(picture), own: true, mine: true });

/** The review of a work on a picture that waits, with what is asked of the host, and what the host
 * sends of its verdicts. */
async function open(page: Page, world: World = structuredClone(WORK["waits-for-you"]!.world), picture = LIGHT) {
  const live = world.live as Snapshot;
  const run = live.runs.find((r) => r.checks.some((c) => c.id === CHECK && c.look))!;
  const socket = await serve(page, { ...world, viewer: WRITER });
  const asked: Saying[][] = [];
  page.on("request", (r) => {
    const said = saidIn(r);
    if (said.length) asked.push(said);
  });
  let seq = live.seq;
  const tell = (change: WorkChange) => socket.send({ kind: "work", seq: ++seq, change });
  const says = (by: string, on = LIGHT, more: Partial<PictureVerdict> = {}) => {
    const key = run.checks.find((c) => c.id === CHECK)!.keys![on]!;
    tell({ kind: "verdict", verdict: { check: CHECK, picture: on, key, by, at: NOW + 5, run: run.id, head: run.head, ...more } });
  };
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await pick(page, keyOf(picture));
  await onScreen(page);
  return { asked, says, tell };
}

/** Says the picture on the stage looks right, which moves on to the next. */
async function yes(page: Page, picture = LIGHT) {
  await page.locator("[data-review]").focus();
  await page.keyboard.press("y");
  await expect(stage(page)).not.toHaveAttribute("data-key", keyOf(picture));
}

test.beforeEach(({ isMobile }) => {
  test.skip(isMobile, "a phone has no keys");
});

test("u after a looks right asks for one's own back alone, also what the page has not heard of", async ({ page }) => {
  const { asked, says } = await open(page);
  await yes(page);
  // Theirs is in at the host by now, and nothing here knows.
  await page.keyboard.press("u");
  await expect.poll(() => asked[1]).toEqual([mine(LIGHT)]);
  await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "none");
  // Once heard, theirs stands.
  says(THEM);
  await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "looks_right");
  await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
});

test("a looks right another person gave on the picture since is no longer the last one to undo", async ({ page }) => {
  const { asked, says } = await open(page);
  await yes(page);
  says(ME);
  await expect(page.locator("[data-withdraw]")).toHaveCount(1);
  says(THEM);
  await expect(page.locator("[data-withdraw]")).toHaveCount(0);
  await page.keyboard.press("u");
  // Beside their name Undo is of everyone's, as the person sees whose it is.
  await pick(page, keyOf(LIGHT));
  await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  await page.locator("[data-withdraw]").click();
  await expect.poll(() => asked.slice(1)).toEqual([[everyones(LIGHT)]]);
  await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "none");
});

test("u after a looks right on a change takes back one's own on each, and leaves the one another person said since", async ({ page }) => {
  const world = structuredClone(WORK.changes!.world);
  const { asked, says } = await open(page, world);
  await yes(page);
  const all = asked[0]!.map((s) => s.picture);
  expect(all.length).toBe(3);
  for (const picture of all) says(ME, picture);
  says(THEM, LIGHT);
  await expect(page.locator("[data-withdraw]")).toHaveAttribute("title", /and 1 more/);
  await page.keyboard.press("u");
  // On theirs too, where an older one of one's own may stand.
  await expect.poll(() => asked[1]).toEqual(all.map(mine));
  await expect(stage(page)).not.toHaveAttribute("data-key", keyOf(LIGHT));
  expect(all.map(keyOf)).toContain(await stage(page).getAttribute("data-key"));
});

test("older looks rights of one's own go too at once, and of another person stay", async ({ page }) => {
  const { says, tell } = await open(page);
  says(ME, LIGHT, { key: "before", at: NOW - 500, run: "r0" });
  await yes(page);
  says(ME);
  await page.keyboard.press("u");
  await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "none");
  // The host says the same, and nothing of one's own is left to say that it changed since.
  tell({ kind: "said", mine: [{ check: CHECK, picture: LIGHT, by: ME }] });
  await expect(page.locator("[data-again]")).toHaveCount(0);
  await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "none");
});

test("an older host refuses it, and nothing broader is asked instead", async ({ page }) => {
  const { asked } = await open(page);
  const error = "it no longer varies by itself: reload the page";
  await page.route("**/said", (route) => {
    const said = saidIn(route.request());
    return route.fulfill({ json: { refused: said.flatMap((s, at) => (s.own ? [{ at, error }] : [])) } });
  });
  await yes(page);
  await page.keyboard.press("u");
  await expect(page.getByText(error)).toBeVisible();
  await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "looks_right");
  await page.keyboard.press("u");
  await expect.poll(() => asked.length).toBe(3);
  expect(asked.slice(1)).toEqual([[mine(LIGHT)], [mine(LIGHT)]]);
});

test("Undo pressed while the looks right is under way leaves with the page, of one's own alone", async ({ page }) => {
  const { asked } = await open(page);
  const bodies: { id?: string; after?: string[] }[] = [];
  page.on("request", (r) => void (saidIn(r).length && bodies.push(r.postDataJSON())));
  await page.route("**/said", () => {});
  await yes(page);
  await expect.poll(() => asked.length).toBe(1);
  await page.keyboard.press("u");
  expect(asked.length).toBe(1);
  await page.evaluate(() => dispatchEvent(new Event("pagehide")));
  await expect.poll(() => asked[1]).toEqual([mine(LIGHT)]);
  expect(bodies[1]!.after).toEqual([bodies[0]!.id]);
});

/** Presses the mouse down on `button`, lets `meanwhile` happen, and only then lets go. */
async function during(page: Page, button: string, meanwhile: () => Promise<void>) {
  await page.locator(button).hover();
  await page.mouse.down();
  await meanwhile();
  await page.mouse.up();
}
/** Goes back to the change just said to look right, onto the one of its pictures `all` this shows. */
async function stepBack(page: Page, all: string[]): Promise<string> {
  await page.keyboard.press("k");
  await expect.poll(async () => all.map(keyOf).includes((await stage(page).getAttribute("data-key"))!)).toBe(true);
  return (await stage(page).getAttribute("data-key"))!.slice(CHECK.length + 1);
}
const UNDO = "[data-withdraw]";
const TOGGLE = "[data-say=looks_right]";

for (const [name, button] of [["Undo", UNDO], ["the pressed looks right", TOGGLE]] as const) {
  test(`${name} stays of one's own when another person's looks right comes in before the mouse is let go`, async ({ page }) => {
    const { asked, says } = await open(page);
    await yes(page);
    says(ME);
    await pick(page, keyOf(LIGHT));
    await expect(page.locator("[data-review]")).toContainText(`by ${ME}`);
    await during(page, button, async () => {
      says(THEM);
      await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
    });
    await expect.poll(() => asked.slice(1)).toEqual([[mine(LIGHT)]]);
    await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "looks_right");
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
    // A press of its own beside their name is of everyone's still.
    await page.locator(button).click();
    await expect.poll(() => asked.slice(2)).toEqual([[everyones(LIGHT)]]);
  });

  test(`${name} on a change stays of one's own on each when another person says it of the picture shown meanwhile`, async ({ page }) => {
    const { asked, says } = await open(page, structuredClone(WORK.changes!.world));
    await yes(page);
    const all = asked[0]!.map((s) => s.picture);
    expect(all.length).toBe(3);
    for (const picture of all) says(ME, picture);
    const shown = await stepBack(page, all);
    await during(page, button, async () => {
      says(THEM, shown);
      await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
    });
    await expect.poll(() => asked.slice(1)).toEqual([all.map(mine)]);
    // Theirs stands, and one's own on the others is gone.
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
    await expect(page.locator(TOGGLE)).toHaveAttribute("aria-pressed", "false");
  });

  test(`${name} on a change stays of one's own on each when another person says it of another of its pictures meanwhile`, async ({ page }) => {
    const { asked, says } = await open(page, structuredClone(WORK.changes!.world));
    await yes(page);
    const all = asked[0]!.map((s) => s.picture);
    for (const picture of all) says(ME, picture);
    const shown = await stepBack(page, all);
    await expect(page.locator(UNDO)).toHaveAttribute("title", /on all 3 pictures/);
    await during(page, button, async () => {
      says(THEM, all.find((p) => p !== shown));
      await expect(page.locator(UNDO)).toHaveAttribute("title", /on all 2 pictures/);
    });
    await expect.poll(() => asked.slice(1)).toEqual([all.map(mine)]);
  });
}

test("a looks right being pressed never takes back the one another person gave before the mouse is let go", async ({ page }) => {
  const { asked, says } = await open(page);
  await during(page, TOGGLE, async () => {
    says(THEM);
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  });
  await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "looks_right");
  await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  // The next press is of its own, so what was asked before it is all there.
  await page.locator(UNDO).click();
  await expect.poll(() => asked).toEqual([[everyones(LIGHT)]]);
});

test("Undo of the last looks right elsewhere asks nothing once another person gave it before the mouse is let go", async ({ page }) => {
  const { asked, says } = await open(page);
  await yes(page);
  says(ME);
  await during(page, UNDO, async () => {
    says(THEM);
    await expect(page.locator(UNDO)).toHaveCount(0);
  });
  await pick(page, keyOf(LIGHT));
  await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  expect(asked.slice(1)).toEqual([]);
});

test("a looks right being pressed still says what waits beside the one another person gave meanwhile", async ({ page }) => {
  // A film's looks right is of the still beside it too.
  const [film, still] = ["profile/desktop/light.webm", "profile/desktop/light.png"];
  const { asked, says } = await open(page, WORK["no-before"]!.world, film);
  await during(page, TOGGLE, async () => {
    says(THEM, film);
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  });
  await expect.poll(() => asked.map((said) => said.map((s) => [s.say, s.picture]))).toEqual([[["looks_right", still]]]);
});

test("a key pressed while the mouse is down on Undo never makes letting go take back another person's", async ({ page }) => {
  const { asked, says } = await open(page);
  await yes(page);
  says(ME);
  await pick(page, keyOf(LIGHT));
  await expect(page.locator("[data-review]")).toContainText(`by ${ME}`);
  await during(page, TOGGLE, async () => {
    await page.keyboard.press("u");
    await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "none");
    says(THEM);
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  });
  await expect.poll(() => asked.slice(1)).toEqual([[mine(LIGHT)], [mine(LIGHT)]]);
  await expect(verdict(page, LIGHT)).toHaveAttribute("data-verdict", "looks_right");
});

test("a looks right said by key while the mouse is down on Undo is still the last one to undo", async ({ page }) => {
  const { asked, says } = await open(page);
  await yes(page);
  says(ME);
  const next = (await stage(page).getAttribute("data-key"))!;
  await pick(page, keyOf(LIGHT));
  await during(page, TOGGLE, async () => {
    // On to the next, which then looks right too.
    await page.keyboard.press("y");
    await expect(stage(page)).toHaveAttribute("data-key", next);
    await onScreen(page);
    await page.keyboard.press("y");
    await expect(page.locator(`[data-picture="${next}"]`)).toHaveAttribute("data-verdict", "looks_right");
  });
  await expect.poll(() => asked[2]).toEqual([mine(LIGHT)]);
  const said = asked[1]!.map((s) => mine(s.picture));
  expect(said.map((s) => keyOf(s.picture))).toContain(next);
  await pick(page, next);
  await page.keyboard.press("u");
  await expect.poll(() => asked[3]).toEqual(said);
});

// What a looks right is of is settled as its press begins: never of another picture, never of more.
test("a looks right pressed on one picture is not said of the next when a key moves on before the mouse is let go", async ({ page }) => {
  const { asked } = await open(page);
  await during(page, TOGGLE, async () => {
    await page.keyboard.press("j");
    await expect(stage(page)).not.toHaveAttribute("data-key", keyOf(LIGHT));
    await onScreen(page);
  });
  const next = (await stage(page).getAttribute("data-key"))!;
  await expect(page.locator(TOGGLE)).toHaveAttribute("aria-pressed", "false");
  // A press of its own is said, and is the first that was.
  await page.locator(TOGGLE).click();
  await expect.poll(() => asked.length).toBe(1);
  const said = asked[0]!.map((s) => keyOf(s.picture));
  expect(said).toContain(next);
  expect(said).not.toContain(keyOf(LIGHT));
});

/** The review on a change of three pictures that all wait: what they are, and the one shown. */
async function onChange(page: Page) {
  const opened = await open(page, structuredClone(WORK.changes!.world));
  await yes(page);
  await page.keyboard.press("u");
  await expect.poll(() => opened.asked.length).toBe(2);
  const all = opened.asked[0]!.map((s) => s.picture);
  expect(all.length).toBe(3);
  await expect.poll(async () => all.map(keyOf).includes((await stage(page).getAttribute("data-key"))!)).toBe(true);
  const shown = (await stage(page).getAttribute("data-key"))!.slice(CHECK.length + 1);
  await expect(page.locator(TOGGLE)).toHaveAttribute("aria-pressed", "false");
  await onScreen(page);
  const said = () => opened.asked.slice(2).map((ask) => ask.map((s) => [s.say, s.picture]));
  return { ...opened, said, shown, others: all.filter((p) => p !== shown) };
}
const right = (pictures: string[]) => pictures.map((picture) => ["looks_right", picture]);

test("a looks right pressed on a change is not said again of the picture another person gave it meanwhile", async ({ page }) => {
  const { says, said, shown, others } = await onChange(page);
  await during(page, TOGGLE, async () => {
    says(THEM, shown);
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  });
  await expect.poll(said).toEqual([right(others)]);
});

test("a looks right pressed on a change is not said of a picture that waits again since", async ({ page }) => {
  const { says, tell, said, shown, others } = await onChange(page);
  const [theirs, waits] = others as [string, string];
  says(THEM, theirs);
  await expect(page.locator(`[data-picture="${keyOf(theirs)}"][data-verdict="looks_right"]`).first()).toBeAttached();
  await during(page, TOGGLE, async () => {
    tell({ kind: "withdrawn", check: CHECK, picture: theirs });
    says(THEM, shown);
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  });
  await expect.poll(said).toEqual([right([waits])]);
});

const noteBy = (by: string, picture: string): Note => {
  const like = (WORK["needs-change"]!.world.live as Snapshot).notes![0]!;
  return { ...like, id: "n9", picture, also: [], by, words: "The total is cut off." };
};

test("a looks right being pressed settles no note another person makes on the picture meanwhile", async ({ page }) => {
  const { said, tell, shown } = await onChange(page);
  // The note's words may move the button from under the mouse: here it is let go on it all the same.
  await page.locator(TOGGLE).dispatchEvent("pointerdown");
  tell({ kind: "note", note: noteBy(THEM, shown) });
  await expect(page.locator("[data-review]")).toContainText("Needs change");
  await page.locator(TOGGLE).dispatchEvent("click", { detail: 1 });
  await expect(stage(page)).toHaveAttribute("data-key", keyOf(shown));
  expect(said()).toEqual([]);
  // Now that it is there to read, a press of its own settles it.
  await page.locator(TOGGLE).click();
  await expect.poll(() => said().flat().map(([, picture]) => picture)).toContain(shown);
});

test("a looks right pressed on a change leaves out the one another person makes a note on meanwhile", async ({ page }) => {
  const { said, tell, shown, others } = await onChange(page);
  const [noted, waits] = others as [string, string];
  await page.locator(TOGGLE).dispatchEvent("pointerdown");
  tell({ kind: "note", note: noteBy(THEM, noted) });
  await expect(page.locator(`[data-picture="${keyOf(noted)}"][data-verdict="needs_change"]`).first()).toBeAttached();
  await page.locator(TOGGLE).dispatchEvent("click", { detail: 1 });
  await expect.poll(said).toEqual([right([shown, waits])]);
});

test("a looks right being pressed is said when one's own note settles or another person resolves theirs meanwhile", async ({ page }) => {
  const { said, tell, shown, others } = await onChange(page);
  tell({ kind: "note", note: noteBy(THEM, shown) });
  await expect(page.locator("[data-review]")).toContainText("Needs change");
  await page.locator(TOGGLE).dispatchEvent("pointerdown");
  tell({ kind: "resolved", notes: [{ ...noteBy(THEM, shown), state: "resolved" }] });
  tell({ kind: "note", note: { ...noteBy(ME, shown), id: "n10", words: "Mine." } });
  await expect(page.locator("[data-review]")).toContainText("Mine.");
  await page.locator(TOGGLE).dispatchEvent("click", { detail: 1 });
  await expect.poll(() => said().map((ask) => ask.map(([, picture]) => picture).sort())).toEqual([[shown, ...others].sort()]);
});

for (const [whose, by] of [["one's own", ME], ["their own", THEM]] as const) {
  test(`a looks right being pressed settles no words another person gives ${whose} note meanwhile`, async ({ page }) => {
    const { said, tell, shown } = await onChange(page);
    tell({ kind: "note", note: noteBy(by, shown) });
    await expect(page.locator("[data-review]")).toContainText("Needs change");
    await page.locator(TOGGLE).dispatchEvent("pointerdown");
    tell({ kind: "edited", notes: [{ ...noteBy(by, shown), words: "The total is wrong too." }] });
    await expect(page.locator("[data-review]")).toContainText("The total is wrong too.");
    await page.locator(TOGGLE).dispatchEvent("click", { detail: 1 });
    await expect(stage(page)).toHaveAttribute("data-key", keyOf(shown));
    expect(said()).toEqual([]);
  });
}

test("a refused looks right names the picture it was of, when that is not the one shown", async ({ page }) => {
  const { says } = await open(page, WORK["no-before"]!.world, "profile/mobile/light.png");
  // It reaches the whole viewport from here on.
  await page.keyboard.press("Shift+Y");
  await page.keyboard.press("2");
  await expect(page.locator('[data-say-scope="viewport"]')).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("y");
  await expect(page.locator("[data-say-menu]")).toBeHidden();
  const [shown, left] = ["profile/desktop/light.webm", "profile/desktop/dark.png"];
  for (const picture of ["profile/desktop/dark.webm", "profile/desktop/light.png"]) says(THEM, picture);
  await pick(page, keyOf(shown));
  await onScreen(page);
  await page.route("**/said", (route) => route.fulfill({ json: { refused: [{ at: 0, error: "look at it again" }] } }));
  const sent = page.waitForRequest((r) => saidIn(r).length > 0);
  await during(page, TOGGLE, async () => {
    says(THEM, shown);
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  });
  expect(saidIn(await sent).map((s) => s.picture)).toEqual([left]);
  await expect(page.getByText("look at it again")).toHaveText(/^Looks right on profile .*desktop \/ dark: look at it again$/);
});

// With no last looks right of this visit, as after a reload, Undo is of everyone's as they stood when
// its press began: one that comes in meanwhile was not seen then.
for (const [name, button] of [["Undo", UNDO], ["the pressed looks right", TOGGLE]] as const) {
  test(`${name} after a reload takes nothing back when another person's looks right comes in before the mouse is let go`, async ({ page }) => {
    const { asked, says } = await open(page);
    says(ME);
    await expect(page.locator("[data-review]")).toContainText(`by ${ME}`);
    await during(page, button, async () => {
      says(THEM);
      await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
    });
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
    expect(asked).toEqual([]);
    // Beside that name now, a press of its own is of everyone's.
    await page.locator(button).click();
    await expect.poll(() => asked).toEqual([[everyones(LIGHT)]]);
  });

  test(`${name} after a reload takes nothing back of a change when another of its pictures is another person's meanwhile`, async ({ page }) => {
    const { said, says, shown, others } = await onChange(page);
    for (const picture of [shown, ...others]) says(ME, picture, { at: NOW - 60 });
    await expect(page.locator(TOGGLE)).toHaveAttribute("aria-pressed", "true");
    const theirs = page.locator(`[data-picture="${keyOf(others[0]!)}"][data-verdict="looks_right"]`).first();
    await expect(theirs).toBeAttached();
    await page.locator(button).dispatchEvent("pointerdown");
    says(THEM, others[0]);
    // What is sent after it has come once this shows.
    says(ME, shown, { at: NOW - 30 });
    await page.evaluate(() => new Promise((done) => setTimeout(done, 100)));
    await page.locator(button).dispatchEvent("click", { detail: 1 });
    expect(said()).toEqual([]);
    await page.locator(button).click();
    await expect.poll(() => said().map((ask) => ask.map(([say, picture]) => `${say} ${picture}`).sort())).toEqual([[shown, ...others].map((p) => `take_back ${p}`).sort()]);
  });
}

for (const [whose, by] of [["a third person's", "ines"], ["one's own, said elsewhere,", ME]] as const) {
  test(`Undo beside another person's name takes nothing back once ${whose} stands there before the mouse is let go`, async ({ page }) => {
    const { asked, says } = await open(page);
    says(THEM);
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
    await during(page, UNDO, async () => {
      says(by);
      await expect(page.locator("[data-review]")).toContainText(`by ${by}`);
    });
    await expect(page.locator("[data-review]")).toContainText(`by ${by}`);
    expect(asked).toEqual([]);
  });
}

test("Undo after a reload still takes back when only one's own looks right settles meanwhile", async ({ page }) => {
  const { asked, says } = await open(page);
  says(ME, LIGHT, { at: NOW - 60 });
  await expect(page.locator("[data-review]")).toContainText(`by ${ME}`);
  await page.locator(UNDO).dispatchEvent("pointerdown");
  says(ME, LIGHT, { at: NOW - 30 });
  await page.evaluate(() => new Promise((done) => setTimeout(done, 100)));
  await page.locator(UNDO).dispatchEvent("click", { detail: 1 });
  await expect.poll(() => asked).toEqual([[everyones(LIGHT)]]);
});

for (const [how, say] of [
  ["Y", (page: Page) => page.keyboard.press("y")],
  ["a click", (page: Page) => page.locator(TOGGLE).click()],
] as const) {
  test(`${how} on a change leaves the picture shown another person's when they said it before, and says the rest`, async ({ page }) => {
    const { said, asked, says, shown, others } = await onChange(page);
    says(THEM, shown);
    await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
    await expect(page.locator(TOGGLE)).toHaveAttribute("aria-pressed", "false");
    await say(page);
    await expect.poll(said).toEqual([right(others)]);
    // On to the next as ever, and Undo is of what was said alone.
    await expect.poll(async () => [shown, ...others].map(keyOf).includes((await stage(page).getAttribute("data-key"))!)).toBe(false);
    await page.keyboard.press("u");
    await expect.poll(() => asked.at(-1)).toEqual(others.map(mine));
    await expect.poll(async () => others.map(keyOf).includes((await stage(page).getAttribute("data-key"))!)).toBe(true);
    await expect(page.locator(TOGGLE)).toHaveAttribute("aria-pressed", "false");
  });
}

test("a looks right on a change is said of the picture shown too when it has a note, whoever said it looks right before", async ({ page }) => {
  const { said, says, tell, shown, others } = await onChange(page);
  says(THEM, shown);
  await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  tell({ kind: "note", note: noteBy(THEM, shown) });
  await expect(page.locator("[data-review]")).toContainText("Needs change");
  await page.keyboard.press("y");
  await expect.poll(said).toEqual([right([shown, ...others])]);
});

/** A change that is all that waits, the picture shown another person's already, and then the rest said by Y. */
async function onLastChange(page: Page) {
  const opened = await onChange(page);
  const live = WORK.changes!.world.live as Snapshot;
  const run = live.runs.find((r) => r.checks.some((c) => c.id === CHECK && c.look))!;
  const all = [opened.shown, ...opened.others];
  for (const c of run.checks) {
    for (const { name } of c.look?.items ?? []) {
      if (c.id === CHECK && opened.others.includes(name)) continue;
      opened.says(THEM, name, { check: c.id, key: c.keys?.[name] ?? "" });
    }
  }
  await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  await expect(page.locator(TOGGLE)).toHaveAttribute("aria-pressed", "false");
  await onScreen(page);
  await page.keyboard.press("y");
  // Something is done here, so the review does not close.
  await page.keyboard.press("Shift");
  await expect.poll(opened.said).toEqual([right(opened.others)]);
  await expect(stage(page)).toHaveAttribute("data-key", keyOf(opened.shown));
  return { ...opened, all };
}

test("u after the last looks right is of what was said, also when the picture that stays is another person's", async ({ page }) => {
  const { asked, others } = await onLastChange(page);
  await page.keyboard.press("u");
  await expect.poll(() => asked.at(-1)).toEqual(others.map(mine));
  expect(asked.length).toBe(4);
});

test("Undo beside another person's name is of everyone's again once a person went away and came back", async ({ page }) => {
  const { asked, all, shown } = await onLastChange(page);
  await page.keyboard.press("j");
  await expect(stage(page)).not.toHaveAttribute("data-key", keyOf(shown));
  await page.keyboard.press("k");
  await expect(stage(page)).toHaveAttribute("data-key", keyOf(shown));
  await page.locator(UNDO).click();
  await expect.poll(() => asked.at(-1)!.map((s) => s.picture).sort()).toEqual([...all].sort());
  expect(asked.at(-1)!.map((s) => s.mine)).toEqual([undefined, undefined, undefined]);
});

test("a looks right pressed on a picture another person approved says nothing once it has a new note", async ({ page }) => {
  const { said, says, tell, shown } = await onChange(page);
  says(THEM, shown);
  await expect(page.locator("[data-review]")).toContainText(`by ${THEM}`);
  await page.locator(TOGGLE).dispatchEvent("pointerdown");
  tell({ kind: "note", note: noteBy(THEM, shown) });
  await expect(page.locator("[data-review]")).toContainText("Needs change");
  await page.locator(TOGGLE).dispatchEvent("click", { detail: 1 });
  await expect(stage(page)).toHaveAttribute("data-key", keyOf(shown));
  expect(said()).toEqual([]);
});
