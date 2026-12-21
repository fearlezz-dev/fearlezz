import { describe, expect, test } from "bun:test";
import type { Shown } from "./space";
import type { Row, Tree, Wait } from "./track";
import { effortMark, effortWord, linkLines, sessionMark, statusNow, titlesOf, treeRows } from "./tree";

const NOW = 1_795_000_000_000;
const MIN = 60_000;

const session = (id: string, more: Partial<Shown> = {}): Shown =>
  ({
    key: { agent: "claude_code", id },
    place: { repository: "owner/fearlezz", branch: id },
    started: NOW - 60 * MIN,
    last: NOW - MIN,
    since: NOW - MIN,
    turns: 1,
    standing: "working",
    ...more,
  }) as Shown;

const row = (id: number, title: string, standing: Row["standing"], sessions: Shown[], parts: Row[] = []): Row => ({
  effort: { id, title, done: "landed", made: NOW, by: "person" },
  standing,
  sessions: sessions.map((session) => ({ session, by: "told" })),
  parts,
});

const TREE: Tree = {
  now: NOW,
  efforts: [row(1, "Host redesign", "needs_you", [], [row(2, "UX overhaul", "needs_you", [session("a"), session("b", { standing: "needs_you", why: "input" } as Partial<Shown>)]), row(3, "Waits", "working", [session("c")])])],
};

describe("the board's tree", () => {
  test("efforts nest, each followed by its sessions and then its parts, and sessions no effort holds come last", () => {
    const rows = treeRows(TREE, [session("a"), session("loose")], new Set());
    expect(rows.map((r) => [r.kind, r.key, r.depth])).toEqual([
      ["effort", "e1", 0],
      ["effort", "e2", 1],
      ["session", "s2:claude_code/a", 2],
      ["session", "s2:claude_code/b", 2],
      ["effort", "e3", 1],
      ["session", "s3:claude_code/c", 2],
      ["loose", "loose", 0],
      ["session", "s:claude_code/loose", 1],
    ]);
  });

  test("a folded effort hides what is under it, and its sessions stay out of the loose ones", () => {
    const rows = treeRows(TREE, [session("a"), session("c")], new Set(["e1"]));
    expect(rows.map((r) => r.key)).toEqual(["e1"]);
  });

  test("a session shows as the board has it now", () => {
    const rows = treeRows(TREE, [session("a", { standing: "ended" } as Partial<Shown>)], new Set());
    const a = rows.find((r) => r.key === "s2:claude_code/a");
    expect(a?.kind === "session" && a.session.standing).toBe("ended");
  });

  test("an effort's row says how its parts stand, and marks what needs you in pen and what is done in the ok fill", () => {
    const top = TREE.efforts[0]!;
    expect(effortWord(top)).toBe("1 part working, 1 part needs you");
    expect(effortWord(top.parts[0]!)).toBe("1 agent working, 1 agent needs you");
    expect(effortMark(top)).toEqual({ words: "needs you", level: "normal" });
    expect(effortMark({ ...top, standing: "ended" })).toEqual({ words: "landed", level: "strong", tone: "ok" });
    expect(effortMark({ ...top, standing: "working" })).toEqual({ words: "working", level: "quiet" });
  });

  test("a session that needs you is marked with what its oldest ask is for", () => {
    const b = session("b", { standing: "needs_you", why: "input" } as Partial<Shown>);
    const merge = { id: 1, by: "session", session: b.key, n: 1, kind: "merge", ask: { words: "Merge?" }, since: NOW, closes: "yes_no", version: 1 } as Wait;
    expect(sessionMark(b, [merge])).toEqual({ words: "merge", level: "normal" });
    // A work's ask marks the session on its repository and branch.
    const work = { repository: b.place.repository!, branch: b.place.branch!, work: "w1", pull: 1, title: "x", head: "a", path: "/p" };
    const look = { id: 2, by: "work", work, kind: "look", ask: { words: "Look?" }, since: NOW, closes: "yes_no", version: 1 } as Wait;
    expect(sessionMark(b, [look])).toEqual({ words: "look", level: "normal" });
    expect(sessionMark(b, [])).toEqual({ words: "answer", level: "normal" });
    expect(sessionMark(session("q", { standing: "quiet" } as Partial<Shown>), [])).toEqual({ words: "idle", level: "quiet" });
  });

  test("links read from the effort they are from, by the title they lead to", () => {
    const links = [
      { from: 2, link: "came_from" as const, to: 3, by: "told" as const, at: NOW },
      { from: 2, link: "part_of" as const, to: 1, by: "told" as const, at: NOW },
      { from: 3, link: "waits_on" as const, to: 2, by: "told" as const, at: NOW },
    ];
    expect(linkLines(2, links, titlesOf(TREE))).toEqual(["came from Waits"]);
  });

  test("a status asked shows the session's report once it comes after the asking", () => {
    const asked = { kind: "asked" as const, at: NOW };
    expect(statusNow(asked, session("a", { word: { session: { agent: "claude_code", id: "a" }, at: NOW - MIN, words: "old" } }))).toEqual(asked);
    expect(statusNow(asked, session("a", { word: { session: { agent: "claude_code", id: "a" }, at: NOW + MIN, words: "Look check next." } }))).toEqual({
      kind: "reported",
      words: "Look check next.",
      at: NOW + MIN,
    });
  });
});
