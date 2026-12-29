import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { Feed, GATHER_MS, apply, applyWork, connect, namedTests, stateOf } from "./live";
import type { Case, Check, Live, PictureVerdict, Review, Run, Snapshot } from "./proof";

const run: Run = {
  id: "r1",
  head: "abc1234",
  base: "main",
  source: { kind: "ci", job: "proof", run_id: 1, run_attempt: 1, runner_name: "runner" },
  state: "running",
  opened: 100,
  checks: [{ id: "fmt" }, { id: "tests" }],
};
const snapshot: Snapshot = {
  seq: 3,
  work: { repository: "owner/repo", branch: "feat/x" },
  runs: [run],
};
const passed = (id: string): Check => ({
  id,
  run: "true",
  stage: "working",
  outcome: "passed",
  seconds: 1.5,
  findings_elsewhere: 0,
});

describe("apply", () => {
  test("a check moves from planned to running to passed", () => {
    expect(stateOf(snapshot.runs[0]!.checks[0]!)).toBe("planned");
    const started = apply(snapshot, 4, "r1", { kind: "started", check: "fmt", at: 101 });
    expect(stateOf(started.runs[0]!.checks[0]!)).toBe("running");
    const ended = apply(started, 5, "r1", { kind: "finished", check: passed("fmt") });
    expect(stateOf(ended.runs[0]!.checks[0]!)).toBe("passed");
    expect(ended.seq).toBe(5);
  });

  test("an event the snapshot holds already changes nothing", () => {
    const same = apply(snapshot, 3, "r1", { kind: "started", check: "fmt", at: 101 });
    expect(same).toBe(snapshot);
  });

  test("a check the run did not plan joins at the end", () => {
    const next = apply(snapshot, 4, "r1", { kind: "finished", check: passed("extra") });
    expect(next.runs[0]!.checks.map((c) => c.id)).toEqual(["fmt", "tests", "extra"]);
  });

  test("a new run comes first, and done closes a run with its final entries", () => {
    const opened = apply(snapshot, 4, "r2", {
      kind: "opened",
      work: { ...snapshot.work, pull: { number: 7, title: "Seven" } },
      run: { ...run, id: "r2" },
    });
    expect(opened.runs.map((r) => r.id)).toEqual(["r2", "r1"]);
    expect(opened.work.pull?.number).toBe(7);
    const left = [{ what: "`ui` did not run", why: "it records an app's window", fix: "run it on a developer's machine" }];
    const done = apply(opened, 5, "r2", { kind: "done", checks: [passed("fmt"), passed("tests")], looks: [], unshown: left });
    expect(done.runs[0]!.unshown).toEqual(left);
    expect(done.runs[0]!.state).toBe("done");
    expect(done.runs[0]!.checks.map(stateOf)).toEqual(["passed", "passed"]);
    expect(done.runs[1]!.state).toBe("running");
  });
});

describe("Feed", () => {
  test("events before the snapshot wait for it, and those it holds are dropped", () => {
    const feed = new Feed();
    const early: Live = { kind: "event", seq: 3, run: "r1", change: { kind: "started", check: "fmt", at: 1 } };
    const later: Live = { kind: "event", seq: 4, run: "r1", change: { kind: "started", check: "tests", at: 2 } };
    expect(feed.take(early)).toBeUndefined();
    expect(feed.take(later)).toBeUndefined();
    const state = feed.take({ kind: "snapshot", ...snapshot });
    expect(state?.seq).toBe(4);
    expect(state?.runs[0]!.checks.map(stateOf)).toEqual(["planned", "running"]);
  });
});

describe("review", () => {
  const verdict = (by: string): PictureVerdict => ({
    check: "screens",
    picture: "card.png",
    key: "still:b:a",
    by,
    at: 1,
    run: "r1",
    head: "abc1234",
  });

  test("what was asked comes with the review, and leaves with its block", () => {
    const asked = { head: "abc1234", purpose: "A profile saves" };
    const one = applyWork(snapshot, 4, { kind: "review", what_for: asked });
    expect(one.what_for).toEqual(asked);
    expect(applyWork(one, 5, { kind: "review" }).what_for).toBeNull();
  });

  test("a verdict joins the work's, replacing one on the same content", () => {
    const one = applyWork(snapshot, 4, { kind: "verdict", verdict: verdict("writer") });
    const two = applyWork(one, 5, { kind: "verdict", verdict: verdict("admin") });
    expect(two.verdicts?.map((v) => v.by)).toEqual(["admin"]);
    expect(applyWork(two, 5, { kind: "verdict", verdict: verdict("x") })).toBe(two);
  });

  test("a verdict taken back leaves the work's with every other verdict on its picture", () => {
    const one = applyWork(snapshot, 4, { kind: "verdict", verdict: verdict("writer") });
    const other = { ...verdict("writer"), key: "still:c:d" };
    const elsewhere = { ...verdict("writer"), picture: "other.png" };
    const two = applyWork(applyWork(one, 5, { kind: "verdict", verdict: other }), 6, { kind: "verdict", verdict: elsewhere });
    const three = applyWork(two, 7, { kind: "withdrawn", check: "screens", picture: verdict("x").picture });
    expect(three.verdicts).toEqual([elsewhere]);
  });

  test("a person's own verdict taken back leaves everyone else's on the picture", () => {
    const earlier = { ...verdict("admin"), key: "still:c:d" };
    const one = applyWork(snapshot, 4, { kind: "verdict", verdict: earlier });
    const two = applyWork(one, 5, { kind: "verdict", verdict: verdict("writer") });
    const { check, picture, key, by } = verdict("writer");
    const change = { kind: "said" as const, undone: [{ check, picture, key, by }] };
    expect(applyWork(two, 6, change).verdicts).toEqual([earlier]);
  });

  test("a verdict that resolved notes takes them off the page", () => {
    const note = { id: "n1", check: "screens", picture: verdict("x").picture, run: "r1", head: "abc1234", side: "after" as const, region: { x: 0, y: 0, w: 1, h: 1 }, words: "tight", by: "w", at: 1, state: "open" as const };
    const noted = { ...snapshot, notes: [note, { ...note, id: "n2", picture: "other.png" }] };
    const next = applyWork(noted, 4, { kind: "verdict", verdict: verdict("writer"), resolved: [{ ...note, state: "resolved", resolved_by: "writer" }] });
    expect(next.notes?.map((n) => n.id)).toEqual(["n2"]);
  });

  test("a verdict that narrowed a note keeps it open on its other pictures", () => {
    const note = { id: "n1", check: "screens", picture: "other.png", run: "r1", head: "abc1234", side: "after" as const, region: { x: 0, y: 0, w: 1, h: 1 }, words: "tight", by: "w", at: 1, state: "open" as const, also: ["card.png", "third.png"] };
    const next = applyWork({ ...snapshot, notes: [note] }, 4, { kind: "verdict", verdict: verdict("writer"), narrowed: [{ ...note, also: ["third.png"] }] });
    expect(next.notes).toEqual([{ ...note, also: ["third.png"] }]);
  });

  test("a note takes back the looks right on its picture, only that picture's", () => {
    const other = { ...verdict("writer"), picture: "other.png" };
    const one = applyWork(applyWork(snapshot, 4, { kind: "verdict", verdict: verdict("writer") }), 5, { kind: "verdict", verdict: other });
    const note = { id: "n1", check: "screens", picture: "card.png", run: "r1", head: "abc1234", side: "after" as const, region: { x: 0, y: 0, w: 1, h: 1 }, words: "tight", by: "w", at: 1, state: "open" as const };
    const next = applyWork(one, 6, { kind: "note", note });
    expect(next.verdicts).toEqual([other]);
    expect(next.notes?.map((n) => n.id)).toEqual(["n1"]);
  });

  test("a note on a change takes back the looks right on each picture it is on", () => {
    const other = { ...verdict("writer"), picture: "other.png" };
    const one = applyWork(applyWork(snapshot, 4, { kind: "verdict", verdict: verdict("writer") }), 5, { kind: "verdict", verdict: other });
    const note = { id: "n1", check: "screens", picture: "elsewhere.png", also: ["other.png"], run: "r1", head: "abc1234", side: "after" as const, region: { x: 0, y: 0, w: 1, h: 1 }, words: "tight", by: "w", at: 1, state: "open" as const };
    const next = applyWork(one, 6, { kind: "note", note });
    expect(next.verdicts).toEqual([verdict("writer")]);
  });

  test("many things said at once: what was taken back goes first, then each verdict replaces the one on its content", () => {
    const on = (picture: string, key: string, by: string) => ({ check: "screens", picture, key, by, at: 1, run: "r1", head: "abc1234" });
    const note = { id: "n1", check: "screens", picture: "a.png", run: "r1", head: "abc1234", side: "after" as const, region: { x: 0, y: 0, w: 1, h: 1 }, words: "tight", by: "w", at: 1, state: "open" as const };
    const before = { ...snapshot, verdicts: [on("a.png", "old", "x"), on("b.png", "k", "x"), on("c.png", "k", "x")], notes: [note, { ...note, id: "n2", picture: "d.png", also: ["a.png"] }] };
    const next = applyWork(before, 4, {
      kind: "said",
      verdicts: [on("a.png", "new", "w"), on("b.png", "k", "w")],
      withdrawn: [{ check: "screens", picture: "a.png" }],
      resolved: [note],
      narrowed: [{ ...note, id: "n2", picture: "d.png", also: [] }],
    });
    expect(next.verdicts?.map((v) => [v.picture, v.key, v.by])).toEqual([["c.png", "k", "x"], ["a.png", "new", "w"], ["b.png", "k", "w"]]);
    expect(next.notes?.map((n) => [n.id, n.also])).toEqual([["n2", []]]);
  });

  test("one's own taken back leaves every other verdict on the picture, and its early yes", () => {
    const on = (key: string, by: string) => ({ check: "screens", picture: "a.png", key, by, at: 1, run: "r1", head: "abc1234" });
    const early = { check: "screens", picture: "a.png", key: "old", by: "x", at: 1, run: "local", head: "abc1234" };
    const before = { ...snapshot, verdicts: [on("old", "x"), on("new", "w")], early: [early] };
    const undone = (by: string) => applyWork(before, 4, { kind: "said", undone: [{ check: "screens", picture: "a.png", key: "new", by }] });
    expect(undone("w").verdicts?.map((v) => [v.key, v.by])).toEqual([["old", "x"]]);
    expect(undone("w").early).toEqual([early]);
    expect(undone("z").verdicts?.length).toBe(2);
  });

  test("all of one's own taken back leaves nothing of theirs that could come back, and everything of others", () => {
    const early = (picture: string, by: string, looked?: string) => ({ check: "screens", picture, key: "k", by, at: 1, run: "local", head: "abc1234", ...(looked ? { looked } : {}) });
    const on = (picture: string, key: string, by: string) => ({ ...verdict(by), picture, key });
    const verdicts = [on("a.png", "old", "w"), on("a.png", "older", "x"), on("a.png", "new", "w"), on("b.png", "new", "w")];
    const before = { ...snapshot, verdicts, early: [early("a.png", "w"), early("c.png", "w", "a.png"), early("d.png", "x", "a.png"), early("b.png", "w")] };
    const after = applyWork(before, 4, { kind: "said", mine: [{ check: "screens", picture: "a.png", by: "w" }] });
    expect(after.verdicts).toEqual([verdicts[1]!, verdicts[3]!]);
    expect(after.early?.map((e) => e.picture)).toEqual(["d.png", "b.png"]);
    // Another person's early yes on the picture stays too.
    const theirs = { ...before, early: [early("a.png", "x")] };
    expect(applyWork(theirs, 4, { kind: "said", mine: [{ check: "screens", picture: "a.png", by: "w" }] }).early).toEqual(theirs.early);
  });

  test("an early yes is kept apart from the verdicts, one per picture, until it is taken back or noted", () => {
    const early = (picture: string, by: string) => ({ check: "screens", picture, key: "a", by, at: 1, run: "local", head: "abc1234" });
    const one = applyWork(snapshot, 4, { kind: "early", early: early("card.png", "writer") });
    const two = applyWork(one, 5, { kind: "early", early: early("card.png", "admin") });
    const three = applyWork(two, 6, { kind: "early", early: early("other.png", "writer") });
    expect(three.early?.map((e) => [e.picture, e.by])).toEqual([["card.png", "admin"], ["other.png", "writer"]]);
    expect(three.verdicts).toBeUndefined();
    const back = applyWork(three, 7, { kind: "withdrawn", check: "screens", picture: "card.png" });
    expect(back.early?.map((e) => e.picture)).toEqual(["other.png"]);
    const note = { id: "n1", check: "screens", picture: "elsewhere.png", also: ["other.png"], run: "r1", head: "abc1234", side: "after" as const, region: { x: 0, y: 0, w: 1, h: 1 }, words: "tight", by: "w", at: 1, state: "open" as const };
    expect(applyWork(back, 8, { kind: "note", note }).early).toEqual([]);
  });

  test("an early yes given by looking at another picture goes with the one on that picture", () => {
    const early = (picture: string, looked?: string) => ({ check: "screens", picture, key: "a", by: "writer", at: 1, run: "local", head: "abc1234", ...(looked && { looked }) });
    const both = applyWork(applyWork(snapshot, 4, { kind: "early", early: early("card.png") }), 5, { kind: "early", early: early("list.png", "card.png") });
    expect(both.early?.map((e) => e.picture)).toEqual(["card.png", "list.png"]);
    expect(applyWork(both, 6, { kind: "withdrawn", check: "screens", picture: "card.png" }).early).toEqual([]);
    expect(applyWork(both, 6, { kind: "withdrawn", check: "screens", picture: "list.png" }).early?.map((e) => e.picture)).toEqual(["card.png"]);
    expect(applyWork(both, 6, { kind: "early", early: early("card.png") }).early?.map((e) => e.picture)).toEqual(["card.png"]);
    const note = { id: "n1", check: "screens", picture: "card.png", run: "r1", head: "abc1234", side: "after" as const, region: { x: 0, y: 0, w: 1, h: 1 }, words: "tight", by: "w", at: 1, state: "open" as const };
    expect(applyWork(both, 6, { kind: "note", note }).early).toEqual([]);
  });

  test("edited notes take their new words", () => {
    const note = { id: "n1", check: "screens", picture: "card.png", run: "r1", head: "abc1234", side: "after" as const, region: { x: 0, y: 0, w: 1, h: 1 }, words: "tight", by: "w", at: 1, state: "open" as const };
    const noted = { ...snapshot, notes: [note, { ...note, id: "n2", words: "dark" }] };
    const next = applyWork(noted, 4, { kind: "edited", notes: [{ ...note, words: "more room" }] });
    expect(next.notes?.map((n) => n.words)).toEqual(["more room", "dark"]);
  });

  test("the review and the waiting jobs are replaced as they come", () => {
    const title = { read: "", write: "", admin: "" };
    const review: Review = { head: "abc1234", state: "waits", pictures: [], weakened: [], title };
    const next = applyWork(snapshot, 4, { kind: "review", review });
    expect(next.review?.state).toBe("waits");
    const waiting = applyWork(next, 5, { kind: "waiting", waiting: [{ name: "proof", head: "def", since: 1 }] });
    expect(waiting.waiting?.map((j) => j.name)).toEqual(["proof"]);
  });

  test("a look brings the keys of its pictures, and a cancelled run is cancelled", () => {
    const look = { check: "tests", base_commit: "b", base_result: "passed", items: [] };
    const next = apply(snapshot, 4, "r1", { kind: "finished", check: passed("tests"), look, keys: { "card.png": "k" } });
    expect(next.runs[0]!.checks[1]!.keys).toEqual({ "card.png": "k" });
    const done = apply(next, 5, "r1", { kind: "done", checks: [], looks: [look], keys: { tests: { "card.png": "k2" } } });
    expect(done.runs[0]!.checks[1]!.keys).toEqual({ "card.png": "k2" });
    expect(apply(done, 6, "r1", { kind: "cancelled" }).runs[0]!.state).toBe("cancelled");
  });

  test("work events before the snapshot wait for it too", () => {
    const feed = new Feed();
    expect(feed.take({ kind: "work", seq: 4, change: { kind: "verdict", verdict: verdict("writer") } })).toBeUndefined();
    const state = feed.take({ kind: "snapshot", ...snapshot });
    expect(state?.verdicts?.length).toBe(1);
  });
});

describe("namedTests", () => {
  const ran = (cases: Case[]): Check => ({ ...passed("tests"), outcome: "failed", cases });

  test("failed tests come first, then those listed flaky; a pass is not named", () => {
    const named = namedTests(
      ran([
        { name: "listed", failed: false, flaky: true },
        { name: "adds", failed: false },
        { name: "logs in", failed: true },
        { name: "retried", failed: true, flaky: true },
      ]),
    );
    expect(named.tests).toEqual([
      { name: "logs in", state: "failed" },
      { name: "retried", state: "flaky" },
      { name: "listed", state: "listed" },
    ]);
    expect(named.more).toBe(0);
  });

  test("many failures are cut short with how many more", () => {
    const cases = Array.from({ length: 13 }, (_, i) => ({ name: `t${i}`, failed: true }));
    const named = namedTests(ran(cases));
    expect(named.tests.length).toBe(10);
    expect(named.more).toBe(3);
  });

  test("a check that has not ended names nothing", () => {
    expect(namedTests(undefined)).toEqual({ tests: [], more: 0 });
  });
});

describe("connect", () => {
  /** The page's socket, as the test sends through it. */
  class Socket {
    static last: Socket;
    onmessage?: (event: { data: string }) => void;
    onclose?: (event: { code: number; reason: string }) => void;
    constructor() {
      Socket.last = this;
    }
    close() {}
    send(message: unknown) {
      this.onmessage?.({ data: JSON.stringify(message) });
    }
  }
  const real = { WebSocket: globalThis.WebSocket, location: globalThis.location };
  beforeEach(() => Object.assign(globalThis, { WebSocket: Socket, location: { protocol: "https:", host: "host" } }));
  afterEach(() => Object.assign(globalThis, real));
  /** A feed whose state is the last number sent. */
  const feed = () => ({ take: (n: number) => n });

  test("a burst of events is handed on once, with the newest", async () => {
    const shown: unknown[] = [];
    const stop = connect<number, number>("/work", feed, (s) => shown.push(s.kind === "live" ? s.state : s.kind), GATHER_MS);
    for (let n = 1; n <= 100; n++) Socket.last.send(n);
    expect(shown).toEqual([1]);
    await Bun.sleep(80);
    expect(shown).toEqual([1, 100]);
    stop();
  });

  // The repository page connects so: it follows every state, and gathers none.
  test("without a time to gather, each state is handed on as it comes", () => {
    const shown: unknown[] = [];
    const stop = connect<number, number>("/repository", feed, (s) => shown.push(s.kind === "live" ? s.state : s.kind));
    for (let n = 1; n <= 3; n++) Socket.last.send(n);
    expect(shown).toEqual([1, 2, 3]);
    stop();
  });

  test("what came before the connection dropped still shows", () => {
    const shown: unknown[] = [];
    const stop = connect<number, number>("/work", feed, (s) => shown.push(s.kind === "live" ? s.state : s.kind), GATHER_MS);
    Socket.last.send(1);
    Socket.last.send(2);
    Socket.last.onclose?.({ code: 1008, reason: "gone" });
    expect(shown).toEqual([1, 2, "gone"]);
    stop();
  });

  test("a page that left hears nothing more", async () => {
    const shown: unknown[] = [];
    const stop = connect<number, number>("/work", feed, (s) => shown.push(s.kind), GATHER_MS);
    Socket.last.send(1);
    Socket.last.send(2);
    stop();
    await Bun.sleep(80);
    expect(shown).toEqual(["live"]);
  });
});
