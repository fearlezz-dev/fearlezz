// The board's tree apart from the DOM: the efforts with their parts and sessions as rows the
// page shows (a folded effort hides what is under it), the sessions no effort holds at the end,
// how each row stands as a mark, and what an effort's row says in a few words.

import type { MarkLevel, MarkTone } from "./parts/Mark";
import { KIND_WORDS } from "./needs";
import { type Shown, keyOf, keyString } from "./space";
import type { Done, Effort, Link, LinkKind, Rolled, Row, Session, SessionKey, Tree, Wait } from "./track";

/** A row of the board: an effort, a session under one (or under none), or the heading of the
 * sessions no effort holds. `depth` is how far it is indented. */
export type TreeRow =
  | { kind: "effort"; key: string; depth: number; row: Row; folded: boolean; hasMore: boolean }
  | { kind: "session"; key: string; depth: number; session: Shown; effort?: number }
  | { kind: "loose"; key: string; depth: 0; count: number; folded: boolean };

/** The key of an effort's row, which folding remembers. */
export const effortKey = (id: number) => `e${id}`;

/** The board's rows, top down: each effort, then (unless folded) its sessions and its parts; then
 * the sessions no effort holds, under their own heading. A session is shown as the board has it
 * now when it does, else as the tree read it. */
export function treeRows(tree: Tree | undefined, sessions: readonly Shown[], folded: ReadonlySet<string>): TreeRow[] {
  const now = new Map(sessions.map((s) => [keyOf(s), s]));
  const held = new Set<string>();
  const out: TreeRow[] = [];
  const visit = (row: Row, depth: number) => {
    const key = effortKey(row.effort.id);
    const shut = folded.has(key);
    out.push({ kind: "effort", key, depth, row, folded: shut, hasMore: row.sessions.length + row.parts.length > 0 });
    for (const m of row.sessions) held.add(keyOf(m.session));
    if (shut) {
      for (const part of row.parts) mark(part);
      return;
    }
    for (const m of row.sessions) {
      const s = now.get(keyOf(m.session)) ?? (m.session as Shown);
      out.push({ kind: "session", key: `s${row.effort.id}:${keyOf(s)}`, depth: depth + 1, session: s, effort: row.effort.id });
    }
    for (const part of row.parts) visit(part, depth + 1);
  };
  // A folded effort's sessions are still held by it.
  const mark = (row: Row) => {
    for (const m of row.sessions) held.add(keyOf(m.session));
    for (const part of row.parts) mark(part);
  };
  for (const row of tree?.efforts ?? []) visit(row, 0);
  const loose = sessions.filter((s) => !held.has(keyOf(s)));
  if (loose.length > 0) {
    const shut = folded.has("loose");
    out.push({ kind: "loose", key: "loose", depth: 0, count: loose.length, folded: shut });
    if (!shut) for (const s of loose) out.push({ kind: "session", key: `s:${keyOf(s)}`, depth: 1, session: s });
  }
  return out;
}

/** A mark: its words, how loud and in which tone. */
export type Marked = { words: string; level: MarkLevel; tone?: MarkTone };

const DONE: Record<Done, string> = { landed: "landed", proven: "proven", released: "released", by_hand: "done" };

/** How an effort stands, as its row's mark: what needs the person in pen, done in the ok fill,
 * the rest as quiet ticks. */
export function effortMark(row: Row): Marked {
  switch (row.standing) {
    case "needs_you":
      return { words: "needs you", level: "normal" };
    case "working":
      return { words: "working", level: "quiet" };
    case "quiet":
    case "idle":
      return { words: "idle", level: "quiet" };
    case "ended":
      return { words: DONE[row.effort.done], level: "strong", tone: "ok" };
  }
}

/** How a session stands, as its row's mark: what its oldest open ask is for, in pen, when it
 * needs the person; else working, idle or ended as quiet ticks. */
export function sessionMark(s: Session, waits: readonly Wait[]): Marked {
  if (s.standing === "needs_you") {
    // Its own asks, and those of the work on its repository and branch.
    const wait = waits.find((w) =>
      w.by === "session" ? keyString(w.session) === keyOf(s) : w.work.repository === s.place.repository && w.work.branch === s.place.branch,
    );
    const words = wait ? KIND_WORDS[wait.kind].toLowerCase() : s.why === "permission" ? "permission" : s.why === "input" ? "answer" : "your turn";
    return { words, level: "normal" };
  }
  if (s.standing === "working") return { words: "working", level: "quiet" };
  if (s.standing === "quiet") return { words: "idle", level: "quiet" };
  return { words: "ended", level: "quiet" };
}

/** Everything an effort holds, itself and its parts down. */
function under(row: Row): Row[] {
  return [row, ...row.parts.flatMap(under)];
}

/** What an effort's row says: how its parts stand, or its sessions when it has no parts. */
export function effortWord(row: Row): string {
  if (row.standing === "ended") return "ended";
  const items: Rolled[] = row.parts.length ? row.parts.map((p) => p.standing) : row.sessions.map((m) => rolledOf(m.session));
  const noun = row.parts.length ? ["part", "parts"] : ["agent", "agents"];
  const count = (n: number, what: string) => `${n} ${n === 1 ? noun[0] : noun[1]} ${what}`;
  const working = items.filter((s) => s === "working").length;
  const needs = items.filter((s) => s === "needs_you").length;
  const idle = items.filter((s) => s === "quiet" || s === "idle").length;
  const said = [working && count(working, "working"), needs && (needs === 1 ? count(needs, "needs you") : count(needs, "need you")), idle && count(idle, "idle")].filter(Boolean);
  if (said.length) return said.join(", ");
  return items.length ? `${items.length} ${items.length === 1 ? noun[0] : noun[1]} ended` : "nothing attached yet";
}

const rolledOf = (s: Session): Rolled => (s.standing === "needs_you" ? "needs_you" : s.standing);

/** Every effort in `tree`, by id. */
export function efforts(tree: Tree | undefined): Map<number, Row> {
  return new Map((tree?.efforts ?? []).flatMap(under).map((r) => [r.effort.id, r]));
}

/** Every effort in `tree` by id, for naming the efforts a link leads to. */
export const titlesOf = (tree: Tree | undefined): Map<number, Effort> => new Map([...efforts(tree)].map(([id, r]) => [id, r.effort]));

/** How a link reads from the effort it is from. */
export const LINK_WORDS: Record<LinkKind, string> = {
  part_of: "part of",
  came_from: "came from",
  replaces: "replaces",
  waits_on: "waits on",
  stacked_on: "stacked on",
  caused_by: "caused by",
  shares_ground_with: "shares ground with",
  refers_to: "refers to",
};

/** The links from effort `id` as small lines (`came from u7`), its part of left out since the
 * tree already shows it; each names the effort it links to by title. */
export function linkLines(id: number, links: readonly Link[], titles: ReadonlyMap<number, Effort>): string[] {
  return links.filter((l) => l.from === id && l.link !== "part_of").map((l) => `${LINK_WORDS[l.link]} ${titles.get(l.to)?.title ?? "an effort"}`);
}

/** What one session's status request answered, as the row under it shows it. */
export type StatusShown =
  | { kind: "asked"; at: number }
  | { kind: "reported"; words: string; at: number }
  | { kind: "idle"; last?: string | null | undefined }
  | { kind: "ended"; last?: string | null | undefined }
  | { kind: "failed"; why: string };

/** What a status request shows now: once asked, the session's own report after the moment it
 * was asked takes its place. */
export function statusNow(shown: StatusShown, s: Session | undefined): StatusShown {
  if (shown.kind === "asked" && s?.word && s.word.at >= shown.at) return { kind: "reported", words: s.word.words, at: s.word.at };
  return shown;
}

/** The session key of a board row, if it is a session's. */
export const sessionKeyOf = (row: TreeRow | undefined): SessionKey | undefined => (row?.kind === "session" ? row.session.key : undefined);
