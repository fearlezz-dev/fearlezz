import { describe, expect, test } from "bun:test";
import { grantPath } from "./grant";
import { pageOf, placeOf, sharedBy } from "./place";
import type { Listed } from "./proof";
import { failedSoFar, ListingFeed, sections, tabOf, upsert } from "./repository";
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

  test("a running run's failures so far show apart; a failed or conflicting row says nothing of them", () => {
    const latest = (state: "running" | "done") => ({ head: "h", source: { kind: "local" as const, login: "dev" }, state, failed: 2 });
    expect(failedSoFar(listed("run", 1, 1, { standing: "running", latest: latest("running") }))).toBe(2);
    expect(failedSoFar(listed("red", 1, 1, { standing: "failed", latest: latest("done") }))).toBe(0);
    // The newest run is of an older head: the conflicting head has none.
    expect(failedSoFar(listed("clash", 1, 1, { standing: "conflict", conflict: "main", latest: latest("done") }))).toBe(0);
    expect(failedSoFar(listed("new", 1, 1))).toBe(0);
  });

  test("the hash names the tab", () => {
    expect(tabOf("#looks")).toBe("looks");
    expect(tabOf("#health")).toBe("health");
    expect(tabOf("")).toBe("works");
    expect(tabOf("#other")).toBe("works");
  });

  test("a work that changes before the listing arrives is kept until it comes", () => {
    const feed = new ListingFeed();
    expect(feed.take({ kind: "work", ...listed("a", 9, 50) })).toBeUndefined();
    const works = feed.take({ kind: "snapshot", repository: "owner/repo", works: [listed("b", 2, 40), listed("a", 8, 30)] });
    expect(works?.works.map((w) => [w.work.branch, w.seq])).toEqual([
      ["a", 9],
      ["b", 2],
    ]);
  });
});

describe("where the page is", () => {
  test("a path names a repository, a work, or a share link", () => {
    expect(placeOf("/")).toEqual({ kind: "home" });
    expect(placeOf("/owner/repo")).toEqual({ kind: "repository", repository: "owner/repo" });
    expect(placeOf("/owner/repo/work/feat/x")).toEqual({ kind: "work" });
    expect(placeOf("/owner/repo/pull/3")).toEqual({ kind: "work" });
    expect(placeOf("/-/share/abc")).toEqual({ kind: "share", token: "abc" });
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
