import { describe, expect, test } from "bun:test";
import { columns, from, gapLine, keyOf, leadsTo, measureLine, moveOf, moved, quietHead, quietLine, short, startsShown, startsUnreadLine, tabTitle, titleOf, unsureLine } from "./needs";
import type { AskKind, Listed, ListedStanding, Start, Waiting } from "./proof";

const NOW = 1_795_000_000;
const MIN = 60;

const ask = (kind: AskKind, number: number, ago: number, repository = "owner/site"): Waiting => ({
  kind,
  work: { repository, branch: `feat/${number}`, pull: { number, title: `Change ${number}` } },
  path: `/${repository}/pull/${number}`,
  words: "words",
  since: NOW - ago,
});

describe("the overview", () => {
  const asks = [ask("look", 1, MIN), ask("merge", 2, 2 * MIN), ask("look", 3, 9 * MIN), ask("conflict", 4, 0)];

  test("has a column per kind that waits, in one order, each longest waiting first", () => {
    expect(columns(asks).map((c) => [c.name, c.asks.map((a) => a.work.pull?.number)])).toEqual([
      ["Merge", [2]],
      ["Look", [3, 1]],
      ["Conflict", [4]],
    ]);
  });

  test("keys walk the cards: a number to a column, up and down through all, sideways by row", () => {
    const cols = columns(asks);
    const at = (kind: AskKind, n: number) => `${kind} /owner/site/pull/${n}`;
    expect(moved(cols, undefined, "down")).toBe(at("look", 3));
    expect(moved(cols, at("look", 3), "down")).toBe(at("look", 1));
    expect(moved(cols, at("conflict", 4), "down")).toBe(at("conflict", 4));
    expect(moved(cols, at("look", 1), "right")).toBe(at("conflict", 4));
    expect(moved(cols, at("merge", 2), "left")).toBe(at("merge", 2));
    expect(moved(cols, at("merge", 2), 2)).toBe(at("look", 3));
    expect(moved(cols, at("merge", 2), 5)).toBe(at("merge", 2));
    expect(moved([], undefined, "right")).toBeUndefined();
    expect(["j", "ArrowUp", "3", "6", "x"].map(moveOf)).toEqual(["down", "up", 3, undefined, undefined]);
  });

  test("says how long the oldest waits, and from how many pull requests and repositories", () => {
    // One pull request that asks twice counts once.
    const twice = [ask("look", 1, 125 * MIN), ask("stuck", 1, MIN), ask("merge", 2, MIN, "owner/tool")];
    expect(measureLine(twice, NOW)).toBe("oldest waits 2h · 2 pull requests in 2 repositories");
    expect(measureLine([ask("look", 1, 20)], NOW)).toBe("oldest waits 20s · 1 pull request in 1 repository");
  });

  test("durations are written short, without a space", () => {
    expect([short(20), short(25 * MIN), short(120 * MIN), short(3 * 24 * 60 * MIN)]).toEqual(["20s", "25m", "2h", "3d"]);
  });

  test("says when GitHub did not answer, so nothing shown is not nothing waiting", () => {
    expect(unsureLine(1)).toBe("GitHub did not answer about 1 repository, so more may wait there.");
    expect(unsureLine(2)).toContain("2 repositories");
  });

  test("says why more may wait than is shown, and nothing when all of it is known", () => {
    expect(gapLine({ unsure: 2, finding: true })).toBe(unsureLine(2));
    expect(gapLine({ unsure: 0, finding: true })).toContain("still finding your repositories");
    expect(gapLine({ unsure: 0, finding: false })).toBeUndefined();
  });

  test("a background tab's title says how many wait", () => {
    expect([tabTitle(0), tabTitle(3)]).toEqual(["Needs you · Fearlezz", "(3) Needs you · Fearlezz"]);
  });

  test("with nothing waiting says what CI proves and what failed, which ask nothing", () => {
    const mine = (...standings: ListedStanding[]) => standings.map((standing) => ({ standing }) as Listed);
    expect(quietLine(mine("running", "running", "failed"))).toBe("CI proves 2 changes of yours. 1 change of yours needs more work first.");
    const local = { standing: "running", latest: { source: { kind: "local", login: "mara" } } } as Listed;
    expect(quietLine([local])).toBe("Nothing of yours is being proven.");
    expect(quietLine(mine("passed"))).toBe("Nothing of yours is being proven.");
  });
});

describe("a card", () => {
  test("says its change, where it comes from and how long it waits", () => {
    const merge = ask("merge", 137, 14 * MIN);
    expect(titleOf(merge)).toBe("Change 137");
    expect(from(merge, NOW)).toBe("site · pull 137 · 14m");
    expect(keyOf(merge)).toBe("merge /owner/site/pull/137");
  });

  test("leads to where a person does what it asks", () => {
    expect(leadsTo(ask("look", 7, 0)).href).toBe("/owner/site/pull/7#review");
    for (const kind of ["merge", "accept", "stuck", "conflict"] as const) {
      expect(leadsTo(ask(kind, 7, 0)).href).toBe("/owner/site/pull/7");
    }
  });
});

describe("workflows that wait to be started on GitHub", () => {
  const start = (pull: number): Start => ({ repository: "owner/site", pull, title: `Change ${pull}`, url: `https://github.com/owner/site/pull/${pull}`, since: NOW });
  const starts = (n: number) => Array.from({ length: n }, (_, i) => start(i + 1));

  test("nothing needs the person is only said when none of them waits either", () => {
    expect(quietHead({ starts: [], starts_unread: [] })).toBe("Nothing needs you");
    expect(quietHead({ starts: starts(1), starts_unread: [] })).toBe("Only workflows to start");
    expect(quietHead({ starts: starts(1), starts_unread: ["owner/site"] })).toBe("Only workflows to start");
    // What the host could not read may wait, so it never looks like nothing.
    expect(quietHead({ starts: [], starts_unread: ["owner/site"] })).toBe("Workflows may wait to start");
  });

  test("where some may wait that the host could not read is said, beside those it knows", () => {
    expect(startsUnreadLine({ starts: starts(1), starts_unread: [] })).toBeUndefined();
    expect(startsUnreadLine({ starts: [], starts_unread: ["owner/site"] })).toBe("Some may wait in owner/site. Fearlezz keeps checking.");
    expect(startsUnreadLine({ starts: starts(2), starts_unread: ["owner/site"] })).toBe("More may wait in owner/site. Fearlezz keeps checking.");
    expect(startsUnreadLine({ starts: [], starts_unread: ["owner/site", "owner/docs"] })).toBe("Some may wait in 2 repositories. Fearlezz keeps checking.");
  });

  test("a few show as links, the rest one step away, none left out", () => {
    const pulls = (all: readonly Start[]) => all.map((s) => s.pull);
    const shown = (n: number, all: boolean) => {
      const { shown, more } = startsShown(starts(n), all);
      return [pulls(shown), more];
    };
    expect(shown(0, false)).toEqual([[], 0]);
    expect(shown(5, false)).toEqual([[1, 2, 3, 4, 5], 0]);
    expect(shown(7, false)).toEqual([[1, 2, 3, 4, 5], 2]);
    // Opened, they are one list, so a link never moves to another when one before it leaves.
    expect(shown(7, true)).toEqual([[1, 2, 3, 4, 5, 6, 7], 2]);
  });
});
