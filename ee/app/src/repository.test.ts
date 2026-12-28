import { describe, expect, test } from "bun:test";
import { grantPath } from "./grant";
import { pageOf, placeOf, sharedBy } from "./place";
import type { CheckHealth, Lane, Listed } from "./proof";
import { ListingFeed, conflictOf, dur, failedSoFar, failsMost, openStands, openSummary, openWork, pace, sectionOfKey, sections, stacked, steps, trend, upsert, wordOf } from "./repository";
import { canSay, maySignIn } from "./review";

const listed = (branch: string, seq: number, active: number, more: Partial<Listed> = {}): Listed => ({
  work: { repository: "owner/repo", branch },
  path: `/owner/repo/work/${branch}`,
  seq,
  active,
  pictures: 0,
  notes: 0,
  weakened: false,
  standing: "none",
  word: "no run yet",
  waits: [],
  ...more,
});

describe("the repository page", () => {
  test("a work that changes moves to the top; an older change of it is dropped", () => {
    const state = { repository: "owner/repo", works: [listed("b", 4, 20), listed("a", 7, 10)] };
    const moved = upsert(state, listed("a", 8, 30));
    expect(moved.works.map((w) => w.work.branch)).toEqual(["a", "b"]);
    expect(upsert(moved, listed("a", 6, 40))).toBe(moved);
    const added = upsert(moved, listed("c", 1, 25));
    expect(added.works.map((w) => w.work.branch)).toEqual(["a", "c", "b"]);
  });

  test("a branch whose pull request opens stays one work, at its new address", () => {
    const before = listed("a", 7, 10, { standing: "failed" });
    const opened = listed("a", 8, 30, { path: "/owner/repo/pull/7", standing: "passed", work: { repository: "owner/repo", branch: "a", pull: { number: 7, title: "feat: a" } } });
    const state = { repository: "owner/repo", works: [listed("b", 4, 20), before] };
    expect(upsert(state, opened).works.map((w) => w.path)).toEqual(["/owner/repo/pull/7", "/owner/repo/work/b"]);
    // Its older change, at the address it had, does not bring that one back.
    const now = upsert(state, opened);
    expect(upsert(now, before)).toBe(now);
  });

  test("works group by what they ask of a person, the default branch apart and closed ones last", () => {
    const works = [
      listed("main", 1, 90, { standing: "passed" }),
      listed("run", 2, 80, { standing: "running" }),
      listed("look", 3, 70, { standing: "waits" }),
      listed("red", 4, 60, { standing: "failed" }),
      listed("stop", 5, 50, { standing: "cancelled" }),
      listed("clash", 5, 45, { standing: "conflict", conflict: "main", word: "merge conflict with main" }),
      listed("green", 6, 40, { standing: "passed" }),
      listed("new", 7, 30, { standing: "none" }),
      listed("gone", 8, 20, { standing: "waits", work: { repository: "owner/repo", branch: "gone", closed: true } }),
    ];
    const s = sections({ repository: "owner/repo", main: "main", works });
    expect(s.main?.work.branch).toBe("main");
    expect(s.groups.map((g) => [g.kind, g.works.map((w) => w.work.branch)])).toEqual([
      ["waits", ["look"]],
      ["failing", ["red", "stop", "clash"]],
      ["running", ["run"]],
      ["passed", ["green", "new"]],
      ["closed", ["gone"]],
    ]);
    // Without a default branch it lists with the others; an empty group is left out.
    const plain = sections({ repository: "owner/repo", works: [works[0]!, works[1]!] });
    expect(plain.main).toBeUndefined();
    expect(plain.groups.map((g) => [g.kind, g.works.length])).toEqual([
      ["running", 1],
      ["passed", 1],
    ]);
  });

  test("a passed work that conflicts with its base needs something done, and one that waits for a look still says so first", () => {
    const works = [
      listed("green", 1, 90, { standing: "passed" }),
      listed("approved", 2, 80, { standing: "passed", conflict: "main" }),
      listed("look", 3, 70, { standing: "waits", conflict: "main" }),
      listed("merged", 4, 60, { standing: "passed", conflict: "main", work: { repository: "owner/repo", branch: "merged", closed: true } }),
    ];
    expect(sections({ repository: "owner/repo", works }).groups.map((g) => [g.kind, g.works.map((w) => w.work.branch)])).toEqual([
      ["waits", ["look"]],
      ["failing", ["approved"]],
      ["passed", ["green"]],
      ["closed", ["merged"]],
    ]);
    expect(works.map(conflictOf)).toEqual([undefined, "main", "main", undefined]);
    // Its word says it already.
    expect(conflictOf(listed("clash", 5, 45, { standing: "conflict", conflict: "main" }))).toBeUndefined();
  });

  test("a running run's failures so far show apart; a failed or conflicting row says nothing of them", () => {
    const latest = (state: "running" | "done") => ({ head: "h", source: { kind: "local" as const, login: "dev" }, state, failed: 2 });
    expect(failedSoFar(listed("run", 1, 1, { standing: "running", latest: latest("running") }))).toBe(2);
    expect(failedSoFar(listed("red", 1, 1, { standing: "failed", latest: latest("done") }))).toBe(0);
    // The newest run is of an older head: the conflicting head has none.
    expect(failedSoFar(listed("clash", 1, 1, { standing: "conflict", conflict: "main", latest: latest("done") }))).toBe(0);
    expect(failedSoFar(listed("new", 1, 1))).toBe(0);
  });

  test("only a passed newest run that is local stands as local in the open work", () => {
    const at = (standing: Listed["standing"], kind: "local" | "ci") =>
      openStands(listed("w", 1, 1, { standing, latest: { head: "a", source: kind === "local" ? { kind, login: "mara" } : { kind, job: "proof", run_id: 1, run_attempt: 1, runner_name: "runner" }, state: "done", failed: 0 } }));
    expect(at("passed", "local")).toBe("local");
    expect(at("passed", "ci")).toBe("passed");
    for (const standing of ["waits", "failed", "cancelled", "conflict", "running"] as const) expect(at(standing, "local")).toBe(standing);
    expect(openStands(listed("new", 1, 1))).toBe("none");
  });

  test("how a local run went is said to be a local run's, and nothing else is", () => {
    const at = (standing: Listed["standing"], word: string, kind: "local" | "ci") =>
      wordOf(listed("w", 1, 1, { standing, word, latest: { head: "a", source: kind === "local" ? { kind, login: "mara" } : { kind, job: "proof", run_id: 1, run_attempt: 1, runner_name: "runner" }, state: "done", failed: 0 } }));
    expect(at("failed", "failed", "local")).toBe("local run failed");
    expect(at("cancelled", "stopped", "local")).toBe("local run stopped");
    expect(at("running", "running", "local")).toBe("runs locally");
    // What waits for a person and a conflict are not that run's word.
    expect(at("waits", "waits for a person", "local")).toBe("waits for a person");
    expect(at("conflict", "merge conflict with main", "local")).toBe("merge conflict with main");
    for (const [standing, word] of [["failed", "needs change"], ["cancelled", "stopped"], ["running", "waits for CI"], ["passed", "passed"]] as const) expect(at(standing, word, "ci")).toBe(word);
    expect(wordOf(listed("new", 1, 1, { word: "no run yet" }))).toBe("no run yet");
  });

  test("a work that changes before the listing arrives is kept until it comes", () => {
    const feed = new ListingFeed();
    expect(feed.take({ kind: "work", ...listed("a", 9, 50) })).toBeUndefined();
    const works = feed.take({ kind: "snapshot", repository: "owner/repo", cut: true, works: [listed("b", 2, 40), listed("a", 8, 30)] });
    expect(works?.cut).toBe(true);
    expect(works?.works.map((w) => [w.work.branch, w.seq])).toEqual([
      ["a", 9],
      ["b", 2],
    ]);
  });
});

describe("the repository page's sections", () => {
  test("keys 1 to 6 name the sections in order; any other key names none", () => {
    expect(["1", "2", "3", "4", "5", "6"].map(sectionOfKey)).toEqual(["work", "time", "health", "checks", "releases", "admin"]);
    expect(sectionOfKey("7")).toBeUndefined();
    expect(sectionOfKey("j")).toBeUndefined();
  });

  test("open work is every open work but the default branch's, those that need a person first", () => {
    const works = [
      listed("main", 1, 90, { standing: "passed" }),
      listed("run", 2, 80, { standing: "running" }),
      listed("look", 3, 70, { standing: "waits", waits: ["5 pictures"] }),
      listed("red", 4, 60, { standing: "failed" }),
      listed("gone", 8, 20, { standing: "waits", work: { repository: "owner/repo", branch: "gone", closed: true } }),
    ];
    const open = openWork({ repository: "owner/repo", main: "main", works });
    expect(open.map((w) => w.work.branch)).toEqual(["look", "red", "run"]);
    expect(openSummary(open)).toBe("3 open, 1 needs you");
    expect(openSummary(open.slice(1))).toBe("2 open");
    expect(openSummary([])).toBe("none open");
  });

  test("a duration has no space before its unit and at most two parts", () => {
    expect(dur(0.4)).toBe("0s");
    expect(dur(42)).toBe("42s");
    expect(dur(119.6)).toBe("2m");
    expect(dur(460)).toBe("7m 40s");
    expect(dur(3900)).toBe("1h 5m");
    expect(dur(7170)).toBe("2h");
  });

  test("the scale steps a whole number of seconds or minutes across a run", () => {
    expect(steps(460).map((s) => s.label)).toEqual(["0", "1m", "2m", "3m", "4m", "5m", "6m", "7m"]);
    expect(steps(460)[1]!.at).toBeCloseTo(60 / 460);
    expect(steps(50).map((s) => s.label)).toEqual(["0", "10s", "20s", "30s", "40s", "50s"]);
    expect(steps(0)).toEqual([{ at: 0, label: "0" }]);
  });

  const check = (name: string, from: number, seconds: number) => ({ check: name, from, seconds, ran: 3, failed: 0 });
  const lane = (name: string, opens: number, ends: number, gate = false): Lane => ({ name, gate, opens, ends, checks: [] });

  test("checks that overlap in a lane stack in rows; one that fits beside another shares its row", () => {
    const rows = stacked([check("a", 0, 10), check("b", 5, 10), check("c", 12, 3), check("d", 16, 1)]);
    expect(rows.map((r) => r.map((c) => c.check))).toEqual([["a", "c", "d"], ["b"]]);
    expect(stacked([])).toEqual([]);
  });

  test("the lane that ends last sets the pace; a gate never does", () => {
    expect(pace([lane("linux", 0, 300), lane("macos", 20, 460), lane("gate", 5, 470, true)])?.name).toBe("macos");
    expect(pace([lane("gate", 5, 470, true)])).toBeUndefined();
  });

  const health = (id: string, failed: number, trail: CheckHealth["trail"]): CheckHealth => ({ id, ran: trail.length, failed, median: 10, slowest: 20, newest: 10, trail });

  test("a check's trend is its time in each run it ran, oldest first", () => {
    const c = health("tests", 1, [{ kind: "passed", seconds: 12 }, { kind: "reused" }, { kind: "failed", seconds: 9 }, { kind: "absent" }, { kind: "passed", seconds: 8 }]);
    expect(trend(c)).toEqual([8, 9, 12]);
  });

  test("the check that fails most is named; none when nothing failed", () => {
    const quiet = health("fmt", 0, []);
    const loud = health("look", 4, []);
    const some = health("tests", 2, []);
    expect(failsMost([quiet, some, loud])?.id).toBe("look");
    expect(failsMost([quiet])).toBeUndefined();
  });
});

describe("where the page is", () => {
  test("a path names a repository, a work, or a share link", () => {
    expect(placeOf("/")).toEqual({ kind: "home" });
    expect(placeOf("/owner/repo")).toEqual({ kind: "repository", repository: "owner/repo" });
    expect(placeOf("/owner/repo/work/feat/x")).toEqual({ kind: "work" });
    expect(placeOf("/owner/repo/pull/3")).toEqual({ kind: "work" });
    expect(placeOf("/-/share/abc")).toEqual({ kind: "share", token: "abc" });
    // Where GitHub sends a person back to, which only shows when the sign in did not finish.
    expect(placeOf("/callback")).toEqual({ kind: "sign-in" });
    expect(sharedBy("/owner/repo/pull/3")).toBeUndefined();
  });

  test("a work's own page is its pull request, else its branch with each segment escaped", () => {
    expect(pageOf({ repository: "owner/repo", branch: "feat/x", pull: { number: 3, title: "t" } })).toBe("/owner/repo/pull/3");
    expect(pageOf({ repository: "owner/repo", branch: "feat/a b#c", pull: null })).toBe("/owner/repo/work/feat/a%20b%23c");
    expect(placeOf(pageOf({ repository: "owner/repo", branch: "feat/x", pull: null }))).toEqual({ kind: "work" });
  });

  test("through a share link the files are asked for with its token", () => {
    expect(grantPath("r1", undefined)).toBe("/api/v2/runs/r1/grant");
    expect(grantPath("r1", "t0k")).toBe("/api/v2/runs/r1/grant?share=t0k");
  });

  test("a share link says nothing, and its sign in is the page's once, not each picture's", () => {
    expect(canSay("shared")).toBe(false);
    expect(maySignIn("shared")).toBe(false);
    expect(maySignIn({ login: null })).toBe(true);
    expect(canSay({ login: "writer", role: "write" })).toBe(true);
  });
});
