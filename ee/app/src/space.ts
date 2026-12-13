// What the board page knows: a person's agent sessions as their space on the host derives them
// (`ee/host/src/space.rs`), kept up to date from its live connection, and how the page groups
// them: what needs the person, what works, what went quiet, and what ended today.

import type { Agent, Need, Session } from "./track";

/** A session as the board shows it: the session, and the path of the work it is on when the host
 * holds one and the person may read it. */
export type Shown = Session & { work?: string | null };

/** The board: when the host read it (milliseconds since the epoch), and its sessions, newest
 * activity first. */
export type Board = { now: number; sessions: Shown[] };

/** What the board's live connection sends: the board first, then sessions as they change; and
 * waits and efforts as they change, which the board does not show yet. */
export type BoardMessage =
  | (({ kind: "board" } | { kind: "sessions" }) & Board)
  | { kind: "waits" }
  | { kind: "efforts" };

/** One session's key, as the page tells sessions apart. */
export const keyOf = (s: Pick<Session, "key">): string => `${s.key.agent}/${s.key.id}`;

/** Newest activity first; a tie by key, so the order holds still. */
const newest = (a: Shown, b: Shown) => b.last - a.last || keyOf(a).localeCompare(keyOf(b));

/** The board as its live connection builds it: the board replaces what the page held, a
 * changed session replaces its row or joins the board, and anything else leaves it as it is. */
export class BoardFeed {
  private board: Board | undefined;

  take(message: BoardMessage): Board | undefined {
    if (message.kind === "board") {
      this.board = { now: message.now, sessions: [...message.sessions].sort(newest) };
      return this.board;
    }
    if (!this.board) return undefined;
    if (message.kind !== "sessions") return this.board;
    const changed = new Map(message.sessions.map((s) => [keyOf(s), s]));
    const kept = this.board.sessions.filter((s) => !changed.has(keyOf(s)));
    this.board = { now: message.now, sessions: [...kept, ...changed.values()].sort(newest) };
    return this.board;
  }
}

/** The groups of the board, in the order the page shows them. */
export type GroupKind = "needs" | "working" | "quiet" | "ended";

export type SessionGroup = { kind: GroupKind; sessions: Shown[] };

/** How long a session that went quiet stays on the board, in milliseconds, as the host keeps it:
 * an open board leaves it out on its own clock. */
const QUIET_SHOWN = 7 * 24 * 60 * 60 * 1000;

/** The board's sessions in their groups at `now`, empty ones left out: those that need the
 * person, longest waiting first; those at work and those gone quiet (for at most a week), newest
 * activity first; and those that ended since `today` (the page's midnight), most recent first.
 * Times are milliseconds since the epoch. */
export function grouped(sessions: readonly Shown[], today: number, now: number): SessionGroup[] {
  const of = (kind: GroupKind) => sessions.filter((s) => groupOf(s, today, now) === kind);
  const groups: SessionGroup[] = [
    { kind: "needs", sessions: of("needs").sort((a, b) => a.since - b.since || newest(a, b)) },
    { kind: "working", sessions: of("working").sort(newest) },
    { kind: "quiet", sessions: of("quiet").sort(newest) },
    { kind: "ended", sessions: of("ended").sort((a, b) => b.since - a.since || newest(a, b)) },
  ];
  return groups.filter((g) => g.sessions.length > 0);
}

/** The group a session is in; none for one that ended before `today` or went quiet over a week
 * before `now`. */
function groupOf(s: Shown, today: number, now: number): GroupKind | undefined {
  switch (s.standing) {
    case "needs_you":
      return "needs";
    case "working":
      return "working";
    case "quiet":
      return s.since > now - QUIET_SHOWN ? "quiet" : undefined;
    case "ended":
      return s.since >= today ? "ended" : undefined;
  }
}

/** The start of the local day `now` (milliseconds) is in. */
export function startOfDay(now: number): number {
  const day = new Date(now);
  day.setHours(0, 0, 0, 0);
  return day.getTime();
}

/** How many sessions need the person, as the page's headline says it. */
export function needsLine(n: number): string {
  if (n === 0) return "Nothing needs you";
  return n === 1 ? "1 agent needs you" : `${n} agents need you`;
}

const AGENTS: Record<Agent, string> = {
  claude_code: "Claude Code",
  codex: "Codex",
  antigravity: "Antigravity",
  cursor: "Cursor",
  other: "Agent",
};

/** The agent tool's name. */
export const agentName = (agent: Agent): string => AGENTS[agent];

const NEEDS: Record<Need, string> = {
  permission: "Asks permission",
  input: "Asks you",
  turn: "Your turn",
};

/** Where a session stands, in a few words. */
export function standingWord(s: Session): string {
  switch (s.standing) {
    case "needs_you":
      return NEEDS[s.why];
    case "working":
      return "Working";
    case "quiet":
      return "Quiet";
    case "ended":
      return "Ended";
  }
}

/** The session that started `s`, when the board shows it. */
export function parentOf(s: Session, sessions: readonly Shown[]): Shown | undefined {
  const parent = s.parent;
  if (!parent) return undefined;
  return sessions.find((p) => p.key.agent === parent.agent && p.key.id === parent.id);
}
