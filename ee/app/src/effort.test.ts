import { describe, expect, test } from "bun:test";
import { type Worked, picturesLine, runFacts, workOf } from "./effort";
import type { Shown } from "./space";

const NOW = 1_795_000_000_000;
const MIN = 60_000;

const work = (more: Partial<Worked> = {}): Worked => ({
  repository: "Owner/Fearlezz",
  branch: "feat/redraw",
  page: "/Owner/Fearlezz/pull/140",
  pull: { number: 140, title: "Redraw", url: null, open: true },
  run: { state: "passed", checks: 4, failed: 0, at: NOW - 30 * MIN, took: 12 * MIN },
  runs: 2,
  pictures: null,
  ...more,
});

const at = (repository: string | undefined, branch: string | undefined): Shown => ({ place: { repository, branch } }) as unknown as Shown;

describe("an effort's works", () => {
  test("a session finds its work by repository, in any case, and branch", () => {
    const works = [work()];
    expect(workOf(works, at("owner/fearlezz", "feat/redraw"))).toBe(works[0]);
    expect(workOf(works, at("owner/fearlezz", "feat/other"))).toBeUndefined();
    expect(workOf(works, at(undefined, "feat/redraw"))).toBeUndefined();
    expect(workOf(undefined, at("owner/fearlezz", "feat/redraw"))).toBeUndefined();
  });

  test("a run's facts: its checks, how long it took and the work's rounds", () => {
    expect(runFacts(work())).toBe("4 checks · 12m · 2 rounds");
    expect(runFacts(work({ runs: 1, run: { state: "failed", checks: 5, failed: 1, at: NOW, took: 9 * MIN } }))).toBe("1 of 5 checks failed · 9m · 1 round");
    expect(runFacts(work({ run: { state: "running", checks: 1, failed: 0, at: NOW, took: null } }))).toBe("1 check · still running · 2 rounds");
    expect(runFacts(work({ run: null }))).toBe("");
  });

  test("the pictures' line says how many and who looked last, you by name", () => {
    const pictures = { count: 126, files: null, thumbs: [], looked: null };
    expect(picturesLine(pictures, "me", NOW)).toBe("126, not looked at yet");
    expect(picturesLine({ ...pictures, looked: { by: "me", at: NOW - 60 * MIN } }, "me", NOW)).toBe("126, looked by you 1h ago");
    expect(picturesLine({ ...pictures, looked: { by: "reviewer", at: NOW - 5 * MIN } }, "me", NOW)).toBe("126, looked by reviewer 5m ago");
  });
});
