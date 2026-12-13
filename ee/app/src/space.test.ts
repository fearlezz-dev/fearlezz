import { describe, expect, test } from "bun:test";
import { placeOf } from "./place";
import { BoardFeed, grouped, needsLine, parentOf, type Shown, standingWord, startOfDay } from "./space";

const NOW = 1_795_000_000_000;
const MIN = 60_000;

const session = (id: string, more: Partial<Shown> & Pick<Shown, "standing">): Shown =>
  ({
    key: { agent: "claude_code", id },
    place: { repository: "owner/repo", branch: id },
    started: NOW - 60 * MIN,
    last: NOW - MIN,
    since: NOW - MIN,
    turns: 1,
    ...more,
  }) as Shown;

describe("the board", () => {
  test("sessions group by what they ask of the person, the longest waiting first", () => {
    const today = startOfDay(NOW);
    const sessions = [
      session("work", { standing: "working", last: NOW - 2 * MIN }),
      session("turn-new", { standing: "needs_you", why: "turn", since: NOW - 3 * MIN, last: NOW - 3 * MIN }),
      session("asks-old", { standing: "needs_you", why: "permission", since: NOW - 30 * MIN, last: NOW - 30 * MIN }),
      session("quiet", { standing: "quiet", last: NOW - 90 * MIN, since: NOW - 60 * MIN }),
      session("ended-now", { standing: "ended", since: NOW - MIN, last: NOW - MIN }),
      session("ended-before", { standing: "ended", since: today - MIN, last: today - MIN }),
      session("work-newer", { standing: "working", last: NOW - MIN }),
    ];
    const groups = grouped(sessions, today, NOW);
    expect(groups.map((g) => [g.kind, g.sessions.map((s) => s.key.id)])).toEqual([
      ["needs", ["asks-old", "turn-new"]],
      ["working", ["work-newer", "work"]],
      ["quiet", ["quiet"]],
      ["ended", ["ended-now"]],
    ]);
  });

  test("an empty group is left out", () => {
    expect(grouped([session("w", { standing: "working" })], startOfDay(NOW), NOW).map((g) => g.kind)).toEqual(["working"]);
    expect(grouped([], startOfDay(NOW), NOW)).toEqual([]);
  });

  test("a session quiet for over a week leaves an open board", () => {
    const week = 7 * 24 * 60 * MIN;
    const sessions = [session("old", { standing: "quiet", since: NOW - week - MIN }), session("recent", { standing: "quiet", since: NOW - week + MIN })];
    expect(grouped(sessions, startOfDay(NOW), NOW).flatMap((g) => g.sessions.map((s) => s.key.id))).toEqual(["recent"]);
  });

  test("the live connection's board replaces the page's, and a changed session replaces its row", () => {
    const feed = new BoardFeed();
    expect(feed.take({ kind: "sessions", now: NOW, sessions: [session("early", { standing: "working" })] })).toBeUndefined();
    const board = feed.take({
      kind: "board",
      now: NOW,
      sessions: [session("a", { standing: "working", last: NOW - 5 * MIN }), session("b", { standing: "working", last: NOW - 2 * MIN })],
    });
    expect(board?.sessions.map((s) => s.key.id)).toEqual(["b", "a"]);
    const next = feed.take({
      kind: "sessions",
      now: NOW + MIN,
      sessions: [session("a", { standing: "needs_you", why: "input", last: NOW }), session("c", { standing: "working", last: NOW - 10 * MIN })],
    });
    expect(next?.now).toBe(NOW + MIN);
    expect(next?.sessions.map((s) => [s.key.id, s.standing])).toEqual([
      ["a", "needs_you"],
      ["b", "working"],
      ["c", "working"],
    ]);
  });

  test("waits and efforts on the live connection leave the board as it is", () => {
    const feed = new BoardFeed();
    const board = feed.take({ kind: "board", now: NOW, sessions: [session("a", { standing: "working" })] });
    expect(feed.take({ kind: "waits" })).toBe(board);
    expect(feed.take({ kind: "efforts" })).toBe(board);
  });

  test("a session names what it needs in a few words", () => {
    expect(standingWord(session("p", { standing: "needs_you", why: "permission" }))).toBe("Asks permission");
    expect(standingWord(session("i", { standing: "needs_you", why: "input" }))).toBe("Asks you");
    expect(standingWord(session("t", { standing: "needs_you", why: "turn" }))).toBe("Your turn");
    expect(standingWord(session("q", { standing: "quiet" }))).toBe("Quiet");
    expect(needsLine(0)).toBe("Nothing needs you");
    expect(needsLine(1)).toBe("1 agent needs you");
    expect(needsLine(3)).toBe("3 agents need you");
  });

  test("a subagent finds the session that started it on the board", () => {
    const parent = session("lead", { standing: "working" });
    const child = session("helper", { standing: "working", parent: { agent: "claude_code", id: "lead" } });
    expect(parentOf(child, [parent, child])).toBe(parent);
    expect(parentOf(child, [child])).toBeUndefined();
    expect(parentOf(parent, [parent, child])).toBeUndefined();
  });

  test("the board has a page of its own", () => {
    expect(placeOf("/board")).toEqual({ kind: "board" });
  });
});
