import { describe, expect, test } from "bun:test";
import type { Listed, ListedStanding, Waiting, Watched } from "./proof";
import { asksKnown, detailOf, healthLine, inboxLine, mainStands, openLine, workStands } from "./repositories";

const listed = (standing: ListedStanding, more: Partial<Listed> = {}): Listed => ({
  work: { repository: "owner/site", branch: "feat/one", pull: { number: 1, title: "feat: one" } },
  path: "/owner/site/pull/1",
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

const watched = (main?: ListedStanding, waiting = 0, failing = 0): Watched => ({
  repository: "owner/site",
  ...(main ? { main: listed(main) } : {}),
  waiting,
  failing,
  active: 0,
});

describe("the repositories page", () => {
  test("names the inbox by its own count of asks", () => {
    const none = { starts: [], starts_unread: [] };
    expect([0, 1, 7].map((n) => inboxLine(n, none))).toEqual(["Nothing needs you", "1 ask needs you", "7 asks need you"]);
    // Workflows to start are no asks, so they change no count, but then something is left to do.
    const some = { starts: [{ repository: "owner/site", pull: 1, title: "A", url: "https://github.com/owner/site/pull/1", since: 1 }], starts_unread: [] };
    expect([0, 1].map((n) => inboxLine(n, some))).toEqual(["Only workflows to start", "1 ask needs you"]);
    const unread = { starts: [], starts_unread: ["owner/site"] };
    expect([0, 1].map((n) => inboxLine(n, unread))).toEqual(["Workflows may wait to start", "1 ask needs you"]);
  });

  test("counts asks plainly only when all of them are known", () => {
    const asks = [{}] as Waiting[];
    expect(asksKnown({ asks: [], unsure: 0, finding: false })).toBe("0");
    expect(asksKnown({ asks: [], unsure: 0, finding: true })).toBe("not known");
    expect(asksKnown({ asks, unsure: 1, finding: false })).toBe("1 or more");
  });

  test("says how the default branches stand", () => {
    expect(healthLine([watched("failed"), watched("passed"), watched()], true)).toBe("3 repositories · 1 default branch fails");
    expect(healthLine([watched("failed"), watched("failed")], true)).toBe("2 repositories · 2 default branches fail");
    expect(healthLine([watched("passed")], true)).toBe("1 repository · every default branch here passed");
  });

  test("never says every default branch passed when one did not, or has no run", () => {
    for (const other of [watched(), watched("running"), watched("cancelled"), watched("waits")]) {
      expect(healthLine([watched("passed"), other], true)).toBe("2 repositories");
    }
  });

  test("never says every default branch passed when not all is known, but still says one fails", () => {
    expect(healthLine([watched("passed")], false)).toBe("1 repository");
    expect(healthLine([watched("passed"), watched("failed")], false)).toBe("2 repositories · 1 default branch fails");
  });

  test("a local run of a default branch neither passes nor fails it", () => {
    const run = { head: "a", state: "done", failed: 0 } as const;
    const by = (source: NonNullable<Listed["latest"]>["source"]) => (standing: ListedStanding): Watched => ({
      ...watched(standing, 1),
      main: listed(standing, { latest: { ...run, source } as NonNullable<Listed["latest"]> }),
    });
    const local = by({ kind: "local", login: "mara" });
    const ci = by({ kind: "ci" } as NonNullable<Listed["latest"]>["source"]);
    for (const standing of ["passed", "failed", "running", "waits", "cancelled"] as const) {
      expect(mainStands(local(standing))).toBe("local");
      expect(mainStands(ci(standing))).toBe(standing);
      expect(healthLine([watched("passed"), local(standing)], true)).toBe("2 repositories");
    }
    expect(mainStands(watched())).toBe("none");
    expect(healthLine([ci("passed"), ci("failed")], true)).toBe("2 repositories · 1 default branch fails");
  });

  test("a repository's open work waits for a person, not always this one", () => {
    expect(openLine(watched("passed", 2, 1))).toBe("2 wait for a person, 1 failing");
    expect(openLine(watched("passed", 1))).toBe("1 waits for a person");
    expect(openLine(watched("passed", 0, 3))).toBe("3 failing");
    expect(openLine(watched("passed"))).toBe("");
  });

  test("a work says its repository, what waits on it and that a local run is unproven", () => {
    expect(detailOf(listed("waits", { waits: ["5 pictures to look at", "1 open note"] }))).toBe("owner/site · 5 pictures to look at, 1 open note");
    const local = { head: "a", source: { kind: "local", login: "mara" }, state: "done", failed: 2 } as NonNullable<Listed["latest"]>;
    expect(detailOf(listed("passed", { latest: { ...local, failed: 0 } }))).toBe("owner/site · local run, not reviewed");
    const running = { ...local, source: { kind: "ci" }, state: "running", failed: 1 } as unknown as NonNullable<Listed["latest"]>;
    expect(detailOf(listed("running", { latest: running }))).toBe("owner/site · 1\u00a0failed so far");
  });

  // The number and its word are joined by a space no line breaks at, so a narrow row keeps them together.
  test("a local run of a work is no pass or failure of it, and its line keeps what went wrong", () => {
    const latest = (state: string, failed: number) => ({ head: "a", source: { kind: "local", login: "mara" }, state, failed }) as NonNullable<Listed["latest"]>;
    const went = [
      ["passed", "passed", latest("done", 0), ""],
      ["failed", "failed", latest("done", 2), " · 2\u00a0failed"],
      ["running", "running", latest("running", 0), " · running"],
      ["running", "running", latest("running", 1), " · running · 1\u00a0failed so far"],
      ["cancelled", "stopped", latest("cancelled", 0), " · stopped"],
      ["cancelled", "stopped", latest("cancelled", 1), " · stopped · 1\u00a0failed so far"],
    ] as const;
    for (const [standing, word, latest, said] of went) {
      const work = listed(standing, { latest, word });
      expect(workStands(work)).toBe("local");
      expect(detailOf(work)).toBe(`owner/site · local run, not reviewed${said}`);
    }
  });

  test("a local run hides neither that a person is waited for nor a conflict, and CI's run stands as it went", () => {
    const local = { head: "a", source: { kind: "local", login: "mara" }, state: "done", failed: 0 } as NonNullable<Listed["latest"]>;
    const waits = listed("waits", { latest: local, waits: ["1 open note"] });
    expect(workStands(waits)).toBe("waits");
    expect(detailOf(waits)).toBe("owner/site · 1 open note · local run, not reviewed");
    expect(workStands(listed("conflict", { latest: local }))).toBe("conflict");
    expect(detailOf(listed("conflict", { latest: { ...local, failed: 2 } }))).toBe("owner/site · local run, not reviewed · 2\u00a0failed");
    // A conflict stands before how the run goes, so the line says that it has not ended.
    expect(detailOf(listed("conflict", { latest: { ...local, state: "running", failed: 1 } }))).toBe("owner/site · local run, not reviewed · running · 1\u00a0failed so far");
    expect(detailOf(listed("conflict", { latest: { ...local, state: "cancelled" } }))).toBe("owner/site · local run, not reviewed · stopped");
    const ci = { ...local, source: { kind: "ci" } } as unknown as NonNullable<Listed["latest"]>;
    for (const standing of ["passed", "failed", "running", "waits", "cancelled", "conflict"] as const) expect(workStands(listed(standing, { latest: ci }))).toBe(standing);
    expect(workStands(listed("none"))).toBe("none");
  });
});
