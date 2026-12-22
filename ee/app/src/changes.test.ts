import { describe, expect, test } from "bun:test";
import { alikeOf, answeredBy, changesOf, restOf, spotOf } from "./changes";
import { type Shown, picturesOf } from "./pictures";
import type { Comparison, Look, Picture, PictureChange, Run, Spot } from "./proof";

/** A spot that says `change`, the `i`th in a row. */
const spot = (change: string, i: number): Spot => ({ change, boxes: [[i * 100, 0, i * 100 + 50, 20]] });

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
  spots: [...(tint ? [tint] : []), ...keys.map(([key]) => key)].map(spot),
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
    expect(names(answeredBy(b, change!))).toEqual(["b.png", "a.png", "c.png"]);
    expect(names(answeredBy(a, change!))).toEqual(["a.png", "c.png"]);
    expect(names(answeredBy(c, change!))).toEqual(["c.png"]);
    // A note is about what is seen, so it is only on those with exactly the same.
    expect(names(alikeOf(b, change!))).toEqual(["b.png"]);
  });

  test("pictures that only together show a third do not hold it, nor one its change twice", () => {
    const words = (...all: string[]): Comparison => ({ ...accent(1), spots: all.map(spot) });
    const of = (...all: Comparison[]) => {
      const r = run([look("s", all.map((c, i) => picture(`${i}.png`, "changed", c)))]);
      return changesOf(r, picturesOf(r), new Set()).map((c) => names(c.members));
    };
    expect(of(words("aa", "bb"), words("cc", "dd"), words("aa", "cc"))).toEqual([]);
    expect(of(words("aa", "bb"), words("aa", "aa"))).toEqual([]);
    expect(of(words("aa"), words("aa", "aa"))).toEqual([["1.png", "0.png"]]);
    // Nor one on which the same lies otherwise: something is not where it was seen.
    const apart: Comparison = { ...accent(1), spots: [spot("aa", 0), spot("bb", 2)] };
    expect(of(words("aa", "bb", "cc"), apart)).toEqual([]);
    expect(of(words("aa", "bb", "cc"), words("bb", "cc"))).toEqual([["0.png", "1.png"]]);
  });

  // The page's store edits the pictures it holds in place when a run says something new.
  test("spots edited in place are read again, so an old answer never stands", () => {
    const words = (...all: string[]): Comparison => ({ ...accent(1), spots: all.map(spot) });
    const all = run([look("s", [picture("a.png", "changed", words("x", "y")), picture("b.png", "changed", words("x")), picture("c.png", "changed", words("x"))])]);
    const changed = () => changesOf(all, picturesOf(all), new Set())[0]!;
    expect(names(answeredBy(changed().members[0]!, changed()))).toEqual(["a.png", "b.png", "c.png"]);
    all.checks[0]!.look!.items[1]!.comparison!.spots![0]!.change = "z";
    expect(names(answeredBy(changed().members[0]!, changed()))).toEqual(["a.png", "c.png"]);
  });

  test("hundreds of pictures that share nearly everything are grouped in no time", () => {
    const shared = Array.from({ length: 99 }, (_, i) => String(i).padStart(64, "0"));
    const all = run([look("s", Array.from({ length: 300 }, (_, n) => picture(`${n}.png`, "changed", { ...accent(1), spots: [...shared, `own ${n}`].map(spot) })))]);
    const started = performance.now();
    expect(changesOf(all, picturesOf(all), new Set())).toEqual([]);
    expect(performance.now() - started).toBeLessThan(3000);
  });

  // The keys are only the most common colours: other words in the same colours have the same.
  test("the same colours showing something else stay apart", () => {
    const showing = (change?: string): Comparison => {
      const { spots: _, ...rest } = accent(1);
      return change ? { ...rest, spots: [spot(change, 0)] } : rest;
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
