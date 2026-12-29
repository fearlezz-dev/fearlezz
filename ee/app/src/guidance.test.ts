import { describe, expect, test } from "bun:test";
import type { Admin } from "./admin";
import { calmLine, failedInCi, guidance, partLine, unknownInCi } from "./guidance";
import type { Listed, ListedStanding } from "./proof";

const listed = (branch: string, standing: ListedStanding, more: Partial<Listed> = {}): Listed => ({
  work: { repository: "owner/site", branch, pull: { number: 7, title: `feat: ${branch}` } },
  path: `/owner/site/${branch}`,
  seq: 1,
  active: 0,
  latest: null,
  pictures: 0,
  notes: 0,
  weakened: false,
  standing,
  word: standing,
  waits: [],
  ...more,
});
const main = (standing: ListedStanding, more: Partial<Listed> = {}) => listed("main", standing, { work: { repository: "owner/site", branch: "main" }, path: "/owner/site/main", ...more });
const works = (...works: Listed[]) => ({ repository: "owner/site", main: "main", works });

const admin = (more: Partial<Admin> = {}): Admin => ({
  role: "admin",
  stuck: [],
  weaker: [],
  owed: { check_runs: 0, comments: 0, tried_at: null, error: null, next_at: null, blocked: [] },
  roles: null,
  swept: { at: null, open: 0 },
  ...more,
});
const stuck = { path: "/owner/site/pull/7", branch: "one", title: "one", stuck: { cause: "proving", since: 0, said: "stuck" } } as Admin["stuck"][number];

describe("what a repository's page says needs action", () => {
  test("a failing default branch comes first, then the first change with what it asks, then how many more", () => {
    const steps = guidance(
      works(main("failed"), listed("red", "failed"), listed("look", "waits", { waits: ["2 pictures to look at", "1 open note"] }), listed("run", "running"), listed("clash", "passed", { conflict: "main" })),
      undefined,
    );
    expect(steps).toEqual([
      { kind: "branch", name: "main", detail: "failed", act: "See why", path: "/owner/site/main" },
      { kind: "change", name: "feat: look", number: 7, detail: "2 pictures to look at, 1 open note", act: "Review it", path: "/owner/site/look" },
      { kind: "more", name: "2 more changes need action", act: "Show them", section: "work" },
    ]);
  });

  test("when more works are open than listed, how many more need action is a least", () => {
    const more = (...branches: string[]) => guidance({ ...works(...branches.map((b) => listed(b, "failed"))), cut: true }, undefined).at(-1);
    expect(more("a", "b", "c")).toMatchObject({ kind: "more", name: "At least 2 more changes need action" });
    expect(more("a", "b")).toMatchObject({ kind: "more", name: "At least 1 more change needs action" });
  });

  test("a change is named by what stops it when nothing waits for a look", () => {
    const only = (l: Listed) => guidance(works(l), undefined)[0];
    expect(only(listed("clash", "passed", { conflict: "main" }))).toMatchObject({ detail: "conflicts with main", act: "See why" });
    expect(only(listed("stop", "cancelled", { word: "stopped" }))).toMatchObject({ detail: "stopped", act: "See why" });
    // A branch without a pull request goes by its name.
    const branch = only(listed("spike", "failed", { work: { repository: "owner/site", branch: "spike" } }));
    expect(branch).toMatchObject({ name: "spike", detail: "failed" });
    expect(branch).not.toHaveProperty("number");
  });

  test("what stopped a work is said first, also while something else on it waits", () => {
    const only = (l: Listed) => guidance(works(l), undefined)[0];
    const waits = ["1 open note"];
    expect(only(listed("red", "failed", { waits }))).toMatchObject({ detail: "failed, 1 open note", act: "See why" });
    expect(only(listed("stop", "cancelled", { word: "stopped", waits }))).toMatchObject({ detail: "stopped, 1 open note", act: "See why" });
    expect(only(listed("clash", "conflict", { word: "merge conflict", waits, conflict: "main" }))).toMatchObject({ detail: "merge conflict, 1 open note", act: "See why" });
    expect(only(listed("both", "failed", { conflict: "main" }))).toMatchObject({ detail: "failed, conflicts with main", act: "See why" });
    // It waits for a person's look; the conflict is said beside it.
    expect(only(listed("look", "waits", { waits, conflict: "main" }))).toMatchObject({ detail: "1 open note, conflicts with main", act: "Review it" });
    expect(only(listed("run", "running", { waits, conflict: "main" }))).toMatchObject({ detail: "conflicts with main, 1 open note", act: "See why" });
    // The default branch the same.
    expect(guidance(works(main("failed", { waits })), undefined)[0]).toMatchObject({ kind: "branch", detail: "failed, 1 open note", act: "See why" });
  });

  test("what runs, passed or closed asks nothing", () => {
    const closed = listed("gone", "waits", { work: { repository: "owner/site", branch: "gone", closed: true } });
    expect(guidance(works(main("passed"), listed("run", "running"), listed("green", "passed"), listed("new", "none"), closed), admin())).toEqual([]);
  });

  test("a local run of the default branch where nothing waits asks nothing, however it went, where CI's does", () => {
    const by = (source: NonNullable<Listed["latest"]>["source"]) => ({ latest: { head: "a", source, state: "done", failed: 1 } as NonNullable<Listed["latest"]> });
    const local = by({ kind: "local", login: "mara" });
    const ci = by({ kind: "ci" } as NonNullable<Listed["latest"]>["source"]);
    for (const standing of ["failed", "cancelled", "waits"] as const) {
      expect(guidance(works(main(standing, local)), undefined)).toEqual([]);
      expect(guidance(works(main(standing, ci)), undefined)).toMatchObject([{ kind: "branch", name: "main" }]);
    }
    // A change is not a default branch: its own local run still says what stopped it.
    expect(guidance(works(main("failed", local), listed("red", "failed", local)), undefined)).toMatchObject([{ kind: "change", name: "feat: red", detail: "local run failed" }]);
  });

  test("a local run that stopped a change is said to be one, and CI's is not", () => {
    const by = (kind: string) => ({ latest: { head: "a", source: { kind, login: "mara" }, state: "done", failed: 2 } as unknown as NonNullable<Listed["latest"]> });
    const detail = (work: Listed) => guidance(works(work), undefined)[0]?.detail;
    expect(detail(listed("red", "failed", by("local")))).toBe("local run failed");
    expect(detail(listed("red", "failed", { ...by("local"), conflict: "main", waits: ["1 open note"] }))).toBe("local run failed, conflicts with main, 1 open note");
    expect(detail(listed("red", "cancelled", { ...by("local"), word: "stopped" }))).toBe("local run stopped");
    expect(detail(listed("red", "failed", by("ci")))).toBe("failed");
    expect(detail(listed("red", "cancelled", { ...by("ci"), word: "stopped" }))).toBe("stopped");
    // A conflict is GitHub's word, also when the newest run is a local one.
    expect(detail(listed("red", "conflict", { ...by("local"), word: "merge conflict with main" }))).toBe("merge conflict with main");
  });

  test("a change that asks for something else says that its newest run is a local one, and nothing of CI when the host does not say", () => {
    const by = (head: string, kind: string) => ({ latest: { head, source: { kind, login: "mara" }, state: "done", failed: 0 } as unknown as NonNullable<Listed["latest"]> });
    const detail = (work: Listed) => guidance(works(work), undefined)[0]?.detail;
    const waits = ["1 open note"];
    // Without `ci_failed`, as from an older host or one that does not know of a failure, of this head or an older one.
    for (const head of ["a", "older"]) expect(detail(listed("look", "waits", { ...by(head, "local"), waits }))).toBe("1 open note, newest run is local");
    expect(detail(listed("look", "waits", { ...by("a", "local"), waits, conflict: "main" }))).toBe("1 open note, conflicts with main, newest run is local");
    expect(detail(listed("clash", "passed", { ...by("a", "local"), conflict: "main" }))).toBe("conflicts with main, newest run is local");
    expect(detail(listed("look", "waits", { ...by("a", "ci"), waits }))).toBe("1 open note");
    expect(detail(listed("clash", "passed", { ...by("a", "ci"), conflict: "main" }))).toBe("conflicts with main");
  });

  test("what waits on the default branch still asks after a local run, which moves no review and itself says nothing", () => {
    const latest = { head: "a", source: { kind: "local", login: "mara" }, state: "done", failed: 1 } as NonNullable<Listed["latest"]>;
    for (const standing of ["passed", "failed", "cancelled", "running", "waits"] as const) {
      const waiting = (...waits: string[]) => guidance(works(main(standing, { latest, waits })), undefined);
      expect(waiting()).toEqual([]);
      expect(waiting("1 open note")).toEqual([{ kind: "branch", name: "main", detail: "1 open note", act: "Review it", path: "/owner/site/main" }]);
      expect(waiting("5 pictures to look at", "a weakening to accept")).toMatchObject([{ detail: "5 pictures to look at, a weakening to accept", act: "Review it" }]);
      // Nor does it resolve a conflict.
      const clash = (waits: string[]) => guidance(works(main(standing, { latest, waits, conflict: "release" })), undefined);
      expect(clash([])).toMatchObject([{ kind: "branch", detail: "conflicts with release", act: "See why" }]);
      expect(clash(["1 open note"])).toMatchObject([{ detail: "conflicts with release, 1 open note", act: "See why" }]);
    }
    // One no CI ran for, as it conflicts.
    expect(guidance(works(main("conflict", { latest, word: "merge conflict", conflict: "release" })), undefined)).toMatchObject([{ kind: "branch", detail: "merge conflict", act: "See why" }]);
  });

  test("what waits on a change still asks while a local run of it goes, since that moves no review", () => {
    const by = (source: object) => ({ latest: { head: "a", source, state: "running", failed: 0 } as unknown as NonNullable<Listed["latest"]> });
    const waits = ["a weakening to accept"];
    const local = by({ kind: "local", login: "mara" });
    expect(guidance(works(listed("weaker", "running", { ...local, weakened: true, waits })), undefined)).toEqual([
      { kind: "change", name: "feat: weaker", number: 7, detail: "a weakening to accept, newest run is local", act: "Review it", path: "/owner/site/weaker" },
    ]);
    expect(guidance(works(listed("clean", "running", local)), undefined)).toEqual([]);
    // CI is making the proof anew: what waits is known once it is there.
    expect(guidance(works(listed("ci", "running", { ...by({ kind: "ci" }), waits })), undefined)).toEqual([]);
  });

  test("a stuck review is asked for once: with its work when that says it stopped, else with Admin", () => {
    // Admin was read while the works had no pull request yet: their addresses differ.
    const at = (branch: string) => ({ ...stuck, branch, path: `/owner/site/work/${branch}` });
    const names = (state: ReturnType<typeof works>, ...branches: string[]) => guidance(state, admin({ stuck: branches.map(at) })).map((s) => [s.kind, s.name]);
    expect(names(works(main("cancelled"), listed("one", "cancelled"), listed("two", "cancelled"), listed("run", "running")), "one", "two", "main", "run")).toEqual([
      ["branch", "main"],
      ["change", "feat: one"],
      ["more", "1 more change needs action"],
      ["admin", "1 review is stuck"],
    ]);
    // What else a work asks does not say that its review is stuck, nor does a local run that stopped.
    const local = { latest: { head: "a", source: { kind: "local", login: "mara" }, state: "cancelled", failed: 0 } as NonNullable<Listed["latest"]> };
    for (const work of [listed("one", "waits", { waits: ["1 open note"] }), listed("one", "failed"), listed("one", "cancelled", local)]) {
      expect(names(works(work), "one")).toEqual([
        ["change", "feat: one"],
        ["admin", "1 review is stuck"],
      ]);
    }
  });

  test("Admin is named for what does not settle by itself, never for what is only on its way", () => {
    const owed = { ...admin().owed, check_runs: 2, next_at: 60 };
    expect(guidance(works(), admin({ owed }))).toEqual([]);
    expect(guidance(works(), admin({ stuck: [stuck, stuck] }))).toEqual([{ kind: "admin", name: "2 reviews are stuck", act: "Go to Admin", section: "admin" }]);
    const blocked = [{ kind: "check run", pull: 7, why: "Resource not accessible" }];
    expect(guidance(works(), admin({ stuck: [stuck], owed: { ...owed, blocked } }))).toEqual([
      { kind: "admin", name: "1 review is stuck, and GitHub refused what the host sent", act: "Go to Admin", section: "admin" },
    ]);
    expect(guidance(works(), admin({ owed: { ...owed, blocked } }))[0]?.name).toBe("GitHub refused what the host sent");
  });

  test("that nothing needs action is only said of what is known now", () => {
    const known = { kind: "admin", admin: admin() } as const;
    expect(calmLine(true, known)).toBe("No change needs action.");
    expect(calmLine(false, known)).toBe("Not connected now, so this may not be all.");
    // What waits in Admin is not known: it says so instead of passing over it.
    expect(calmLine(true, { kind: "loading" })).toBe("No change needs action. Admin is still loading.");
    expect(calmLine(true, { kind: "failed" })).toBe("No change needs action. What waits in Admin could not be loaded.");
    expect(calmLine(true, { kind: "signed-out" })).toBe("No change needs action. Sign in to see what waits in Admin.");
    // Admin looks only at so many.
    const some = { kind: "admin", admin: admin({ swept: { at: null, open: 100, cut: true } }) } as const;
    expect(calmLine(true, some)).toBe("No change needs action. Admin looks only at the most active changes.");
    // More works are open than the host lists.
    expect(calmLine(true, known, true)).toBe("No change listed here needs action, but more may be open than fit here.");
    expect(calmLine(true, { kind: "failed" }, true)).toBe("No change listed here needs action, but more may be open than fit here. What waits in Admin could not be loaded.");
  });

  test("after a local run of the default branch it says that whether it passes in CI is not known", () => {
    const known = { kind: "admin", admin: admin() } as const;
    const said = "The newest run of main is a local one, so whether it passes in CI is not known here.";
    const by = (source: object) => works(main("passed", { latest: { head: "a", source, state: "done", failed: 0 } as unknown as NonNullable<Listed["latest"]> }));
    const local = unknownInCi(by({ kind: "local", login: "mara" }));
    expect(local).toBe(said);
    expect(unknownInCi(by({ kind: "ci" }))).toBeUndefined();
    expect(unknownInCi(works())).toBeUndefined();
    expect(calmLine(true, known, false, local)).toBe(`No change needs action. ${said}`);
    expect(calmLine(true, { kind: "loading" }, false, local)).toBe(`No change needs action. ${said} Admin is still loading.`);
    // Beside steps too: a default branch that CI left failed is not among them.
    expect(partLine(known, false, local)).toBe(said);
    expect(partLine({ kind: "failed" }, true, local)).toBe(`More may be open than fit here. ${said} What waits in Admin could not be loaded.`);
  });

  test("a pull request whose newest run is a local one that asks nothing is not known to pass in CI", () => {
    const local = { latest: { head: "a", source: { kind: "local", login: "mara" }, state: "done", failed: 0 } as NonNullable<Listed["latest"]> };
    const ci = { latest: { head: "a", source: { kind: "ci" }, state: "done", failed: 0 } as unknown as NonNullable<Listed["latest"]> };
    const one = "The newest run of 1 open pull request is a local one, so whether it passes in CI is not known here.";
    expect(unknownInCi(works(main("passed", ci), listed("a", "passed", local), listed("b", "passed", ci)))).toBe(one);
    expect(unknownInCi(works(listed("a", "running", local)))).toBe(one);
    expect(unknownInCi(works(listed("a", "passed", local), listed("b", "running", local)))).toBe(
      "The newest runs of 2 open pull requests are local ones, so whether they pass in CI is not known here.",
    );
    // The default branch and a pull request, each said.
    expect(unknownInCi(works(main("passed", local), listed("a", "passed", local)))).toBe(`The newest run of main is a local one, so whether it passes in CI is not known here. ${one}`);
    // One that asks for something is among the steps already, a closed one asks nothing, and a
    // branch without a pull request has no CI to know of.
    const { work } = listed("a", "passed");
    expect(unknownInCi(works(listed("a", "failed", local)))).toBeUndefined();
    expect(unknownInCi(works(listed("a", "passed", { ...local, work: { ...work, closed: true } })))).toBeUndefined();
    expect(unknownInCi(works(listed("a", "passed", { ...local, work: { repository: work.repository, branch: "a" } })))).toBeUndefined();
  });

  test("a CI failure behind a newer local run is said, apart from what is not known, and never twice", () => {
    const known = { kind: "admin", admin: admin() } as const;
    const local = { latest: { head: "a", source: { kind: "local", login: "mara" }, state: "done", failed: 0 } as NonNullable<Listed["latest"]> };
    const red = { ...local, ci_failed: true };
    const one = "CI failed on 1 open pull request whose newest run is a local one.";
    const says = (...rows: Listed[]) => [failedInCi(works(...rows)), unknownInCi(works(...rows))];

    expect(says(listed("a", "passed", red))).toEqual([one, undefined]);
    expect(says(listed("a", "running", red))).toEqual([one, undefined]);
    expect(says(listed("a", "passed", red), listed("b", "passed", red))).toEqual(["CI failed on 2 open pull requests whose newest runs are local ones.", undefined]);
    // One where it failed, others where that is not known.
    expect(says(listed("a", "passed", red), listed("b", "passed", local))).toEqual([one, "The newest run of 1 other open pull request is a local one, so whether it passes in CI is not known here."]);
    expect(says(listed("a", "passed", red), listed("b", "passed", local), listed("c", "running", local))[1]).toBe(
      "The newest runs of 2 other open pull requests are local ones, so whether they pass in CI is not known here.",
    );
    // An older host does not say it, so it is not known, as ever.
    expect(says(listed("a", "passed", local))).toEqual([undefined, "The newest run of 1 open pull request is a local one, so whether it passes in CI is not known here."]);

    // It is no step and in no count, yet the page never says that nothing needs action beside it.
    expect(guidance(works(listed("a", "passed", red)), undefined)).toEqual([]);
    expect(calmLine(true, known, false, undefined, one)).toBe(one);
    expect(calmLine(true, { kind: "loading" }, true, "Not known.", one)).toBe(`${one} More may be open than fit here. Not known. Admin is still loading.`);
    expect(calmLine(false, known, false, undefined, one)).toBe("Not connected now, so this may not be all.");
    expect(partLine(known, true, "Not known.", one)).toBe(`More may be open than fit here. ${one} Not known.`);

    // One that needs action already says it there, and only there.
    const step = (standing: ListedStanding, more: Partial<Listed>) => {
      const rows = [listed("a", standing, { ...red, ...more })];
      expect(says(...rows)).toEqual([undefined, undefined]);
      const steps = guidance(works(...rows), undefined);
      expect(steps.length).toBe(1);
      return [steps[0]!.detail, steps[0]!.act];
    };
    expect(step("waits", { waits: ["1 open note"] })).toEqual(["1 open note, newest run is local, CI failed", "Review it"]);
    expect(step("waits", { waits: ["a weakening to accept"], conflict: "main" })).toEqual(["a weakening to accept, conflicts with main, newest run is local, CI failed", "Review it"]);
    expect(step("passed", { conflict: "main" })).toEqual(["conflicts with main, newest run is local, CI failed", "See why"]);
    expect(step("failed", { word: "failed", waits: ["1 open note"] })).toEqual(["local run failed, CI failed, 1 open note", "See why"]);
    expect(step("cancelled", { word: "stopped" })).toEqual(["local run stopped, CI failed", "See why"]);
    // The rows behind "more" say it in Open work; the count stays what it was.
    const more = guidance(works(listed("a", "failed", red), listed("b", "failed", red), listed("c", "passed", red)), undefined);
    expect(more.map((s) => s.name)).toEqual(["feat: a", "1 more change needs action"]);
    // Beside a first change that says so itself, the others are said to be others, also those that
    // only "more" counts.
    const two = "CI also failed on 2 other open pull requests whose newest runs are local ones.";
    expect(failedInCi(works(listed("a", "failed", red), listed("b", "failed", red), listed("c", "passed", red)))).toBe(two);
    // The one not known is another than the first change, whose failure is known.
    expect(says(listed("a", "failed", red), listed("c", "passed", local))).toEqual([undefined, "The newest run of 1 other open pull request is a local one, so whether it passes in CI is not known here."]);
    // The first change says nothing of CI: every one that failed there is counted, none as other.
    const waits = listed("a", "waits", { ...local, waits: ["1 open note"] });
    expect(says(waits, listed("b", "failed", red))).toEqual([one, undefined]);
    expect(says(waits, listed("b", "failed", red), listed("c", "passed", red))).toEqual(["CI failed on 2 open pull requests whose newest runs are local ones.", undefined]);
    expect(says(waits, listed("b", "failed", red), listed("c", "passed", local))[1]).toBe("The newest run of 1 other open pull request is a local one, so whether it passes in CI is not known here.");
    expect(failedInCi(works(listed("a", "failed", red), listed("b", "passed", red), listed("c", "passed", red)))).toBe(two);
    expect(failedInCi(works(listed("a", "failed", local), listed("b", "passed", red)))).toBe(one);
  });

  test("beside steps it says what they may leave out, and nothing when they are all", () => {
    const known = { kind: "admin", admin: admin() } as const;
    expect(partLine(known)).toBeUndefined();
    expect(partLine(known, true)).toBe("More may be open than fit here.");
    expect(partLine({ kind: "failed" })).toBe("What waits in Admin could not be loaded.");
    // It answered before, and reading it again failed.
    expect(partLine({ ...known, old: true })).toBe("What waits in Admin could not be loaded.");
    expect(partLine({ kind: "failed" }, true)).toBe("More may be open than fit here. What waits in Admin could not be loaded.");
    // Admin looks only at so many.
    const some = { kind: "admin", admin: admin({ swept: { at: null, open: 100, cut: true } }) } as const;
    expect(partLine(some)).toBe("Admin looks only at the most active changes.");
    expect(partLine(some, true)).toBe("More may be open than fit here. Admin looks only at the most active changes.");
    // Nothing went wrong: Admin says so itself, in its section.
    expect(partLine({ kind: "loading" })).toBeUndefined();
    expect(partLine({ kind: "signed-out" })).toBeUndefined();
  });
});
