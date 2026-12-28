import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { countOf, leftOf, outOf, screensIn, stillLeft } from "./left";
import { picturesOf } from "./pictures";
import type { Note, Picture, Run, Snapshot } from "./proof";

const picture = (name: string, fields: Partial<Picture> = {}): Picture => ({
  name,
  kind: "still",
  change: "changed",
  summary: "",
  before: `before/${name}`,
  after: `after/${name}`,
  comparison: null,
  ...fields,
});
const run = (items: Picture[], keys: Record<string, string> = Object.fromEntries(items.map((p) => [p.name, `${p.name} 1`]))): Run => ({
  id: "r1",
  head: "aaa1111",
  base: "main",
  source: { kind: "ci", job: "proof", run_id: 1, run_attempt: 1, runner_name: "runner" },
  state: "done",
  opened: 1,
  checks: [{ id: "screens", look: { check: "screens", base_commit: "b", base_result: "passed", items }, keys }],
});
const state = (r: Run, fields: Partial<Snapshot> = {}): Snapshot => ({ seq: 1, work: { repository: "owner/repo", branch: "feat/x" }, runs: [r], ...fields });
const right = (name: string) => ({ check: "screens", picture: name, key: `${name} 1`, by: "writer", at: 1, run: "r1", head: "aaa1111" });
const note = (name: string, also: string[] = []): Note => ({
  id: `n-${name}`,
  check: "screens",
  picture: name,
  run: "r1",
  head: "aaa1111",
  side: "after",
  region: { x: 0, y: 0, w: 1, h: 1 },
  words: "Too tight",
  by: "writer",
  at: 1,
  state: "open",
  also,
});
const names = (left: ReturnType<typeof leftOf>) => left.list.map((k) => k.shown.picture.name);
const none = () => false;

/** The film of the made up cases the proof model answers too, which varies by itself, and the same
 * film without what says so, which waits for a look. */
const VARIES = (JSON.parse(readFileSync(new URL("../../../crates/fearlezz/tests/fixtures/compare/varies.json", import.meta.url), "utf8")) as { film: Picture }).film;
const ASKS: Picture = { ...VARIES, varies: null };

describe("leftOf", () => {
  test("only what still waits for a look: never the same, flaky, or one that looks right", () => {
    const r = run([picture("a.png"), picture("same.png", { change: "same" }), picture("flaky.png", { flaky: true }), picture("right.png"), picture("film.webm", { kind: "film" })]);
    expect(names(leftOf(state(r, { verdicts: [right("right.png")] }), r, picturesOf(r), none))).toEqual(["a.png", "film.webm"]);
  });

  test("a picture with an open note, also one made on another, is left out and counted", () => {
    const r = run([picture("a.png"), picture("b.png"), picture("c.png")]);
    const left = leftOf(state(r, { notes: [note("a.png", ["b.png"])] }), r, picturesOf(r), none);
    expect(names(left)).toEqual(["c.png"]);
    expect(left.noted).toBe(2);
  });

  test("words not sent yet and files not in yet keep a picture out", () => {
    const r = run([picture("a.png"), picture("b.png"), picture("c.png")], { "a.png": "a 1", "b.png": "b 1" });
    const left = leftOf(state(r), r, picturesOf(r), (key) => key.endsWith("a.png"));
    expect(names(left)).toEqual(["b.png"]);
    expect([left.unsent, left.missing]).toEqual([1, 1]);
  });

  // Each beside the same film without its evidence, which is in it unless its note keeps it out.
  test("a film that varies by itself is never in it, whatever was said of it before", () => {
    const [film, other] = [VARIES.name, "asks.webm"];
    const r = run([picture("a.png"), VARIES, { ...ASKS, name: other }]);
    const before = [film, other].map((name) => ({ ...right(name), key: `${name} 0`, run: "r0", head: "bbb2222" }));
    const all = (fields: Partial<Snapshot>) => names(leftOf(state(r, fields), r, picturesOf(r), none));
    expect(all({})).toEqual(["a.png", other]);
    expect(all({ verdicts: before })).toEqual(["a.png", other]);
    expect(all({ notes: [note(film)] })).toEqual(["a.png", other]);
    expect(all({ verdicts: before, notes: [note(film), note(other)] })).toEqual(["a.png"]);
  });

  test("an open note on a film that varies by itself is counted apart, and changes nothing else", () => {
    const [film, other] = [VARIES.name, "asks.webm"];
    const r = run([picture("a.png"), VARIES, { ...ASKS, name: other }]);
    const left = (...notes: Note[]) => leftOf(state(r, { notes }), r, picturesOf(r), none);
    const counts = (l: ReturnType<typeof leftOf>) => [names(l).length, l.noted, l.varying];
    expect(counts(left())).toEqual([2, 0, 0]);
    expect(counts(left(note(film)))).toEqual([2, 0, 1]);
    expect(counts(left({ ...note(film), state: "resolved" }))).toEqual([2, 0, 0]);
    expect(counts(left(note(other, [film])))).toEqual([1, 1, 1]);
    // The host lets a note on a film that did not change, or is flaky, lapse.
    const quiet = run([{ ...VARIES, change: "same" }, { ...VARIES, name: "flaky.webm", flaky: true }]);
    expect(leftOf(state(quiet, { notes: [note(film, ["flaky.webm"])] }), quiet, picturesOf(quiet), none).varying).toBe(0);
  });
});

describe("stillLeft", () => {
  test("what came since is not in it, and what changed or was judged since falls out", () => {
    const first = run([picture("a.png"), picture("b.png"), picture("c.png")]);
    const kept = leftOf(state(first), first, picturesOf(first), none).list;
    const now = run([picture("a.png"), picture("b.png"), picture("c.png"), picture("new.png")], { "a.png": "a.png 1", "b.png": "b.png 2", "c.png": "c.png 1", "new.png": "n" });
    const still = stillLeft(kept, leftOf(state(now, { verdicts: [right("c.png")] }), now, picturesOf(now), none));
    expect(still.list.map((p) => p.picture.name)).toEqual(["a.png"]);
    expect([still.out, still.more]).toEqual([2, 2]);
  });

  test("a film found to vary by itself falls out, and one that no longer does is not in it", () => {
    const [asks, varies] = [run([picture("a.png"), ASKS]), run([picture("a.png"), VARIES])];
    const left = (r: Run) => leftOf(state(r), r, picturesOf(r), none);
    const found = stillLeft(left(asks).list, left(varies));
    expect([found.list.map((p) => p.picture.name), found.out, found.more]).toEqual([["a.png"], 1, 0]);
    const lost = stillLeft(left(varies).list, left(asks));
    expect([lost.list.map((p) => p.picture.name), lost.out, lost.more]).toEqual([["a.png"], 0, 1]);
  });
});

test("what stays out is said with why, and that a note on a film that varies by itself still blocks", () => {
  const left = { list: [], noted: 0, unsent: 0, missing: 0, varying: 0 };
  expect(outOf(left)).toEqual([]);
  expect(outOf({ ...left, noted: 2, unsent: 1, missing: 1 })).toEqual(["2 with an open note: left as they are", "1 with a note you have not sent: left as it is", "1 still arriving: left as it is"]);
  expect(outOf({ ...left, varying: 1 })).toEqual(["1 film that varies by itself has an open note: the review waits until it is resolved"]);
  expect(outOf({ ...left, noted: 1, varying: 2 })).toEqual(["1 with an open note: left as it is", "2 films that vary by themselves have open notes: the review waits until they are resolved"]);
});

test("the count names pictures and films apart, and the screens once each", () => {
  const r = run([picture("card/light.png"), picture("card/dark.png"), picture("list/light.png"), picture("open.webm", { kind: "film" })]);
  expect(countOf(picturesOf(r))).toBe("3 pictures and 1 film");
  expect(countOf(picturesOf(r).slice(0, 1))).toBe("1 picture");
  expect(screensIn(picturesOf(r)).slice(0, 2)).toEqual(["card", "list"]);
});
