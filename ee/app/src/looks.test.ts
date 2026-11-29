import { describe, expect, test } from "bun:test";
import { looksOf } from "./looks";
import type { Picture, Run, Snapshot, Source } from "./proof";

const ci: Source = { kind: "ci", job: "proof", run_id: 1, run_attempt: 1, runner_name: "r" } as Source;
const picture = (name: string, after: string | null): Picture =>
  ({ name, kind: "still", change: after ? "same" : "gone", summary: "", before: null, after }) as Picture;
const run = (id: string, state: Run["state"], source: Source, items: Picture[]): Run => ({
  id,
  head: id,
  base: "b",
  source,
  state,
  opened: 0,
  checks: [
    { id: "tests" },
    { id: "look", look: { check: "look", base_commit: "b", base_result: "", items } },
  ],
});
const snapshot = (runs: Run[]): Snapshot => ({ seq: 1, work: { repository: "o/r", branch: "main" }, runs });

describe("the looks of a default branch", () => {
  test("come from its newest done CI run that took a picture, without gone ones", () => {
    const looks = looksOf(
      snapshot([
        run("running", "running", ci, [picture("a", "a.png")]),
        run("local", "done", { kind: "local", login: "dev" }, [picture("a", "a.png")]),
        run("bare", "done", ci, []),
        run("proved", "done", ci, [picture("a", "a.png"), picture("old", null)]),
      ]),
    );
    expect(looks?.run.id).toBe("proved");
    expect(looks?.shelves.map((s) => [s.check, s.pictures.map((p) => p.name)])).toEqual([["look", ["a"]]]);
  });

  test("are none before any run took a picture", () => {
    expect(looksOf(snapshot([run("bare", "done", ci, [])]))).toBeUndefined();
  });
});
