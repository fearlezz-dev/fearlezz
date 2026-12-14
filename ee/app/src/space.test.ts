import { describe, expect, test } from "bun:test";
import { placeOf } from "./place";
import { BoardFeed, grouped, needsLine, parentOf, type Shown, standingWord, startOfDay } from "./space";
import type { Wait } from "./track";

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

const wait = (id: number, session: string, since: number): Wait => ({
  id,
  by: "session",
  session: { agent: "claude_code", id: session },
  n: id,
  kind: "question",
  ask: { words: `ask ${id}` },
  since,
  closes: "choice",
  version: 1,
});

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

  test("the board's first message brings the inbox, the marks and when the person last answered", () => {
    const feed = new BoardFeed();
    const board = feed.take({
      kind: "board",
      now: NOW,
      sessions: [session("a", { standing: "needs_you", why: "input" })],
      inbox: { now: NOW, groups: [{ kind: "permission", waits: [wait(2, "a", NOW - MIN)] }, { kind: "question", waits: [wait(1, "a", NOW - 5 * MIN)] }] },
      full_send: [{ agent: "claude_code", id: "a" }],
      answered: NOW - 3 * MIN,
    });
    expect(board?.waits.map((w) => w.id)).toEqual([1, 2]);
    expect(board?.marks).toEqual([{ agent: "claude_code", id: "a" }]);
    expect(board?.answered).toBe(NOW - 3 * MIN);
  });

  test("a wait that opens joins the waits, and one that closes leaves them and says when it was answered", () => {
    const feed = new BoardFeed();
    feed.take({ kind: "board", now: NOW, sessions: [], inbox: { now: NOW, groups: [{ kind: "question", waits: [wait(1, "a", NOW - 5 * MIN)] }] } });
    const opened = feed.take({ kind: "waits", now: NOW, waits: [wait(3, "b", NOW)] });
    expect(opened?.waits.map((w) => w.id)).toEqual([1, 3]);
    const closed = { ...wait(1, "a", NOW - 5 * MIN), closed: { how: "answered", where: "tool", at: NOW + MIN, answer: "yes", who: "person" } } as Wait;
    const after = feed.take({ kind: "waits", now: NOW + MIN, waits: [closed] });
    expect(after?.waits.map((w) => w.id)).toEqual([3]);
    expect(after?.closed.map((w) => w.id)).toEqual([1]);
    expect(after?.answered).toBe(NOW + MIN);
  });

  test("the tree read over HTTP is kept until the live connection sends a newer one, and marks replace theirs", () => {
    const feed = new BoardFeed();
    expect(feed.withTree({ now: NOW, efforts: [] })).toBeUndefined();
    const board = feed.take({ kind: "board", now: NOW, sessions: [] });
    expect(board?.tree).toEqual({ now: NOW, efforts: [] });
    expect(feed.take({ kind: "efforts", tree: { now: NOW + MIN, efforts: [] } })?.tree?.now).toBe(NOW + MIN);
    expect(feed.withTree({ now: NOW, efforts: [] })?.tree?.now).toBe(NOW + MIN);
    expect(feed.take({ kind: "full_send", full_send: [{ agent: "codex", id: "x" }] })?.marks).toEqual([{ agent: "codex", id: "x" }]);
  });

  test("a fresh board on a new connection keeps the tree and the asks seen closing", () => {
    const feed = new BoardFeed();
    feed.withTree({ now: NOW, efforts: [] });
    feed.take({ kind: "board", now: NOW, sessions: [], inbox: { now: NOW, groups: [{ kind: "question", waits: [wait(1, "a", NOW - 5 * MIN)] }] } });
    const closed = { ...wait(1, "a", NOW - 5 * MIN), closed: { how: "answered", where: "tool", at: NOW + MIN, answer: "yes", who: "person" } } as Wait;
    feed.take({ kind: "waits", now: NOW + MIN, waits: [closed] });
    const again = feed.take({ kind: "board", now: NOW + 2 * MIN, sessions: [] });
    expect(again?.tree).toEqual({ now: NOW, efforts: [] });
    expect(again?.closed.map((w) => w.id)).toEqual([1]);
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

  test("Recent has a page of its own, whatever window it asks for", () => {
    expect(placeOf("/recent")).toEqual({ kind: "recent" });
  });
});
