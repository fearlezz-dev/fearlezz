import { describe, expect, test } from "bun:test";
import { askPull, askWork, askerName, columns, conflictLine, from, githubPull, heading, nextAfter, overviewMeasure, quietLine, sessionFor, short, walk } from "./needs";
import type { Shown } from "./space";
import type { Tree, Wait, WaitKind } from "./track";

const NOW = 1_795_000_000_000;
const MIN = 60_000;

const wait = (id: number, kind: WaitKind, since: number, session = "s"): Wait => ({
  id,
  by: "session",
  session: { agent: "claude_code", id: session },
  n: id,
  kind,
  ask: { words: `ask ${id}` },
  since,
  closes: kind === "question" ? "choice" : "yes_no",
  version: 1,
});

const session = (id: string, more: Partial<Shown> = {}): Shown =>
  ({
    key: { agent: "claude_code", id },
    place: { repository: "owner/fearlezz", branch: "feat/x" },
    started: NOW - 60 * MIN,
    last: NOW - MIN,
    since: NOW - MIN,
    turns: 1,
    standing: "working",
    ...more,
  }) as Shown;

describe("the overview", () => {
  test("has a column per kind that has asks, in the overview's order, each oldest first", () => {
    const cols = columns([wait(1, "question", NOW - MIN), wait(2, "merge", NOW - 2 * MIN), wait(3, "question", NOW - 9 * MIN), wait(4, "full_send", NOW)]);
    expect(cols.map((c) => [c.kind, c.waits.map((w) => w.id)])).toEqual([
      ["merge", [2]],
      ["question", [3, 1]],
      ["full_send", [4]],
    ]);
    expect(walk(cols).map((w) => w.id)).toEqual([2, 3, 1, 4]);
  });

  test("a kind it does not know yet still gets a column, after the known ones", () => {
    const cols = columns([wait(1, "review" as WaitKind, NOW), wait(2, "merge", NOW)]);
    expect(cols.map((c) => c.kind as string)).toEqual(["merge", "review"]);
  });

  test("says how long the oldest waits and from how many agents in how many efforts", () => {
    const tree: Tree = {
      now: NOW,
      efforts: [
        {
          effort: { id: 1, title: "Host redesign", done: "landed", made: NOW, by: "person" },
          standing: "needs_you",
          sessions: [{ session: session("a"), by: "told" }],
          parts: [],
        },
      ],
    };
    const waits = [wait(1, "question", NOW - 2 * 60 * MIN, "a"), wait(2, "merge", NOW - MIN, "b")];
    expect(overviewMeasure(waits, { tree, sessions: [] }, NOW)).toBe("oldest waits 2h · from 2 agents in 1 effort");
  });

  test("with nothing open says what is running and when the last ask was answered", () => {
    const sessions = [session("a"), session("b"), session("c", { standing: "quiet" } as Partial<Shown>)];
    expect(quietLine({ sessions, answered: NOW - 12 * MIN, tree: undefined }, NOW)).toBe("2 agents are working. The last ask was answered 12m ago.");
    expect(quietLine({ sessions: [], answered: null, tree: undefined }, NOW)).toBe("No agent is at work.");
  });

  test("durations are written short, without a space", () => {
    expect([short(20_000), short(25 * MIN), short(2 * 60 * MIN), short(3 * 24 * 60 * MIN)]).toEqual(["20s", "25m", "2h", "3d"]);
  });

  test("a card says where an ask comes from, its agent and how long it waits", () => {
    expect(from(wait(1, "merge", NOW - 14 * MIN), session("s"), NOW)).toBe("fearlezz · Claude Code · 14m");
  });
});

describe("the focus", () => {
  const order = [wait(1, "merge", NOW), wait(2, "question", NOW), wait(3, "question", NOW)];

  test("moves to the next ask, round to the start, skipping what was put off", () => {
    expect(nextAfter(order, 1, new Set())?.id).toBe(2);
    expect(nextAfter(order, 3, new Set())?.id).toBe(1);
    expect(nextAfter(order, 1, new Set([2]))?.id).toBe(3);
  });

  test("after the last ask goes back to the overview", () => {
    expect(nextAfter([order[0]!], 1, new Set())).toBeUndefined();
    expect(nextAfter(order, 1, new Set([2, 3]))).toBeUndefined();
  });

  test("a request for full send names its session", () => {
    expect(heading(wait(1, "full_send", NOW), session("s", { title: "Release 0.10" }))).toBe("Allow full send for Release 0.10?");
    expect(heading(wait(1, "merge", NOW), undefined)).toBe("ask 1");
  });

  test("an answer someone gave first says who and where", () => {
    const answered = (where: "tool" | "host", who: "person" | "full_send") =>
      ({ ...wait(1, "question", NOW), closed: { how: "answered", where, at: NOW, answer: "yes", ...(who === "full_send" ? { who, rule: "allow" } : { who }) } }) as Wait;
    expect(conflictLine(answered("tool", "person"), "Tag now?")).toBe("“Tag now?” was answered first, by you in Claude Code, so yours was not sent.");
    expect(conflictLine(answered("host", "person"), "Tag now?")).toBe("“Tag now?” was answered first, by you on the host, in another tab or window, so yours was not sent.");
    expect(conflictLine(answered("host", "full_send"), "Tag now?")).toBe("“Tag now?” was answered first by full send, so yours was not sent.");
    expect(conflictLine({ ...wait(1, "question", NOW), closed: { how: "moved_on", at: NOW } }, "Tag now?")).toBe("“Tag now?” closed before your answer: the agent moved on in Claude Code.");
    expect(conflictLine(wait(1, "question", NOW), "Tag now?")).toBe("“Tag now?” changed while you looked; here it is as it is now.");
  });

  test("a work's ask finds the agent on its branch, its pull request and its page", () => {
    const ask = {
      id: 9,
      by: "work",
      work: { work: "w1", repository: "owner/fearlezz", branch: "feat/x", pull: 137, title: "Settings", head: "a".repeat(40), path: "/owner/fearlezz/pull/137" },
      kind: "merge",
      ask: { words: "Merge “Settings”" },
      since: NOW - 14 * MIN,
      closes: "yes_no",
      version: 1,
    } as Wait;
    const on = session("s");
    expect(sessionFor({ sessions: [session("t", { place: { repository: "owner/fearlezz", branch: "main" } }), on] }, ask)).toBe(on);
    expect(sessionFor({ sessions: [] }, ask)).toBeUndefined();
    expect(askPull(ask, undefined)).toBe("https://github.com/owner/fearlezz/pull/137");
    expect(askWork(ask, undefined)).toBe("/owner/fearlezz/pull/137");
    // With no agent on its branch, the pull request names it.
    expect(askerName(ask, undefined)).toBe("Settings");
    expect(from(ask, undefined, NOW)).toBe("fearlezz · pull 137 · 14m");
    expect(conflictLine({ ...ask, closed: { how: "settled", at: NOW } }, "Merge?")).toBe("“Merge?” closed before your answer: its work no longer asks it.");
  });

  test("a work with a pull request leads to it on GitHub", () => {
    expect(githubPull(session("s", { work: "/owner/fearlezz/pull/137" }))).toBe("https://github.com/owner/fearlezz/pull/137");
    expect(githubPull(session("s", { work: "/owner/fearlezz/work/feat/x" }))).toBeUndefined();
  });
});
