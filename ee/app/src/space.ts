// What the person's space on the host says (`ee/host/src/space.rs`), kept up to date from the
// board's live connection: their agent sessions, what waits for them, the sessions marked full
// send and their efforts; and how sessions group by what they ask of the person.

import type { Agent, Inbox, Need, Session, SessionKey, Tree, Wait } from "./track";

/** A session as the board shows it: the session, and the path of the work it is on when the host
 * holds one and the person may read it. */
export type Shown = Session & { work?: string | null };

/** What the person's space says now: when the host read it (milliseconds since the epoch), its
 * sessions, newest activity first; the waits open now, oldest first; the sessions marked full
 * send; when the person last answered an ask; and the efforts' tree once it was read. */
export type Board = {
  now: number;
  sessions: Shown[];
  waits: Wait[];
  /** Waits that closed while the page was open, newest last, so a page can say who answered. */
  closed: Wait[];
  marks: SessionKey[];
  answered: number | null;
  tree?: Tree | undefined;
};

/** What the board's live connection sends: the board first, with the inbox, the full send marks
 * and when the person last answered; then sessions, waits, the efforts' tree and the marks as
 * they change. */
export type BoardMessage =
  | { kind: "board"; now: number; sessions: Shown[]; inbox?: Inbox; full_send?: SessionKey[]; answered?: number | null }
  | { kind: "sessions"; now: number; sessions: Shown[] }
  | { kind: "waits"; now: number; waits: Wait[] }
  | { kind: "efforts"; tree: Tree }
  | { kind: "full_send"; full_send: SessionKey[] };

/** One session's key, as the page tells sessions apart. */
export const keyOf = (s: Pick<Session, "key">): string => `${s.key.agent}/${s.key.id}`;

/** A session key as the page tells sessions apart. */
export const keyString = (k: SessionKey): string => `${k.agent}/${k.id}`;

/** Newest activity first; a tie by key, so the order holds still. */
const newest = (a: Shown, b: Shown) => b.last - a.last || keyOf(a).localeCompare(keyOf(b));

/** How many closed waits the board keeps to say who answered them. */
const CLOSED_KEPT = 50;

/** Oldest first; a tie by id. */
const oldest = (a: Wait, b: Wait) => a.since - b.since || a.id - b.id;

/** The board as its live connection builds it: the board replaces what the page held; a changed
 * session replaces its row or joins the board; a wait that opened joins the waits and one that
 * closed leaves them (and says when the person answered); the tree and the marks replace theirs.
 * The tree, read once over HTTP (`withTree`), is kept across a fresh board. */
export class BoardFeed {
  private board: Board | undefined;
  private tree: Tree | undefined;

  take(message: BoardMessage): Board | undefined {
    if (message.kind === "board") {
      this.board = {
        now: message.now,
        sessions: [...message.sessions].sort(newest),
        waits: (message.inbox?.groups ?? []).flatMap((g) => g.waits).sort(oldest),
        closed: this.board?.closed ?? [],
        marks: message.full_send ?? [],
        answered: message.answered ?? null,
        tree: this.tree,
      };
      return this.board;
    }
    if (message.kind === "efforts") {
      this.tree = message.tree;
      if (this.board) this.board = { ...this.board, tree: message.tree };
      return this.board;
    }
    if (!this.board) return undefined;
    if (message.kind === "sessions") {
      const changed = new Map(message.sessions.map((s) => [keyOf(s), s]));
      const kept = this.board.sessions.filter((s) => !changed.has(keyOf(s)));
      this.board = { ...this.board, now: message.now, sessions: [...kept, ...changed.values()].sort(newest) };
    } else if (message.kind === "waits") {
      const changed = new Map(message.waits.map((w) => [w.id, w]));
      const kept = this.board.waits.filter((w) => !changed.has(w.id));
      const open = message.waits.filter((w) => !w.closed);
      const answered = message.waits.flatMap((w) => (w.closed?.how === "answered" ? [w.closed.at] : []));
      this.board = {
        ...this.board,
        now: message.now,
        waits: [...kept, ...open].sort(oldest),
        closed: [...this.board.closed.filter((w) => !changed.has(w.id)), ...message.waits.filter((w) => !!w.closed)].slice(-CLOSED_KEPT),
        answered: Math.max(this.board.answered ?? 0, ...answered) || null,
      };
    } else if (message.kind === "full_send") {
      this.board = { ...this.board, marks: message.full_send };
    }
    return this.board;
  }

  /** Takes the tree read over HTTP, unless the live connection already sent a newer one. */
  withTree(tree: Tree): Board | undefined {
    if (!this.tree || this.tree.now < tree.now) {
      this.tree = tree;
      if (this.board) this.board = { ...this.board, tree };
    }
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
