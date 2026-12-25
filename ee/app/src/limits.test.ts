import { describe, expect, test } from "bun:test";
import { limitsOf, worded } from "./limits";
import type { Item, Run, Source } from "./proof";

type Ci = Extract<Source, { kind: "ci" }>;
const ci = (more: Partial<Ci> = {}): Source => ({ kind: "ci", job: "proof", run_id: 2, run_attempt: 1, runner_name: "runner", ...more });
const said: Item = { what: "no test shows the fix", why: "the changed tests of `tests` pass on the base commit too", fix: "add a test" };
const run = (id: string, source: Source, more: Partial<Run> = {}): Run => ({ id, head: "aaa1111", base: "main", source, state: "done", opened: 1, checks: [], ...more });

describe("what a proof does not show", () => {
  test("a run in one job says its own", () => {
    const whole = run("r1", ci(), { unshown: [said] });
    expect(limitsOf(whole, [whole])).toEqual([said]);
  });

  test("a local run says its own, never what CI said of the same commit", () => {
    const local = run("l1", { kind: "local", login: "claude" });
    expect(limitsOf(local, [local, run("gate", ci({ gate: true }), { unshown: [said] })])).toEqual([]);
  });

  test("each leg of a split proof says what its gate says, once", () => {
    const gate = run("gate", ci({ gate: true }), { unshown: [said] });
    const linux = run("linux", ci({ leg: "linux" }));
    // A leg never speaks for the whole, whatever it was sent with.
    const macos = run("macos", ci({ leg: "macos" }), { unshown: [said, said] });
    const runs = [gate, linux, macos];
    for (const shown of runs) expect(limitsOf(shown, runs), shown.id).toEqual([said]);
  });

  test("a leg without a gate that said it says nothing", () => {
    const linux = run("linux", ci({ leg: "linux", run_attempt: 2 }));
    const others = [
      run("of another head", ci({ gate: true, run_attempt: 2 }), { head: "bbb2222", unshown: [said] }),
      run("of another workflow run", ci({ gate: true, run_id: 9, run_attempt: 2 }), { unshown: [said] }),
      run("of the attempt before", ci({ gate: true }), { unshown: [said] }),
    ];
    expect(limitsOf(linux, [linux])).toEqual([]);
    expect(limitsOf(linux, [linux, ...others])).toEqual([]);
  });

  test("the newest gate speaks for a leg that did not run again, once it is done", () => {
    const linux = run("linux", ci({ leg: "linux" }));
    const first = run("first", ci({ gate: true }), { unshown: [said] });
    const again = run("again", ci({ gate: true, run_attempt: 2 }), { state: "running" });
    expect(limitsOf(linux, [again, linux, first])).toEqual([]);
    const other: Item = { ...said, what: "`ui` did not run" };
    expect(limitsOf(linux, [{ ...again, state: "done", unshown: [other] }, linux, first])).toEqual([other]);
  });

  test("a run stored before proofs said it has nothing to say", () => {
    const old = run("old", ci());
    expect(limitsOf(old, [old])).toEqual([]);
  });
});

describe("the words", () => {
  test("code stands between backticks", () => {
    expect(worded("`tests` did not run on `main`")).toEqual([
      { code: true, text: "tests" },
      { code: false, text: " did not run on " },
      { code: true, text: "main" },
    ]);
    expect(worded("no test shows the fix")).toEqual([{ code: false, text: "no test shows the fix" }]);
  });

  test("backticks that do not pair stay as they are", () => {
    expect(worded("a test named `odd` one`")).toEqual([{ code: false, text: "a test named `odd` one`" }]);
  });
});
