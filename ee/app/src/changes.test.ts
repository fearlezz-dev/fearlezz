import { describe, expect, test } from "bun:test";
import { alikeOf, answeredBy, changesOf, restOf, spotOf } from "./changes";
import { type Shown, picturesOf } from "./pictures";
import type { Comparison, Look, Picture, PictureChange, Run } from "./proof";

/** A still's comparison with a tint and parts keyed `keys`, each a box at `x`; what changed on it
 * is what those keys say, unless a test says it is another. */
const keyed = (tint: string | null, keys: [string, number][]): Comparison => ({
  verdict: "changed",
  still: true,
  size_before: [800, 600],
  size_after: [800, 600],
  total_before: 0,
  total_after: 0,
  max_shift: 0,
  max_shift_at: null,
  states_before: 1,
  states_after: 1,
  moments: [],
  pairs: [],
  ...(tint ? { tint } : {}),
  parts: keys.map(([key, x]) => ({ key, box: [x, 100, x + 40, 120] })),
  spots: [...(tint ? [tint] : []), ...keys.map(([key]) => key)].map((change) => ({ change, boxes: [[0, 0, 1, 1]] })),
});
const picture = (name: string, change: PictureChange, comparison: Comparison | null = null, extra: Partial<Picture> = {}): Picture => ({
  name,
  kind: "still",
  change,
  summary: "",
  before: change === "new" ? null : `looks/s/before/${name}`,
  after: change === "gone" ? null : `looks/s/after/${name}`,
  comparison,
  ...extra,
});
const look = (check: string, items: Picture[]): Look => ({ check, base_commit: "0123456", base_result: "passed", items });
const run = (looks: Look[]): Run => ({
  id: "r1",
  head: "abc1234",
  base: "main",
  source: { kind: "ci", job: "proof", run_id: 1, run_attempt: 1, runner_name: "runner" },
  state: "done",
  opened: 1,
  checks: looks.map((l) => ({ id: l.check, look: l })),
});

const accent = (x: number) => keyed("0f0e0d", [["c0000c", x]]);
// The tool took them screen by screen; the accent change shows on three, a rename on two.
const r = run([
  look("screens", [
    picture("card/desktop/light.png", "changed", accent(10)),
    picture("card/desktop/dark.png", "changed", keyed(null, [["fff000", 300]])),
    picture("menu/desktop/light.png", "changed", accent(200)),
    picture("menu/mobile/light.png", "changed", keyed(null, [["fff000", 30]])),
    picture("profile/desktop/light.png", "new"),
    picture("settings/desktop/light.png", "changed", accent(50)),
    picture("about/desktop/light.png", "same"),
    picture("billing/desktop/light.png", "changed", keyed(null, [["123456", 1]])),
  ]),
]);
const names = (list: { picture: { name: string } }[]) => list.map((p) => p.picture.name);

describe("changesOf", () => {
  test("pictures that show exactly the same are one change, the biggest first", () => {
    const changes = changesOf(r, picturesOf(r), new Set());
    expect(changes.map((c) => names(c.members))).toEqual([
      ["card/desktop/light.png", "menu/desktop/light.png", "settings/desktop/light.png"],
      ["card/desktop/dark.png", "menu/mobile/light.png"],
    ]);
  });

  test("the picture on which most changed is first, and holds those with some of it", () => {
    const more = run([
      look("screens", [
        picture("a.png", "changed", accent(1)),
        picture("b.png", "changed", keyed("0f0e0d", [["c0000c", 1], ["fff000", 9]])),
        picture("c.png", "changed", keyed(null, [["c0000c", 1]])),
      ]),
    ]);
    const [change, ...others] = changesOf(more, picturesOf(more), new Set());
    expect(names(change!.members)).toEqual(["b.png", "a.png", "c.png"]);
    expect(others).toEqual([]);
    // A yes on it answers for all; one on a picture with less never for one with more.
    const [b, a, c] = change!.members as [Shown, Shown, Shown];
    expect(names(answeredBy(b, change!.members))).toEqual(["b.png", "a.png", "c.png"]);
    expect(names(answeredBy(a, change!.members))).toEqual(["a.png", "c.png"]);
    expect(names(answeredBy(c, change!.members))).toEqual(["c.png"]);
    // A note is about what is seen, so it is only on those with exactly the same.
    expect(names(alikeOf(b, change!.members))).toEqual(["b.png"]);
  });

  test("pictures that only together show a third do not hold it, nor one its change twice", () => {
    const words = (...all: string[]): Comparison => ({ ...accent(1), spots: all.map((change) => ({ change, boxes: [] })) });
    const of = (...all: Comparison[]) => {
      const r = run([look("s", all.map((c, i) => picture(`${i}.png`, "changed", c)))]);
      return changesOf(r, picturesOf(r), new Set()).map((c) => names(c.members));
    };
    expect(of(words("aa", "bb"), words("cc", "dd"), words("aa", "cc"))).toEqual([]);
    expect(of(words("aa", "bb"), words("aa", "aa"))).toEqual([]);
    expect(of(words("aa"), words("aa", "aa"))).toEqual([["1.png", "0.png"]]);
  });

  // The keys are only the most common colours: other words in the same colours have the same.
  test("the same colours showing something else stay apart", () => {
    const showing = (change?: string): Comparison => {
      const { spots: _, ...rest } = accent(1);
      return change ? { ...rest, spots: [{ change, boxes: [] }] } : rest;
    };
    const all = run([look("s", ["aa", "bb", "aa", undefined, undefined].map((change, i) => picture(`${i}.png`, "changed", showing(change))))]);
    expect(changesOf(all, picturesOf(all), new Set()).map((c) => names(c.members))).toEqual([["0.png", "2.png"]]);
  });

  test("the same change in two checks is two, since a note is on one check", () => {
    const two = run([look("a", [picture("x.png", "changed", accent(1)), picture("y.png", "changed", accent(2))]), look("b", [picture("x.png", "changed", accent(1)), picture("y.png", "changed", accent(2))])]);
    expect(changesOf(two, picturesOf(two), new Set()).map((c) => c.check)).toEqual(["a", "b"]);
  });

  test("a flaky still, a film and a still that does not say its change join none", () => {
    const all = run([
      look("s", [
        picture("a.png", "changed", accent(1)),
        picture("f.png", "changed", accent(1), { flaky: true }),
        picture("f.webm", "changed", { ...accent(1), still: false }, { kind: "film" }),
        picture("p.png", "changed", keyed(null, [])),
      ]),
    ]);
    expect(changesOf(all, picturesOf(all), new Set())).toEqual([]);
  });

  test("a picture split off leaves its change, which ends when one is left", () => {
    const apart = new Set(["screens/menu/desktop/light.png", "screens/card/desktop/dark.png"]);
    const changes = changesOf(r, picturesOf(r), apart);
    expect(changes.map((c) => names(c.members))).toEqual([["card/desktop/light.png", "settings/desktop/light.png"]]);
    expect(names(restOf(r, picturesOf(r), changes))).toContain("menu/desktop/light.png");
    expect(names(restOf(r, picturesOf(r), changes))).toContain("card/desktop/dark.png");
  });
});

describe("restOf", () => {
  test("the rest follows the tool's order, screen by screen, not the kind of change", () => {
    const changes = changesOf(r, picturesOf(r), new Set());
    expect(names(restOf(r, picturesOf(r), changes))).toEqual(["profile/desktop/light.png", "about/desktop/light.png", "billing/desktop/light.png"]);
  });

  test("a screen's variants stay together, light before dark", () => {
    const v = run([
      look("s", [
        picture("home/desktop/dark.png", "changed"),
        picture("team/desktop/light.png", "changed"),
        picture("home/desktop/light.png", "changed"),
      ]),
    ]);
    expect(names(restOf(v, picturesOf(v), []))).toEqual(["home/desktop/light.png", "home/desktop/dark.png", "team/desktop/light.png"]);
  });
});

describe("spotOf", () => {
  test("the box around a picture's parts, with room, kept on the picture", () => {
    const p = picturesOf(run([look("s", [picture("a.png", "changed", keyed(null, [["c0000c", 0], ["c0000c", 700]]))])]))[0]!;
    expect(spotOf(p)).toEqual([0, 84, 756, 136]);
  });
});
