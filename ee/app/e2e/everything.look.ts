// Saying that everything that is left looks right, in one go: what it reaches, what it leaves
// alone, and that it is never said by accident. And quick presses, which reach the host in as few
// asks as they can.

import { type Page, expect, test } from "@playwright/test";
import type { SaidAsk, Snapshot } from "../src/proof";
import { onScreen, openIndex, pick, saidIn, serve, settled, show } from "./host";
import { MANY, REVIEW_PATH, STRIP, VARIES, WORK } from "./states";

const panel = "[data-everything]";
const right = "[data-item][data-verdict=looks_right]";

/** Opens the panel as a person does: by its key at a desk, from the sheet index on a phone. */
async function ask(page: Page, phone: boolean) {
  if (!phone) return page.keyboard.press("Shift+E");
  await openIndex(page);
  await page.locator("[data-everything-else]").click();
}

/** Every ask that says something of pictures, as it was sent. */
function asks(page: Page): SaidAsk[] {
  const all: SaidAsk[] = [];
  page.on("request", (r) => saidIn(r).length && all.push(r.postDataJSON() as SaidAsk));
  return all;
}

test("it says what is left, then says it once a person confirms, and one Undo takes all of it back", async ({ page, isMobile }) => {
  const sent = asks(page);
  await show(page, REVIEW_PATH, MANY);
  await onScreen(page);
  await ask(page, isMobile);
  await expect(page.locator(panel)).toContainText("500 pictures on 125 screens");
  await expect(page.locator(panel), "a screen reader hears the count and how far it goes").toHaveAccessibleDescription(/500 pictures on 125 screens.*All that is left of/s);
  expect(sent).toEqual([]);
  await page.locator("[data-everything-say]").click();
  await expect(page.locator(right)).toHaveCount(500);
  await expect(page.locator(panel)).toContainText("500 pictures look right");
  await expect.poll(() => sent.map((s) => [s.said.length, !!s.rest])).toEqual([[250, true], [250, true]]);
  // Each names what the person was shown, so one that changed is refused.
  expect(sent.flatMap((s) => s.said).every((s) => s.key?.startsWith("many-key-"))).toBe(true);
  await expect(page.locator("[data-review]"), "it stays, with its Undo").toBeVisible();

  await page.locator("[data-everything-undo]").click();
  await expect(page.locator(right)).toHaveCount(0);
  await expect.poll(() => sent.slice(2).flatMap((s) => s.said).filter((s) => s.say === "take_back").length).toBe(500);
  expect(sent.length).toBe(4);
});

test("Y never says it, and Esc leaves everything as it was", async ({ page, isMobile }) => {
  test.skip(isMobile, "a phone has no keys");
  const sent = asks(page);
  await show(page, REVIEW_PATH, MANY);
  await onScreen(page);
  await ask(page, false);
  for (const key of ["y", "Shift+Y", "j", "u"]) await page.keyboard.press(key);
  await expect(page.locator(panel)).toHaveAttribute("data-everything", "ask");
  await page.keyboard.press("Escape");
  await expect(page.locator(panel)).toHaveCount(0);
  await expect(page.locator("[data-review]")).toBeVisible();
  await expect(page.locator(right)).toHaveCount(0);
  expect(sent).toEqual([]);
  // Enter pressed twice says it and never takes it back.
  await ask(page, false);
  await expect(page.locator("[data-everything-say]")).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Enter");
  await expect(page.locator(right)).toHaveCount(500);
  // And U takes it back.
  await page.keyboard.press("u");
  await expect(page.locator(right)).toHaveCount(0);
});

test("a picture with an open note, or words not sent yet, stays as it is", async ({ page, isMobile }) => {
  const sent = asks(page);
  const world = WORK["needs-change"]!.world;
  await show(page, REVIEW_PATH, world);
  await onScreen(page);
  const noted = new Set((world.live as Snapshot).notes!.filter((n) => n.state === "open").map((n) => n.picture));
  await page.locator("[data-whole]").click();
  await page.locator("textarea[data-words]").fill("Still writing this");
  const writing = (await page.locator("[data-picture][aria-current=true]").getAttribute("data-picture"))!;
  await page.evaluate(() => (document.activeElement as HTMLElement).blur());
  await ask(page, isMobile);
  await expect(page.locator(panel)).toContainText("with an open note");
  await page.locator("[data-everything-say]").click();
  await expect.poll(() => sent.length).toBe(1);
  const names = sent[0]!.said.map((s) => s.picture);
  expect(names.length).toBeGreaterThan(0);
  for (const name of noted) expect(names).not.toContain(name);
  expect(names.map((n) => `ee-page-look/${n}`)).not.toContain(writing);
  await expect(page.locator("textarea[data-words]")).toHaveValue("Still writing this");
});

/** A push whose film varies by itself, beside a still that waits. Both changed since mara said they
 * look right, and the film has an open note when `noted`. */
function varying(noted: boolean): typeof STRIP.world {
  const live = structuredClone(STRIP.world.live as Snapshot);
  live.runs[0] = structuredClone((VARIES.world.live as Snapshot).runs[0]!);
  const at = VARIES.film.indexOf("/");
  const on = { check: VARIES.film.slice(0, at), picture: VARIES.film.slice(at + 1), also: [], run: live.runs[0]!.id };
  if (noted) live.notes = [{ ...(WORK["needs-change"]!.world.live as Snapshot).notes![0]!, ...on }];
  return { ...STRIP.world, live: { ...live, kind: "snapshot" } };
}

for (const noted of [false, true]) {
  const film = `a film that varies by itself, looked at before${noted ? " and with an open note" : ""},`;
  const still = STRIP.still.slice(STRIP.still.indexOf("/") + 1);

  test(`${film} is not in what is left`, async ({ page, isMobile }) => {
    const sent = asks(page);
    await show(page, REVIEW_PATH, varying(noted));
    await onScreen(page);
    await ask(page, isMobile);
    await expect(page.locator("[data-everything-count]")).toHaveText("1 picture on 1 screen");
    // Its note is not settled by this, so the panel says that the review still waits for it.
    const out = page.locator(panel).getByRole("list");
    const waits = "1 film that varies by itself has an open note: the review waits until it is resolved";
    if (noted) {
      await expect(out).toHaveText(waits);
      await expect(page.locator(panel), "a screen reader hears it too").toHaveAccessibleDescription(new RegExp(waits));
    } else await expect(out).toHaveCount(0);
    await page.locator("[data-everything-say]").click();
    await expect.poll(() => sent.map((s) => [s.said.map((x) => x.picture), !!s.rest])).toEqual([[[still], true]]);
  });

  test(`${film} takes no Y`, async ({ page, isMobile }) => {
    test.skip(isMobile, "a phone has no keys");
    const sent = asks(page);
    await show(page, REVIEW_PATH, varying(noted));
    // With nothing asked of it, it is folded away.
    if (!noted) await page.locator("[data-fold-quiet]").click();
    await pick(page, VARIES.film);
    await expect(page.locator("[data-stage]")).toHaveAttribute("data-key", VARIES.film);
    await onScreen(page);
    await expect(page.locator('[data-say="looks_right"]')).toHaveCount(0);
    await page.keyboard.press("y");
    await expect(page.locator("[data-stage]")).toHaveAttribute("data-key", VARIES.film);
    // The same key on the still beside it says that one alone, so the first said nothing.
    await pick(page, STRIP.still);
    await expect(page.locator("[data-stage]")).toHaveAttribute("data-key", STRIP.still);
    await onScreen(page);
    await page.keyboard.press("y");
    await expect.poll(() => sent.map((s) => [s.said.map((x) => x.picture), !!s.rest])).toEqual([[[still], false]]);
  });
}

test("what comes while it asks is not in it, and another run ends the count", async ({ page, isMobile }) => {
  const sent = asks(page);
  const live = structuredClone(MANY.live as Snapshot);
  const [run, ...older] = live.runs;
  const at = run!.checks.findIndex((c) => c.look);
  const full = run!.checks[at]!;
  const held = (n: number, change: Record<string, string> = {}) => ({
    ...run!,
    checks: run!.checks.map((c, k) => (k === at ? { ...full, look: { ...full.look!, items: full.look!.items.slice(0, n) }, keys: { ...full.keys, ...change } } : c)),
  });
  const socket = await serve(page, { ...MANY, live: { ...live, kind: "snapshot", runs: [held(8), ...older] } });
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await onScreen(page);
  await ask(page, isMobile);
  await expect(page.locator(panel)).toContainText("8 pictures on 2 screens");
  // Two more arrive, and one of the eight now shows something else.
  const other = full.look!.items[0]!.name;
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, runs: [held(10, { [other]: "another" }), ...older] });
  await expect(page.locator("[data-everything-moved]")).toContainText("1 changed or got an answer");
  await expect(page.locator("[data-everything-moved]")).toContainText("3 came since");
  await expect(page.locator("[data-everything-say]")).toHaveText("All 7 look right");
  // A run in its place: nobody saw what waits there, so the count goes with the run it was of.
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 2, runs: [{ ...held(8), id: "r3" }, ...older] });
  await expect(page.locator(panel)).toHaveCount(0);
  await ask(page, isMobile);
  await expect(page.locator("[data-everything-say]")).toHaveText("All 8 look right");
  expect(sent).toEqual([]);
});

test("what the host refuses waits again and is named, and Undo is of the rest", async ({ page, isMobile }) => {
  const sent = asks(page);
  await show(page, REVIEW_PATH, WORK.changes!.world);
  let first = true;
  await page.route("**/said", async (route) => {
    const refused = first ? [{ at: 0, error: "it shows something else than you saw" }] : [];
    first = false;
    await route.fulfill({ json: { refused } });
  });
  await onScreen(page);
  await ask(page, isMobile);
  await page.locator("[data-everything-say]").click();
  await expect(page.locator(panel).getByRole("alert")).toContainText("Not on 1 picture: it shows something else than you saw");
  await page.locator("[data-everything-undo]").click();
  await expect.poll(() => sent.length).toBe(2);
  const [said, undone] = sent.map((s) => s.said.map((x) => x.picture));
  expect(undone).toEqual(said!.slice(1));
});

test("keys typed in a note are the note's, also while the panel offers Undo", async ({ page, isMobile }) => {
  test.skip(isMobile, "a phone has no keys");
  const sent = asks(page);
  await show(page, REVIEW_PATH, MANY);
  await onScreen(page);
  await ask(page, false);
  // Tab goes round the panel's own buttons while it asks.
  for (const _ of [1, 2, 3]) {
    await page.keyboard.press("Tab");
    await expect(page.locator(`${panel} button:focus`)).toHaveCount(1);
  }
  await page.locator("[data-everything-say]").click();
  await expect(page.locator(panel)).toHaveAttribute("data-everything", "said");
  await expect(page.locator(right)).toHaveCount(500);
  await page.keyboard.press("n");
  await page.locator("textarea[data-words]").pressSequentially("Unusually much blue");
  await expect(page.locator("textarea[data-words]")).toHaveValue("Unusually much blue");
  await expect(page.locator(right)).toHaveCount(500);
  expect(sent.flatMap((s) => s.said).filter((s) => s.say === "take_back")).toEqual([]);
});

test("the second click of a double click says nothing", async ({ page, isMobile }) => {
  const sent = asks(page);
  await show(page, REVIEW_PATH, WORK.changes!.world);
  await onScreen(page);
  await ask(page, isMobile);
  await page.locator("[data-everything-say]").dispatchEvent("click", { detail: 2 });
  await expect(page.locator(panel)).toHaveAttribute("data-everything", "ask");
  expect(sent).toEqual([]);
});

test("an Undo the host refuses says so, and what it was of still looks right", async ({ page, isMobile }) => {
  const sent = asks(page);
  await show(page, REVIEW_PATH, MANY);
  // Of each of the two asks 500 pictures make, the first is refused.
  await page.route("**/said", (route) => {
    const back = saidIn(route.request()).some((s) => s.say === "take_back");
    return route.fulfill({ json: { refused: back ? [{ at: 0, error: "admin said it looks right since" }] : [] } });
  });
  await onScreen(page);
  await ask(page, isMobile);
  await page.locator("[data-everything-say]").click();
  await page.locator("[data-everything-undo]").click();
  await expect(page.locator(panel)).toHaveAttribute("data-everything", "undone");
  await expect(page.locator(panel).getByRole("alert")).toContainText("Could not take back 2 pictures: admin said it looks right since");
  await expect(page.locator(right)).toHaveCount(2);
  expect(sent.map((s) => !!s.rest)).toEqual([true, true, true, true]);
  // What still stands can be taken back again.
  await page.locator("[data-everything-undo]").click();
  await expect.poll(() => sent.slice(4).map((s) => s.said.map((x) => x.say))).toEqual([["take_back", "take_back"]]);
});

test("U after a single looks right is of that one, not of everything else", async ({ page, isMobile }) => {
  test.skip(isMobile, "a phone has no keys");
  const sent = asks(page);
  const live = structuredClone(MANY.live as Snapshot);
  const [run, ...older] = live.runs;
  const at = run!.checks.findIndex((c) => c.look);
  const full = run!.checks[at]!;
  const held = (n: number) => ({ ...run!, checks: run!.checks.map((c, k) => (k === at ? { ...full, look: { ...full.look!, items: full.look!.items.slice(0, n) } } : c)) });
  const socket = await serve(page, { ...MANY, live: { ...live, kind: "snapshot", runs: [held(8), ...older] } });
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await onScreen(page);
  await ask(page, false);
  await page.locator("[data-everything-say]").click();
  await expect.poll(() => sent.length).toBe(1);
  // One more arrives, and the person says it looks right by itself.
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, verdicts: sent[0]!.said.map(({ check, picture, key }) => ({ check, picture, key: key!, by: "mara", at: 1, run: run!.id, head: run!.head })), runs: [held(9), ...older] });
  await expect(page.locator("[data-item]")).toHaveCount(9);
  await page.locator("[data-item][data-verdict=none]").click();
  await onScreen(page);
  await page.keyboard.press("y");
  await expect(page.locator(panel), "it is of what was said before").toHaveCount(0);
  await expect(page.locator(right)).toHaveCount(9);
  await page.keyboard.press("u");
  await expect(page.locator(right)).toHaveCount(8);
  await expect.poll(() => sent.at(-1)!.said.map((s) => s.say)).toEqual(["take_back"]);
  expect(sent.at(-1)!.rest).toBeFalsy();
});

test("Undo once the panel is closed is of everything else, never of what a colleague said of the picture shown", async ({ page, isMobile }) => {
  const sent = asks(page);
  const live = structuredClone(MANY.live as Snapshot);
  const run = live.runs[0]!;
  const check = run.checks.find((c) => c.look)!;
  check.look!.items = check.look!.items.slice(0, 8);
  const [theirs, ...others] = check.look!.items.map((p) => p.name);
  live.verdicts = [{ check: check.id, picture: theirs!, key: check.keys![theirs!]!, by: "bo", at: 1, run: run.id, head: run.head }];
  await show(page, REVIEW_PATH, { ...MANY, live: { ...live, kind: "snapshot" } });
  await pick(page, `${check.id}/${theirs}`);
  await onScreen(page);
  await ask(page, isMobile);
  await page.locator("[data-everything-say]").click();
  await expect(page.locator(right)).toHaveCount(8);
  await page.locator(panel).getByRole("button", { name: "Close" }).click();
  await expect(page.locator(panel)).toHaveCount(0);
  await expect(page.locator("[data-stage]")).toHaveAttribute("data-key", `${check.id}/${theirs}`);
  const undo = page.locator("[data-withdraw]");
  await expect(undo, "beside the colleague's name it says what it is of").toContainText("Undo everything else");
  await expect(undo).toHaveAttribute("title", "Take back that everything else looks right (u)");
  // Twice, as a finger does by accident: the second would be of the colleague's word.
  if (isMobile) await undo.dblclick();
  else {
    await page.keyboard.down("u");
    await page.keyboard.down("u");
    await page.keyboard.up("u");
  }
  await expect(page.locator(right), "the colleague's stands").toHaveCount(1);
  await expect.poll(() => sent.slice(1).map((s) => [s.said.map((x) => `${x.say} ${x.picture}`), !!s.rest])).toEqual([[others.map((name) => `take_back ${name}`), true]]);
  await expect(undo, "nothing else is left to undo").not.toContainText("everything else");
});

for (const at of ["a colleague's looks right", "an open note"] as const) {
  test(`Enter held on Undo beside ${at} takes back everything else and nothing more`, async ({ page, isMobile }) => {
    test.skip(isMobile, "a phone has no keys");
    const sent = asks(page);
    const live = structuredClone(MANY.live as Snapshot);
    const run = live.runs[0]!;
    const check = run.checks.find((c) => c.look)!;
    check.look!.items = check.look!.items.slice(0, 8);
    const [here, ...others] = check.look!.items.map((p) => p.name);
    const on = { check: check.id, picture: here!, run: run.id };
    if (at === "an open note") live.notes = [{ ...(WORK["needs-change"]!.world.live as Snapshot).notes![0]!, ...on, also: [] }];
    else live.verdicts = [{ ...on, key: check.keys![here!]!, by: "bo", at: 1, head: run.head }];
    await show(page, REVIEW_PATH, { ...MANY, live: { ...live, kind: "snapshot" } });
    await pick(page, `${check.id}/${here}`);
    await onScreen(page);
    await ask(page, false);
    await page.locator("[data-everything-say]").click();
    await page.locator(panel).getByRole("button", { name: "Close" }).click();
    const undo = page.locator("[data-withdraw]");
    await expect(undo).toContainText("Undo everything else");
    await undo.focus();
    await page.keyboard.down("Enter");
    await page.keyboard.down("Enter");
    await page.keyboard.up("Enter");
    await expect(page.locator(right)).toHaveCount(at === "an open note" ? 0 : 1);
    await expect.poll(() => sent.slice(1).map((s) => [s.said.map((x) => `${x.say} ${x.picture}`), !!s.rest])).toEqual([[others.map((name) => `take_back ${name}`), true]]);
  });
}

test("on another picture Undo stays of what that one shows, also a colleague's looks right", async ({ page, isMobile }) => {
  const sent = asks(page);
  const live = structuredClone(MANY.live as Snapshot);
  const run = live.runs[0]!;
  const check = run.checks.find((c) => c.look)!;
  check.look!.items = check.look!.items.slice(0, 8);
  const names = check.look!.items.map((p) => p.name);
  const theirs = names[7]!;
  live.verdicts = [{ check: check.id, picture: theirs, key: check.keys![theirs]!, by: "bo", at: 1, run: run.id, head: run.head }];
  await show(page, REVIEW_PATH, { ...MANY, live: { ...live, kind: "snapshot" } });
  await pick(page, `${check.id}/${names[0]}`);
  await onScreen(page);
  await ask(page, isMobile);
  await page.locator("[data-everything-say]").click();
  await expect(page.locator(right)).toHaveCount(8);
  await page.locator(panel).getByRole("button", { name: "Close" }).click();
  await pick(page, `${check.id}/${theirs}`);
  const undo = page.locator("[data-withdraw]");
  await expect(undo).toBeVisible();
  await expect(undo).not.toContainText("everything else");
  await undo.click();
  await expect(page.locator(right), "the others stand").toHaveCount(7);
  await expect.poll(() => sent.slice(1).map((s) => [s.said.map((x) => `${x.say} ${x.picture}`), !!s.rest])).toEqual([[[`take_back ${theirs}`], false]]);
});

test("a stale count is refused whole, and everything waits as before", async ({ page, isMobile }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  await page.route("**/said", (route) => route.fulfill({ status: 409, json: { error: "a newer push came since you opened this" } }));
  await onScreen(page);
  await ask(page, isMobile);
  await page.locator("[data-everything-say]").click();
  await expect(page.locator(panel).getByRole("alert")).toContainText("a newer push came");
  await expect(page.locator(right)).toHaveCount(0);
  await expect(page.locator("[data-everything-undo]")).toHaveCount(0);
});

test("a refusal that comes once its panel is closed is still said, and takes no words being typed", async ({ page, isMobile }) => {
  await show(page, REVIEW_PATH, WORK.changes!.world);
  let answer = () => {};
  const answered = new Promise<void>((done) => (answer = done));
  await page.route("**/said", async (route) => {
    await answered;
    await route.fulfill({ status: 409, json: { error: "a newer push came since you opened this" } });
  });
  await onScreen(page);
  await ask(page, isMobile);
  await page.locator("[data-everything-say]").click();
  await page.locator(panel).getByRole("button", { name: "Close" }).click();
  await expect(page.locator(panel)).toHaveCount(0);
  const words = page.locator("textarea[data-words]");
  if (!isMobile) {
    await page.keyboard.press("n");
    await words.pressSequentially("Too ");
  }
  answer();
  await expect(page.locator(panel).getByRole("alert")).toContainText("a newer push came");
  await expect(page.locator(right)).toHaveCount(0);
  if (isMobile) return;
  await page.keyboard.type("blue");
  await expect(words).toHaveValue("Too blue");
});

for (const how of ["a newer run took its place", "the review was closed", "it is asked again"] as const) {
  test(`a refusal is still said when, before it comes, ${how}`, async ({ page, isMobile }) => {
    test.skip(isMobile, "a phone has no keys");
    const live = structuredClone(MANY.live as Snapshot);
    const [run, ...older] = live.runs;
    const socket = await serve(page, { ...MANY, live: { ...live, kind: "snapshot" } });
    await page.goto(REVIEW_PATH);
    await settled(page, true);
    let answer = () => {};
    const answered = new Promise<void>((done) => (answer = done));
    await page.route("**/said", async (route) => {
      await answered;
      await route.fulfill({ status: 409, json: { error: "a newer push came since you opened this" } });
    });
    await onScreen(page);
    await ask(page, false);
    await page.locator("[data-everything-say]").click();
    await expect(page.locator(panel)).toHaveAttribute("data-everything", "said");
    if (how === "a newer run took its place") {
      socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, runs: [{ ...run!, id: "r9" }, ...older] });
      await expect(page.locator(panel)).toHaveCount(0);
      answer();
    } else if (how === "the review was closed") {
      await page.keyboard.press("Escape");
      await page.keyboard.press("Escape");
      await expect(page.locator("[data-review]")).toHaveCount(0);
      const heard = page.waitForResponse("**/said");
      answer();
      await heard;
      await page.keyboard.press("r");
    } else {
      // One more came meanwhile, and the person counts again: the refusal waits for that panel.
      await page.keyboard.press("Escape");
      const [first, ...rest] = run!.checks;
      const more = (c: NonNullable<typeof first>) => (c.look ? { ...c, look: { ...c.look, items: [...c.look.items, { ...c.look.items[0]!, name: "late/light.png" }] }, keys: { ...c.keys, "late/light.png": "late" } } : c);
      socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, runs: [{ ...run!, checks: [first!, ...rest].map(more) }, ...older] });
      await expect(page.locator("[data-item]")).toHaveCount(501);
      await ask(page, false);
      await expect(page.locator(panel)).toHaveAttribute("data-everything", "ask");
      const heard = page.waitForResponse("**/said");
      answer();
      await heard;
      await expect(page.locator(panel)).toHaveAttribute("data-everything", "ask");
      await page.keyboard.press("Escape");
    }
    await expect(page.locator(panel).getByRole("alert")).toContainText("a newer push came");
    await expect(page.locator(panel).getByRole("alert")).toContainText("500 pictures");
    await page.locator(panel).getByRole("button", { name: "Close" }).click();
    await expect(page.locator(panel), "said once").toHaveCount(0);
  });
}

test("a refusal just shown goes on to the run that takes its place, until a person closes it", async ({ page, isMobile }) => {
  const live = structuredClone(MANY.live as Snapshot);
  const [run, ...older] = live.runs;
  const socket = await serve(page, { ...MANY, live: { ...live, kind: "snapshot" } });
  await page.goto(REVIEW_PATH);
  await settled(page, true);
  await page.route("**/said", (route) => route.fulfill({ status: 409, json: { error: "a newer push came since you opened this" } }));
  await onScreen(page);
  await ask(page, isMobile);
  await page.locator("[data-everything-say]").click();
  const refused = page.locator(panel).getByRole("alert");
  await expect(refused).toContainText("a newer push came");
  socket.send({ ...live, kind: "snapshot", seq: live.seq + 1, runs: [{ ...run!, id: "r9" }, ...older] });
  await expect(refused).toContainText("Not on 500 pictures of another run: a newer push came");
  await page.locator(panel).getByRole("button", { name: "Close" }).click();
  await expect(page.locator(panel)).toHaveCount(0);
});

test("an Undo from the bar that is refused once its review is closed is still said", async ({ page, isMobile }) => {
  test.skip(isMobile, "a phone has no keys");
  await show(page, REVIEW_PATH, MANY);
  let answer = () => {};
  const answered = new Promise<void>((done) => (answer = done));
  await page.route("**/said", async (route) => {
    const back = saidIn(route.request()).some((s) => s.say === "take_back");
    if (back) await answered;
    await route.fulfill(back ? { status: 409, json: { error: "the host is busy" } } : { json: { refused: [] } });
  });
  await onScreen(page);
  await ask(page, false);
  await page.locator("[data-everything-say]").click();
  await expect(page.locator(panel)).toHaveAttribute("data-everything", "said");
  await page.keyboard.press("Escape");
  await expect(page.locator(panel)).toHaveCount(0);
  await page.keyboard.press("u");
  await expect(page.locator(right)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-review]")).toHaveCount(0);
  const heard = page.waitForResponse("**/said");
  answer();
  await heard;
  await page.keyboard.press("r");
  await expect(page.locator(panel).getByRole("alert")).toContainText("Could not take back 500 pictures: the host is busy");
});

test("a run of a head that a newer push replaced is not offered it", async ({ page, isMobile }) => {
  const live = structuredClone(MANY.live as Snapshot);
  await show(page, REVIEW_PATH, { ...MANY, live: { ...live, kind: "snapshot", review: { ...live.review!, head: "c".repeat(40) } } });
  if (isMobile) await openIndex(page);
  else await page.keyboard.press("Shift+E");
  await expect(page.locator("[data-item]").first()).toBeVisible();
  await expect(page.locator("[data-everything-else]")).toHaveCount(0);
  await expect(page.locator(panel)).toHaveCount(0);
});

test("only who may give a verdict on a CI run is offered it", async ({ page, isMobile }) => {
  await show(page, REVIEW_PATH, { ...MANY, viewer: { login: "reader", role: "read" } });
  if (isMobile) await openIndex(page);
  else await page.keyboard.press("Shift+E");
  await expect(page.locator("[data-everything-else]")).toHaveCount(0);
  await expect(page.locator(panel)).toHaveCount(0);
});

test("presses made while the host answers leave together, in order, an undo and a note among them", async ({ page, isMobile }) => {
  test.skip(isMobile, "a phone has no keys");
  await show(page, REVIEW_PATH, MANY);
  const log: string[] = [];
  // The host answers once every press is made, however long the pictures take to load.
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await page.route(/\/(said|notes)$/, async (route) => {
    const said = saidIn(route.request());
    log.push(said.length ? said.map((s) => (s.say === "take_back" ? "undo" : "yes")).join(" ") : "note");
    await held;
    await route.fulfill({ json: said.length ? { refused: [] } : {} });
  });
  for (const key of ["y", "y", "y", "u", "y"]) {
    await onScreen(page);
    await page.keyboard.press(key);
  }
  await page.keyboard.press("n");
  await page.locator("textarea[data-words]").fill("Too tight");
  await page.locator("[data-add-note]").click();
  await expect(page.locator(right), "shown before the host answered").toHaveCount(3);
  expect(log).toEqual(["yes"]);
  answer();
  await expect.poll(() => log, { timeout: 10_000 }).toEqual(["yes", "yes yes undo yes", "note"]);
});

test("a page left right after a press still sends it", async ({ page, isMobile }) => {
  await show(page, REVIEW_PATH, MANY);
  const names: string[] = [];
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await page.route("**/said", async (route) => {
    names.push(...saidIn(route.request()).map((s) => s.picture));
    await held;
    await route.fulfill({ json: { refused: [] } }).catch(() => {});
  });
  for (const _ of [1, 2, 3]) {
    await onScreen(page);
    if (isMobile) await page.locator("[data-say=looks_right]").click();
    else await page.keyboard.press("y");
  }
  await expect.poll(() => names.length).toBe(1);
  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pagehide")));
  await expect.poll(() => names.length).toBe(3);
  answer();
});

test("an Undo sent as the page is left names the looks right still under way", async ({ page, isMobile }) => {
  test.skip(isMobile, "a phone has no keys");
  const sent = asks(page);
  await show(page, REVIEW_PATH, MANY);
  let answer = () => {};
  const held = new Promise<void>((done) => (answer = done));
  await page.route("**/said", async (route) => {
    await held;
    await route.fulfill({ json: { refused: [] } }).catch(() => {});
  });
  await onScreen(page);
  await page.keyboard.press("y");
  await expect.poll(() => sent.length).toBe(1);
  await page.keyboard.press("u");
  await expect(page.locator(right)).toHaveCount(0);
  await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pagehide")));
  await expect.poll(() => sent.length).toBe(2);
  expect(sent[1]!.said).toEqual(sent[0]!.said.map(({ check, picture }) => ({ check, picture, say: "take_back", own: true, mine: true })));
  // The host may get it first: naming the other, it is the last word either way.
  expect(sent[1]!.after).toEqual([sent[0]!.id!]);
  answer();
});

for (const theme of ["light", "dark"] as const) {
  test(`still: what everything else is, ${theme}`, async ({ page, isMobile }) => {
    await page.emulateMedia({ colorScheme: theme });
    await show(page, REVIEW_PATH, WORK["needs-change"]!.world);
    await onScreen(page);
    await ask(page, isMobile);
    await expect(page).toHaveScreenshot(["review", "everything-else", `${theme}.png`]);
    await page.locator("[data-everything-say]").click();
    await expect(page.locator(panel)).toHaveAttribute("data-everything", "said");
    await expect(page).toHaveScreenshot(["review", "everything-else-said", `${theme}.png`]);
  });
}
