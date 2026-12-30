import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { hoped } from "./hopes";
import { resolveNote } from "./notes";
import { type Shown, picturesOf } from "./pictures";
import type { Check, Comparison, Note, Picture, Run, SaidAsk, Snapshot } from "./proof";
import { canAccept, canSay, carried, changedSince, covered, isViewer, localBy, lookAgain, looksRight, mayTakeBack, opening, roleOf, standingOf, toLookAt, unstableOf, verdictOf } from "./review";

const picture: Picture = {
  name: "card.png",
  kind: "still",
  change: "changed",
  summary: "",
  before: "looks/s/before/card.png",
  after: "looks/s/after/card.png",
  comparison: null,
};
const run = (id: string, head: string, key: string): Run => ({
  id,
  head,
  base: "main",
  source: { kind: "ci", job: "proof", run_id: 1, run_attempt: 1, runner_name: "runner" },
  state: "done",
  opened: 1,
  checks: [
    { id: "screens", look: { check: "screens", base_commit: "b", base_result: "passed", items: [picture] }, keys: { "card.png": key } },
  ],
});
const state = (runs: Run[]): Snapshot => ({
  seq: 1,
  work: { repository: "owner/repo", branch: "feat/x" },
  runs,
  verdicts: [
    { check: "screens", picture: "card.png", key: "k1", by: "writer", at: 1, run: "r1", head: "aaa1111" },
  ],
});

describe("verdictOf", () => {
  test("a verdict holds for the same content on any run, and says where it came from", () => {
    const first = run("r1", "aaa1111", "k1");
    const later = run("r2", "bbb2222", "k1");
    const other = run("r3", "ccc3333", "k2");
    const s = state([other, later, first]);
    const shown = (r: Run) => picturesOf(r)[0]!;
    expect(verdictOf(s, first, shown(first))?.by).toBe("writer");
    expect(carried(verdictOf(s, first, shown(first))!, first)).toBe("");
    expect(carried(verdictOf(s, later, shown(later))!, later)).toBe("carried over from an earlier push (aaa1111)");
    expect(verdictOf(s, other, shown(other))).toBeUndefined();
  });
});

describe("who looks", () => {
  test("the host's line for each role is picked by what the person may do", () => {
    const title = { read: "1 picture waits for a look at aaa1111", write: "1 picture waits for your look at aaa1111", admin: "x" };
    expect(title[roleOf({ login: "w", role: "write" })]).toBe("1 picture waits for your look at aaa1111");
    expect(title[roleOf({ login: null })]).toBe("1 picture waits for a look at aaa1111");
    expect(title[roleOf("shared")]).toBe("1 picture waits for a look at aaa1111");
    expect(roleOf(undefined)).toBe("read");
    expect(canSay({ login: "w", role: "write" })).toBe(true);
    expect(canSay({ login: "r", role: "read" })).toBe(false);
    expect(canAccept({ login: "w", role: "write" })).toBe(false);
    expect(canAccept({ login: "a", role: "admin" })).toBe(true);
  });

  test("only a viewer as the host answers it is taken", () => {
    expect(isViewer({ login: null })).toBe(true);
    expect(isViewer({ login: "w", role: "write" })).toBe(true);
    expect(isViewer({ login: "w", role: "owner" })).toBe(false);
    expect(isViewer({ login: "w" })).toBe(false);
    expect(isViewer({ error: "sign in" })).toBe(false);
    expect(isViewer(null)).toBe(false);
  });
});

const note = (id: string, picture: string, state: "open" | "resolved" = "open") => ({
  id,
  check: "screens",
  picture,
  run: "r1",
  head: "aaa1111",
  side: "after" as const,
  region: { x: 0, y: 0, w: 1, h: 1 },
  words: "too tight",
  by: "writer",
  at: 2,
  state,
});

describe("needs change", () => {
  test("an open note on a picture outweighs looks right, until it is resolved", () => {
    const first = run("r1", "aaa1111", "k1");
    const shown = picturesOf(first)[0]!;
    expect(standingOf(state([first]), first, shown)).toBe("looks_right");
    const noted = { ...state([first]), notes: [note("n1", "card.png")] };
    expect(standingOf(noted, first, shown)).toBe("needs_change");
    const resolved = { ...state([first]), notes: [note("n1", "card.png", "resolved")] };
    expect(standingOf(resolved, first, shown)).toBe("looks_right");
    expect(standingOf({ ...resolved, verdicts: [] }, first, shown)).toBe("none");
  });
});

describe("a local run", () => {
  test("says who ran it, and a CI run is no one's", () => {
    const local: Run = { ...run("l1", "abc", "k"), source: { kind: "local", login: "writer" } };
    expect(localBy(local)).toBe("writer");
    expect(localBy({ ...local, source: { kind: "local", login: "" } })).toBe("a developer");
    expect(localBy(run("c1", "abc", "k"))).toBeUndefined();
  });
});

describe("opening", () => {
  const leg = (id: string, head: string, pictures: boolean): Run => ({ ...run(id, head, "k1"), checks: pictures ? run(id, head, "k1").checks : [{ id: "tests/macos" }] });

  test("a head proved in legs opens on the newest leg with pictures to look at", () => {
    expect(opening([leg("macos", "aaa1111", false), leg("linux", "aaa1111", true)])?.id).toBe("linux");
  });

  test("a rerun shows as it opens, even before it has pictures", () => {
    const rerun = { ...leg("again", "aaa1111", false), source: { kind: "ci", job: "proof", run_id: 1, run_attempt: 2, runner_name: "runner" } } as Run;
    expect(opening([rerun, leg("linux", "aaa1111", true)])?.id).toBe("again");
  });

  test("otherwise the newest run, and never a run of an earlier head", () => {
    expect(opening([leg("macos", "bbb2222", false), leg("linux", "aaa1111", true)])?.id).toBe("macos");
    expect(opening([])).toBeUndefined();
  });
});

describe("changed since", () => {
  const first = run("r1", "aaa1111", "k1");
  const other = run("r3", "ccc3333", "k2");
  const shown = (r: Run) => picturesOf(r)[0]!;

  test("a picture whose content changed after it looked right says who said so", () => {
    const since = changedSince(state([other, first]), other, shown(other));
    expect(since?.verdict?.by).toBe("writer");
    expect(since?.notes).toEqual([]);
  });

  test("a picture that looks right as it is has not changed since", () => {
    expect(changedSince(state([first]), first, shown(first))).toBeUndefined();
  });

  test("an open note made on other content says it changed since; one on this content does not", () => {
    const s = { ...state([other, first]), verdicts: [], notes: [note("n1", "card.png"), { ...note("n2", "card.png"), run: "r3", head: "ccc3333" }] };
    expect(changedSince(s, other, shown(other))).toEqual({ verdict: undefined, notes: ["n1"] });
  });

  test("a picture its run found the same as the one that looked right keeps the verdict", () => {
    const found = (same: boolean): Run => ({ ...other, checks: [{ ...other.checks[0]!, since: { "card.png": { k1: same } } }] });
    const same = found(true);
    expect(verdictOf(state([same, first]), same, shown(same))?.run).toBe("r1");
    expect(changedSince(state([same, first]), same, shown(same))).toBeUndefined();
    const changed = found(false);
    expect(verdictOf(state([changed, first]), changed, shown(changed))).toBeUndefined();
    expect(changedSince(state([changed, first]), changed, shown(changed))?.verdict?.run).toBe("r1");
  });

  test("an open note on a picture its run found the same is no change since", () => {
    const same: Run = { ...other, checks: [{ ...other.checks[0]!, since: { "card.png": { k1: true } } }] };
    const s = { ...state([same, first]), verdicts: [], notes: [note("n1", "card.png")] };
    expect(changedSince(s, same, shown(same))).toBeUndefined();
  });

  test("a note whose run the page does not hold says nothing", () => {
    const s = { ...state([other]), verdicts: [], notes: [note("n1", "card.png")] };
    expect(changedSince(s, other, shown(other))).toBeUndefined();
  });
});

describe("covered", () => {
  const variant = (name: string, fields: Partial<Picture> = {}): Picture => ({
    ...picture,
    name,
    kind: name.endsWith(".webm") ? "film" : "still",
    before: `looks/s/before/${name}`,
    after: `looks/s/after/${name}`,
    ...fields,
  });
  const look = (items: Picture[]): Run => ({
    ...run("r1", "aaa1111", "k1"),
    checks: [{ id: "screens", look: { check: "screens", base_commit: "b", base_result: "passed", items } }],
  });
  const all = picturesOf(
    look([
      variant("card/desktop/light.webm"),
      variant("card/desktop/light.png"),
      variant("card/desktop/dark.png"),
      variant("card/mobile/light.png"),
      variant("card/mobile/dark.png", { change: "same" }),
    ]),
  );
  const named = (list: { picture: Picture }[]) => list.map((p) => p.picture.name);
  const film = all.find((p) => p.picture.name === "card/desktop/light.webm")!;
  const still = all.find((p) => p.picture.name === "card/desktop/dark.png")!;

  test("a film's looks right reaches the still of its viewport and theme", () => {
    expect(named(covered(film, all, "this"))).toEqual(["card/desktop/light.webm", "card/desktop/light.png"]);
    expect(named(covered(still, all, "this"))).toEqual(["card/desktop/dark.png"]);
  });

  test("a viewport, a theme or the whole screen, only what is to look at", () => {
    expect(named(covered(still, all, "viewport"))).toEqual(["card/desktop/dark.png", "card/desktop/light.webm", "card/desktop/light.png"]);
    expect(named(covered(film, all, "theme"))).toEqual(["card/desktop/light.webm", "card/desktop/light.png", "card/mobile/light.png"]);
    expect(named(covered(still, all, "screen"))).toEqual([
      "card/desktop/dark.png",
      "card/desktop/light.webm",
      "card/desktop/light.png",
      "card/mobile/light.png",
    ]);
  });
});

describe("same inputs", () => {
  const keyed = (r: Run, inputs: string): Run => ({
    ...r,
    checks: r.checks.map((c) => ({ ...c, entry: { id: "screens", key: inputs, run: "true", stage: "look", outcome: "passed", seconds: 1 } as Check })),
  });
  const shown = (r: Run) => picturesOf(r)[0]!;
  test("a verdict holds on a picture that differs when its check read the same inputs, and marks it unstable", () => {
    const first = keyed(run("r1", "aaa1111", "k1"), "in1");
    const later = keyed(run("r2", "bbb2222", "k2"), "in1");
    const s = state([later, first]);
    expect(verdictOf(s, later, shown(later))?.run).toBe("r1");
    expect(unstableOf(s, later, shown(later))).toBe(true);
    expect(changedSince(s, later, shown(later))).toBeUndefined();
    expect(unstableOf(s, first, shown(first))).toBe(false);
  });
  test("other inputs, or a run the page does not hold, keep a picture that differs waiting", () => {
    const first = keyed(run("r1", "aaa1111", "k1"), "in1");
    const styled = keyed(run("r2", "bbb2222", "k2"), "in2");
    expect(verdictOf(state([styled, first]), styled, shown(styled))).toBeUndefined();
    const alone = keyed(run("r2", "bbb2222", "k2"), "in1");
    expect(verdictOf(state([alone]), alone, shown(alone))).toBeUndefined();
  });
});

describe("toLookAt", () => {
  const late = (max_shift: number, tail: number | null, total_after = 3, longer?: number): Shown =>
    picturesOf({
      ...run("r1", "aaa1111", "k1"),
      checks: [
        {
          id: "screens",
          look: {
            check: "screens",
            base_commit: "b",
            base_result: "passed",
            items: [{ ...picture, name: "a.webm", kind: "film", change: "timing", comparison: { verdict: "timing", max_shift, tail, total_before: 3, total_after, longer } as Comparison }],
          },
        },
      ],
    })[0]!;
  test("a film only a little late waits for nobody; a much later one, or one without its tail, waits", () => {
    expect(toLookAt(late(0.3, -0.2))).toBe(false);
    expect(toLookAt(late(-0.9, 0))).toBe(false);
    expect(toLookAt(late(1.4, 0))).toBe(true);
    expect(toLookAt(late(0, 1.5))).toBe(true);
    expect(toLookAt(late(0.2, null))).toBe(true);
    expect(toLookAt(late(0.9, 0.9, 7.5))).toBe(true);
  });
  test("time a check called free, such as a load, makes no film late, and hides no slower step", () => {
    expect(toLookAt(late(0.3, 0, 7.5, 0.3))).toBe(false);
    expect(toLookAt(late(0.9, 0.9, 3, 1.4))).toBe(true);
  });
});

/** The made up cases the proof model answers too (`varies.json`, whose README says how it reads). */
const VARIES = JSON.parse(readFileSync(new URL("../../../crates/fearlezz/tests/fixtures/compare/varies.json", import.meta.url), "utf8")) as {
  film: Picture;
  cases: { what: string; asks: boolean; with: Record<string, unknown> }[];
};
/** `fields` merged into `into`; null takes a field away. */
const merged = (into: Record<string, unknown>, fields: Record<string, unknown>): Record<string, unknown> => {
  const out = { ...into };
  for (const [name, value] of Object.entries(fields)) {
    if (value === null) delete out[name];
    else if (typeof value === "object" && !Array.isArray(value)) out[name] = merged((out[name] ?? {}) as Record<string, unknown>, value as Record<string, unknown>);
    else out[name] = value;
  }
  return out;
};
const shownOf = (items: Picture[]) =>
  picturesOf({ ...run("r1", "aaa1111", "k1"), checks: [{ id: "screens", look: { check: "screens", base_commit: "b", base_result: "passed", items } }] });

describe("a film that varies by itself", () => {
  test("waits for nobody only when the base explains all of it, as the proof model says", () => {
    expect(VARIES.cases.length).toBeGreaterThan(20);
    const answers = VARIES.cases.map((c) => [c.what, toLookAt(shownOf([merged(VARIES.film as unknown as Record<string, unknown>, c.with) as unknown as Picture])[0]!)]);
    expect(answers).toEqual(VARIES.cases.map((c) => [c.what, c.asks]));
  });

  test("never asks for another look over an earlier looks right, only over an earlier note, and keeps both", () => {
    const name = VARIES.film.name;
    const pushed = (id: string, film: Picture): Run => ({
      ...run(id, id, ""),
      checks: [{ id: "screens", look: { check: "screens", base_commit: "b", base_result: "passed", items: [film] }, keys: { [name]: `film-${id}` } }],
    });
    const case_ = (asks: boolean) => VARIES.cases.find((c) => c.asks === asks)!;
    const film = (asks: boolean) => merged(VARIES.film as unknown as Record<string, unknown>, case_(asks).with) as unknown as Picture;
    const verdicts = [{ check: "screens", picture: name, key: "film-r1", by: "writer", at: 1, run: "r1", head: "r1" }];
    const notes = [{ id: "n1", check: "screens", picture: name, side: "after" as const, words: "too low", by: "writer", at: 2, run: "r1", head: "r1", state: "open" as const }];
    const answer = (asks: boolean, noted: boolean) => {
      const now = pushed("r2", film(asks));
      const s = { ...state([now, pushed("r1", film(true))]), verdicts, notes: noted ? notes : [] } as unknown as Snapshot;
      const p = picturesOf(now)[0]!;
      const since = changedSince(s, now, p);
      return { again: lookAgain(s, now, p), said: since?.verdict?.by, notes: since?.notes };
    };
    expect(answer(false, false)).toEqual({ again: false, said: "writer", notes: [] });
    expect(answer(false, true)).toEqual({ again: true, said: "writer", notes: ["n1"] });
    expect(answer(true, false)).toEqual({ again: true, said: "writer", notes: [] });
  });

  test("a person takes back only their own looks right on it, and anyone who may say it one on another picture", () => {
    const name = VARIES.film.name;
    const film = (asks: boolean) => merged(VARIES.film as unknown as Record<string, unknown>, VARIES.cases.find((c) => c.asks === asks)!.with) as unknown as Picture;
    const said = (key: string, by: string) => ({ check: "screens", picture: name, key, by, at: 1, run: "r1", head: "r1" });
    const may = (asks: boolean, by: string, ...verdicts: ReturnType<typeof said>[]) => {
      const now: Run = {
        ...run("r2", "r2", ""),
        checks: [{ id: "screens", look: { check: "screens", base_commit: "b", base_result: "passed", items: [film(asks)] }, keys: { [name]: "now" } }],
      };
      return mayTakeBack({ ...state([now]), verdicts }, now, picturesOf(now)[0]!, { login: by, role: "write" });
    };
    // Its own yes, also one from before the film changed.
    expect(may(false, "writer", said("now", "writer"))).toBe(true);
    expect(may(false, "writer", said("then", "writer"))).toBe(true);
    expect(may(false, "writer", said("then", "admin"), said("now", "writer"))).toBe(true);
    expect(may(false, "admin", said("now", "writer"))).toBe(false);
    expect(may(false, "writer")).toBe(false);
    // As it is on every other picture.
    expect(may(true, "admin", said("now", "writer"))).toBe(true);
    expect(may(true, "writer", said("then", "writer"))).toBe(false);
  });

  test("comes after the changes a person looks at", () => {
    const names = shownOf([VARIES.film, { ...picture, name: "b.png" }]).map((p) => p.picture.name);
    expect(names).toEqual(["b.png", "home.webm"]);
  });
});

describe("a change of hundreds of pictures", () => {
  test("asking where each stands goes through the verdicts once, not once per picture", () => {
    const many = 300;
    const items = Array.from({ length: many }, (_, k): Picture => ({ ...picture, name: `card-${k}.png` }));
    const r = run("r1", "aaa1111", "");
    r.checks[0]!.look = { ...r.checks[0]!.look!, items };
    r.checks[0]!.keys = Object.fromEntries(items.map((p) => [p.name, `k-${p.name}`]));
    let read = 0;
    const verdicts = items.map((p) => ({
      check: "screens",
      get picture() {
        read += 1;
        return p.name;
      },
      key: `k-${p.name}`,
      by: "writer",
      at: 1,
      run: "r1",
      head: "aaa1111",
    }));
    const s: Snapshot = { ...state([r]), verdicts };
    for (const p of picturesOf(r)) expect(standingOf(s, r, p)).toBe("looks_right");
    expect(read).toBeLessThanOrEqual(many);
  });
});

describe("what a looks right says of notes", () => {
  const names = ["card.png", "menu.png"];
  const first = run("r1", "aaa1111", "k1");
  const both: Run = {
    ...first,
    checks: [{ id: "screens", look: { ...first.checks[0]!.look!, items: names.map((name) => ({ ...picture, name })) }, keys: { "card.png": "k1", "menu.png": "k2" } }],
  };
  const [card, menu] = picturesOf(both) as [Shown, Shown];
  const note = (id: string, fields: Partial<Note> = {}): Note => ({
    id,
    check: "screens",
    picture: "card.png",
    run: "r1",
    head: "aaa1111",
    side: "after",
    region: { x: 0, y: 0, w: 1, h: 1 },
    words: "Too tight",
    by: "admin",
    at: 5,
    state: "open",
    ...fields,
  });
  const holding = (...notes: Note[]): Snapshot => ({ ...state([both]), verdicts: [], notes });
  const TIGHT = "56552541b1b1eb65";

  let sent: { body: SaidAsk; answer: () => void }[] = [];
  const real = globalThis.fetch;
  beforeEach(() => {
    sent = [];
    globalThis.fetch = ((_: string, init: RequestInit) =>
      new Promise<Response>((done) => sent.push({ body: JSON.parse(String(init.body)), answer: () => done(new Response('{"refused":[]}')) }))) as typeof fetch;
  });
  const settle = () => new Promise((done) => setTimeout(done, 0));
  afterEach(async () => {
    // Every ask is answered, also those of a test that failed, so none holds up the next test's.
    for (let k = 0; k < sent.length; k++) {
      sent[k]!.answer();
      await settle();
    }
    globalThis.fetch = real;
  });
  /** What the ask `k` says it showed on each of its pictures. */
  const showed = (k: number) => sent[k]!.body.said.map((s) => [s.picture, s.notes]);

  test("it names each open note the page showed on the picture, by its words too, and says so when there is none", async () => {
    const said = looksRight(holding(note("n1", { also: ["menu.png"] }), note("n2"), note("old", { state: "resolved" })), both, [card, menu], "writer");
    await settle();
    expect(showed(0)).toEqual([
      ["card.png", [{ id: "n1", words: TIGHT }, { id: "n2", words: TIGHT }]],
      ["menu.png", [{ id: "n1", words: TIGHT }]],
    ]);
    sent[0]!.answer();
    await said;
    const none = looksRight(holding(), both, [card], "writer");
    await settle();
    expect(showed(1)).toEqual([["card.png", []]]);
    sent[1]!.answer();
    await none;
  });

  test("one that waits behind another still says what its own press showed, not what came since", async () => {
    const all = [looksRight(holding(), both, [card], "writer")];
    await settle();
    all.push(looksRight(holding(), both, [menu], "writer"));
    await settle();
    // Another person's note reaches the page, and the next press is made with it there to read.
    all.push(looksRight(holding(note("n1", { also: ["menu.png"] })), both, [card], "writer"));
    sent[0]!.answer();
    await settle();
    expect(showed(1)).toEqual([
      ["menu.png", []],
      ["card.png", [{ id: "n1", words: TIGHT }]],
    ]);
    sent[1]!.answer();
    await Promise.all(all);
  });

  test("a note the person's own press before it settles is named still, until the host took that one", async () => {
    const shared = holding(note("n1", { also: ["menu.png"] }));
    const first = looksRight(shared, both, [card], "writer");
    await settle();
    // The page no longer shows it, but the host may refuse the first over another note, and then has it.
    const second = looksRight(hoped(shared), both, [menu], "writer");
    sent[0]!.answer();
    await first;
    await settle();
    expect(showed(1)).toEqual([["menu.png", [{ id: "n1", words: TIGHT }]]]);
    sent[1]!.answer();
    await second;
    const third = looksRight(holding(), both, [menu], "writer");
    await settle();
    expect(showed(2)).toEqual([["menu.png", []]]);
    sent[2]!.answer();
    await third;
  });

  test("a note that only let go of the picture, or is being resolved, is named still too", async () => {
    const shared = holding(note("n1", { also: ["menu.png"] }), note("n2", { picture: "menu.png", words: "Much too tight" }));
    const first = looksRight(shared, both, [menu], "writer");
    await settle();
    // Said again after an undo: leaving the page sends only this one.
    const again = looksRight(hoped(shared), both, [menu], "writer");
    sent[0]!.answer();
    await first;
    await settle();
    expect(new Set(sent[1]!.body.said[0]!.notes!.map((n) => n.id))).toEqual(new Set(["n1", "n2"]));
    sent[1]!.answer();
    await again;

    const alone = holding(note("n1", { also: ["menu.png"] }));
    const resolved = resolveNote(alone, alone.notes![0]!, "writer");
    await settle();
    // Another person's words come meanwhile: what it names is what the person read.
    const edited = holding(note("n1", { also: ["menu.png"], words: "Much too tight" }));
    const after = looksRight(hoped(edited), both, [menu], "writer");
    sent[2]!.answer();
    await resolved;
    await settle();
    expect(showed(3)).toEqual([["menu.png", [{ id: "n1", words: TIGHT }]]]);
    sent[3]!.answer();
    await after;
  });

  test("words given anew are other words", async () => {
    const said = looksRight(holding(note("n1", { words: "Much too tight" })), both, [card], "writer");
    await settle();
    expect(showed(0)).toEqual([["card.png", [{ id: "n1", words: "ecd53f2709502a7e" }]]]);
    sent[0]!.answer();
    await said;
  });

  test("one's own note still on its way has no id of the host yet, so its words name it", async () => {
    const said = looksRight(holding(note("pending-1", { by: "writer" })), both, [card], "writer");
    await settle();
    expect(showed(0)).toEqual([["card.png", [{ words: TIGHT }]]]);
    sent[0]!.answer();
    await said;
  });

  test("everything that was left settles no note, so it names none", async () => {
    const said = looksRight(holding(note("n1")), both, [menu], "writer", true);
    await settle();
    expect(sent[0]!.body.said).toEqual([{ check: "screens", picture: "menu.png", say: "looks_right", key: "k2" }]);
    sent[0]!.answer();
    await said;
  });
});
