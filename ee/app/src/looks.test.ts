import { describe, expect, test } from "bun:test";
import { looksOf } from "./looks";
import type { Picture, Run, RunCheck, Snapshot, Source } from "./proof";

const ci: Source = { kind: "ci", job: "proof", run_id: 1, run_attempt: 1, runner_name: "r" } as Source;
const picture = (name: string, after: string | null): Picture =>
  ({ name, kind: "still", change: after ? "same" : "gone", summary: "", before: null, after }) as Picture;
const looked = (check: string, items: Picture[]): RunCheck => ({ id: check, look: { check, base_commit: "b", base_result: "", items } });
const run = (id: string, state: Run["state"], source: Source, checks: RunCheck[]): Run => ({ id, head: id, base: "b", source, state, opened: 0, checks });
const snapshot = (runs: Run[]): Snapshot => ({ seq: 1, work: { repository: "o/r", branch: "main" }, runs });
const shelves = (s: Snapshot) => looksOf(s).map((l) => [l.check, l.run, l.pictures.map((p) => p.name)]);

describe("the looks of a default branch", () => {
  test("take each check's pictures from the newest done CI run that has them, without gone ones", () => {
    const s = snapshot([
      run("running", "running", ci, [looked("look", [picture("a", "a.png")])]),
      run("local", "done", { kind: "local", login: "dev" }, [looked("look", [picture("a", "a.png")])]),
      // One leg of a split proof, and a check whose pass was reused, which took no picture.
      run("leg", "done", ci, [looked("films", [picture("f", "f.webm")]), looked("look", [])]),
      run("older", "done", ci, [looked("look", [picture("a", "a.png"), picture("old", null)]), looked("films", [picture("f", "old.webm")])]),
    ]);
    expect(shelves(s)).toEqual([
      ["films", "leg", ["f"]],
      ["look", "older", ["a"]],
    ]);
  });

  test("are none before any run took a picture", () => {
    expect(looksOf(snapshot([run("bare", "done", ci, [{ id: "tests" }])]))).toEqual([]);
  });
});
