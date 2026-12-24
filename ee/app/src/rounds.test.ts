import { describe, expect, test } from "bun:test";
import type { Picture, PictureStanding, Review, ReviewPicture, Run, Snapshot, Source } from "./proof";
import { foldedOf, looksOf, replacedOf } from "./rounds";

const OLD = "aaa1111";
const HEAD = "bbb2222";
const LOCAL = "ccc3333";

const picture = (name: string): Picture => ({ name, kind: "still", change: "changed", summary: "", before: `b/${name}`, after: `a/${name}`, comparison: null });
type Ci = Extract<Source, { kind: "ci" }>;
const ci = (more: Partial<Ci> = {}): Source => ({ kind: "ci", job: "proof", run_id: 2, run_attempt: 1, runner_name: "runner", ...more });
const local: Source = { kind: "local", login: "claude" };

/** A run whose check `screens` shows `pictures`, each by its name and what it shows. */
const run = (id: string, head: string, source: Source, pictures: Record<string, string> = {}, state: Run["state"] = "done"): Run => ({
  id,
  head,
  base: "main",
  source,
  state,
  opened: 1,
  checks: [{ id: "screens", look: { check: "screens", base_commit: "b", base_result: "passed", items: Object.keys(pictures).map(picture) }, keys: pictures }],
});
const asks = (name: string, key: string, standing: PictureStanding = "waits"): ReviewPicture => ({ check: "screens", name, key, standing });
const review = (pictures: ReviewPicture[], more: Partial<Review> = {}): Review => ({ head: HEAD, state: "waits", pictures, weakened: [], title: { read: "", write: "", admin: "" }, ...more });
const state = (runs: Run[], more: Partial<Snapshot> = {}): Snapshot => ({ seq: 1, work: { repository: "owner/repo", branch: "x" }, runs, ...more });
const said = (s: Snapshot) => looksOf(s).map((l) => [l.run.id, l.pictures.map((p) => p.picture.name)]);

describe("the looks that wait, by the run that shows them", () => {
  test("each leg of a split proof says its own, newest run first", () => {
    const runs = [run("macos", HEAD, ci({ leg: "macos" }), { "mac.png": "m" }), run("gate", HEAD, ci({ gate: true })), run("linux", HEAD, ci({ leg: "linux" }), { "a.png": "a", "b.png": "b" })];
    expect(said(state(runs, { review: review([asks("a.png", "a"), asks("b.png", "b", "looks_right"), asks("mac.png", "m")]) }))).toEqual([
      ["macos", ["mac.png"]],
      ["linux", ["a.png"]],
    ]);
  });

  test("a rerun that shows the same is the one to open, and a picture is never counted twice", () => {
    const runs = [run("again", HEAD, ci({ run_attempt: 2 }), { "a.png": "a" }), run("first", HEAD, ci(), { "a.png": "a" })];
    expect(said(state(runs, { review: review([asks("a.png", "a")]) }))).toEqual([["again", ["a.png"]]]);
  });

  test("a rerun that shows something else leaves nothing waiting on the run it replaced", () => {
    const runs = [run("again", HEAD, ci({ run_attempt: 2 }), { "a.png": "a2" }), run("first", HEAD, ci(), { "a.png": "a1" })];
    expect(said(state(runs, { review: review([asks("a.png", "a2")]) }))).toEqual([["again", ["a.png"]]]);
  });

  test("neither an earlier head, a local run nor a stopped one asks, though it shows the same", () => {
    const shows = { "a.png": "a" };
    const runs = [run("local", HEAD, local, shows), run("stopped", HEAD, ci({ run_attempt: 2 }), shows, "cancelled"), run("ci", HEAD, ci(), shows), run("old", OLD, ci({ run_id: 1 }), shows)];
    expect(said(state(runs, { review: review([asks("a.png", "a")]) }))).toEqual([["ci", ["a.png"]]]);
    // Settled on the new head: the old one's pictures ask nobody again.
    expect(said(state(runs, { review: review([asks("a.png", "a", "looks_right")]) }))).toEqual([]);
    expect(said(state(runs))).toEqual([]);
  });

  test("what waits on the head CI proved is found behind a newer local run of an unpushed head", () => {
    const runs = [run("local", LOCAL, local, { "a.png": "a3" }), run("ci", HEAD, ci(), { "a.png": "a" })];
    expect(said(state(runs, { review: review([asks("a.png", "a")]) }))).toEqual([["ci", ["a.png"]]]);
  });

  test("a look given on this page is gone at once, before the host's review says so", () => {
    const s = state([run("ci", HEAD, ci(), { "a.png": "a", "b.png": "b" })], { review: review([asks("a.png", "a"), asks("b.png", "b")]) });
    const verdict = { check: "screens", picture: "a.png", key: "a", by: "w", at: 1, run: "ci", head: HEAD };
    expect(said({ ...s, verdicts: [verdict] })).toEqual([["ci", ["b.png"]]]);
  });

  test("a closed work asks nobody", () => {
    const s = state([run("ci", HEAD, ci(), { "a.png": "a" })], { review: review([asks("a.png", "a")]) });
    expect(said({ ...s, work: { ...s.work, closed: true } })).toEqual([]);
  });
});

describe("the runs another took the place of", () => {
  const replaced = (runs: Run[], more: Partial<Snapshot> = {}) => [...replacedOf(state(runs, { review: review([]), ...more }))];

  test("an earlier head's are, and a local run once CI proves the same head", () => {
    const runs = [run("ci", HEAD, ci()), run("local", HEAD, local), run("old", OLD, ci({ run_id: 1 })), run("old local", OLD, local)];
    expect(replaced(runs)).toEqual(["local", "old", "old local"]);
  });

  test("before CI proves a head its newest local run stands, the ones before it do not", () => {
    expect(replaced([run("l2", LOCAL, local), run("l1", LOCAL, local), run("ci", HEAD, ci())])).toEqual(["l1"]);
  });

  test("each leg keeps its newest run; one run again takes the place of the one before", () => {
    const runs = [run("linux 2", HEAD, ci({ leg: "linux", run_attempt: 2 })), run("macos", HEAD, ci({ leg: "macos" })), run("linux 1", HEAD, ci({ leg: "linux" }))];
    expect(replaced(runs)).toEqual(["linux 1"]);
  });

  test("a stopped run gives way to one that ended, before or after it; alone it is what lacks a proof", () => {
    const stopped = run("stopped", HEAD, ci({ run_attempt: 2 }), {}, "cancelled");
    expect(replaced([stopped, run("first", HEAD, ci())])).toEqual(["stopped"]);
    expect(replaced([run("again", HEAD, ci({ run_attempt: 3 })), stopped])).toEqual(["stopped"]);
    expect(replaced([stopped])).toEqual([]);
    expect(replaced([stopped, run("first", HEAD, ci(), {}, "cancelled")])).toEqual(["first"]);
  });

  test("a matrix whose runs share a job's name is never guessed at", () => {
    const again = run("again", HEAD, ci({ run_attempt: 2 }));
    expect(replaced([again, run("one", HEAD, ci({ runner_name: "r1" })), run("two", HEAD, ci({ runner_name: "r2" }))])).toEqual([]);
  });

  test("a job of a matrix that passed is not taken over by another job of its name that ran later", () => {
    // Only what did not pass runs again: macOS never got a machine at first, and Linux passed.
    const ended = (r: Run, outcome: "passed" | "failed"): Run => ({ ...r, checks: [{ id: "tests", entry: { id: "tests", run: "tests", stage: "working", outcome, seconds: 1, findings_elsewhere: 0 } }] });
    const again = run("again", HEAD, ci({ run_attempt: 2 }));
    expect(replaced([again, ended(run("first", HEAD, ci()), "passed")])).toEqual([]);
    expect(replaced([again, ended(run("first", HEAD, ci()), "failed")])).toEqual(["first"]);
  });

  test("a run still going and one whose pictures wait are never put back", () => {
    const going = run("going", OLD, ci({ run_id: 1 }), {}, "running");
    expect(replaced([run("ci", HEAD, ci()), going])).toEqual([]);
    const legs = [run("again", HEAD, ci({ run_attempt: 2 })), run("first", HEAD, ci(), { "a.png": "a" })];
    expect(replaced(legs, { review: review([asks("a.png", "a")]) })).toEqual([]);
  });
});

describe("the runs the list folds", () => {
  test("only the earlier heads' that were replaced: what waits or runs stays in sight", () => {
    const runs = [run("local", LOCAL, local), run("ci", HEAD, ci(), { "a.png": "a" }), run("going", OLD, ci({ run_id: 1, leg: "macos" }), {}, "running"), run("old", OLD, ci({ run_id: 1, leg: "linux" }))];
    expect([...foldedOf(state(runs, { review: review([asks("a.png", "a")]) }))]).toEqual(["old"]);
    // Once settled, CI's run of the head it proved still stands, beside the newer local one.
    expect([...foldedOf(state(runs, { review: review([]) }))]).toEqual(["old"]);
  });
});
