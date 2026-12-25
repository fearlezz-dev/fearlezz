import { describe, expect, test } from "bun:test";
import { nextOf } from "./guide";
import type { Check, Review, Run, Snapshot, Source } from "./proof";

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
  nextOf(shown, { seq: 1, work: { repository: "owner/repo", branch: "x" }, runs: [...others, shown], ...(state ? { review: review(state, read) } : {}) } satisfies Snapshot);

describe("the next step of a proof that did not come out, with no failed check in sight", () => {
  test("a stopped run is run again, unless a newer one took its place", () => {
    const stopped = run("r1", { state: "cancelled" });
    expect(next(stopped, undefined)).toBe("Run its job on GitHub again, or push again.");
    expect(next(stopped, undefined, [run("r2", { source: ci({ run_attempt: 2 }) })])).toBe("A newer run took its place. Pick it under Runs.");
  });

  test("a job that never came is named by the host's own line", () => {
    const said = 'leg macos of aaa1111 never reached the host: re-run job "leg macos"';
    expect(next(run("r1"), "cancelled", [], said)).toBe(said);
  });

  test("notes on pictures are the agent's to read, only when there are some", () => {
    expect(next(run("r1"), "needs_change")).toContain("reads the notes");
    expect(next(run("r1"), "failed")).not.toContain("notes");
  });

  test("a fix no test shows, and a check with two outcomes, say so", () => {
    expect(next(run("r1", {}, { red: { verdict: "not_red", blocks: true } }), "failed")).toBe("No test shows the fix. Add one to tests that fails without it.");
    expect(next(run("r1", {}, { unstable: true }), "failed")).toBe("tests passed and failed on the same files. Find what makes it differ.");
  });

  test("a failure in another leg names it, and never one of another commit", () => {
    const failed = run("r2", { source: ci({ leg: "macos" }) }, { outcome: "failed" });
    expect(next(run("r1"), "failed", [failed])).toBe("tests failed in proof macos. Pick that run under Runs to see why.");
    expect(next(run("r1"), "failed", [{ ...failed, head: "bbb2222" }])).toBe("Its job on GitHub says why.");
  });
});
