import { describe, expect, test } from "bun:test";
import { nextOf } from "./guide";
import { type Check, RED_NEXT, type Review, type Run, type Snapshot, type Source } from "./proof";
import { sentence } from "./words";

type Ci = Extract<Source, { kind: "ci" }>;
const ci = (more: Partial<Ci> = {}): Source => ({ kind: "ci", job: "proof", run_id: 2, run_attempt: 1, runner_name: "runner", ...more });
const run = (id: string, more: Partial<Run> = {}, entry: Partial<Check> = {}): Run => ({
  id,
  head: "aaa1111",
  base: "main",
  source: ci(),
  state: "done",
  opened: 1,
  checks: [{ id: "tests", entry: { id: "tests", outcome: "passed", seconds: 1, ...entry } as Check }],
  ...more,
});
const review = (state: Review["state"], read = ""): Review => ({ head: "aaa1111", state, pictures: [], weakened: [], title: { read, write: read, admin: read } });
const next = (shown: Run, state: Review["state"] | undefined, others: Run[] = [], read = "") =>
  nextOf(shown, snapshot([...others, shown], state, read));
const snapshot = (runs: Run[], state?: Review["state"], read = ""): Snapshot => ({ seq: 1, work: { repository: "owner/repo", branch: "x" }, runs, ...(state ? { review: review(state, read) } : {}) });

describe("the next step of a proof that did not come out, with no failed check in sight", () => {
  test("a stopped run is run again, unless a newer one took its place", () => {
    const stopped = run("r1", { state: "cancelled" });
    expect(next(stopped, undefined)).toBe("Run its job on GitHub again, or push again.");
    expect(next(stopped, undefined, [run("r2", { source: ci({ run_attempt: 2 }) })])).toBe("A newer run took its place. Pick it under Runs.");
  });

  test("a rerun that stopped leaves the run before it standing; a stopped run of an earlier push is past", () => {
    const stopped = run("r2", { state: "cancelled", source: ci({ run_attempt: 2 }) });
    expect(nextOf(stopped, snapshot([stopped, run("r1")]))).toBe("The run before it still stands. Pick it under Runs.");
    expect(nextOf(stopped, snapshot([run("r3", { head: "bbb2222", source: ci({ run_id: 3 }) }), stopped]))).toBe("A newer push took its place. Pick its run under Runs.");
  });

  test("a job that never came is named by the host's own line", () => {
    const said = 'leg macos of aaa1111 never reached the host: re-run job "leg macos"';
    expect(next(run("r1"), "cancelled", [], said)).toBe(`L${said.slice(1)}.`);
  });

  test("notes on pictures are the agent's to read, only when there are some", () => {
    expect(next(run("r1"), "needs_change")).toContain("reads the notes");
    expect(next(run("r1"), "failed")).not.toContain("notes");
  });

  test("a fix no test shows, and a check with two outcomes, say so", () => {
    expect(next(run("r1", {}, { red: { verdict: "not_red", blocks: true } }), "failed")).toBe(`The tests of tests do not show the fix. ${sentence(RED_NEXT)}`);
    expect(next(run("r1", {}, { red: { verdict: "did_not_run", why: "it needs a newer Rust", blocks: true } }), "failed")).toBe(
      "Red before green did not run for tests: it needs a newer Rust. Make the check run on the base commit.",
    );
    expect(next(run("r1", {}, { unstable: true }), "failed")).toBe("tests passed and failed on the same files. Find what makes it differ.");
  });

  test("a failure in another leg names it, and never one of another commit", () => {
    const failed = run("r2", { source: ci({ leg: "macos" }) }, { outcome: "failed" });
    expect(next(run("r1"), "failed", [failed])).toBe("tests failed in proof macos. Pick that run under Runs to see why.");
    expect(next(run("r1"), "failed", [{ ...failed, head: "bbb2222" }])).toBe("Its job on GitHub says why.");
    const gate = run("r3", { source: ci({ gate: true }) }, { outcome: "failed" });
    expect(next(run("r1"), "failed", [gate, failed]), "the leg's own run is named, not the gate's").toContain("proof macos");
  });

  test("a leg says what only its gate blocks on", () => {
    const leg = run("r1", { source: ci({ leg: "linux" }) });
    const gate = (entry: Partial<Check>) => run("r2", { source: ci({ gate: true }) }, entry);
    expect(next(leg, "failed", [gate({ red: { verdict: "not_red", blocks: true } })])).toStartWith("The tests of tests do not show the fix.");
    expect(next(leg, "failed", [gate({ unstable: true })])).toStartWith("tests passed and failed on the same files.");
  });

  test("a check that two runs of the head block on is named once", () => {
    const gate = (id: string, attempt: number, entry: Partial<Check>) => run(id, { source: ci({ gate: true, run_attempt: attempt }) }, entry);
    const weak: Partial<Check> = { red: { verdict: "not_red", blocks: true } };
    expect(next(gate("r1", 1, weak), "failed", [gate("r2", 2, weak)])).toBe(`The tests of tests do not show the fix. ${sentence(RED_NEXT)}`);
    const unrun: Partial<Check> = { red: { verdict: "did_not_run", why: "no Rust", blocks: true } };
    expect(next(gate("r1", 1, unrun), "failed", [gate("r2", 2, unrun)])).toBe("Red before green did not run for tests: no Rust. Make the check run on the base commit.");
    // Two jobs of a matrix may block on it for reasons of their own.
    const both = next(run("r1", {}, weak), "failed", [run("r2", {}, unrun)]);
    expect(both).toStartWith("The tests of tests do not show the fix.");
    expect(both).toContain("Red before green did not run for tests: no Rust.");
  });

  test("a failure that a rerun took the place of, or of a stopped run, is not to blame", () => {
    const leg = run("r1", { source: ci({ leg: "linux" }) });
    const failed = run("r2", { source: ci({ leg: "macos" }) }, { outcome: "failed" });
    const fixed = run("r3", { source: ci({ leg: "macos", run_attempt: 2 }) });
    expect(next(leg, "failed", [fixed, failed])).toBe("Its job on GitHub says why.");
    expect(next(leg, "failed", [{ ...failed, state: "cancelled" }])).toBe("Its job on GitHub says why.");
  });
});
