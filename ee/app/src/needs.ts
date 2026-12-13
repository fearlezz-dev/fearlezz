// What the needs you screens know, apart from the DOM: the asks open now in one column per kind,
// the order focus walks them in, what each says on a card and as a heading, how an answer is
// sent (once, under one key, naming the version it answers), and what a refused answer says.

import { type Said, post } from "./api";
import { type Board, type Shown, agentName, keyString } from "./space";
import type { Answer, Closed, Effort, Row, SessionKey, Tree, Wait, WaitKind } from "./track";

/** The columns, in the order the overview shows them; keys 1 to 7 jump to them. */
export const KINDS: WaitKind[] = ["merge", "look", "accept", "question", "by_hand", "permission", "full_send"];

/** What each kind is called on its column and its mark. */
export const KIND_WORDS: Record<WaitKind, string> = {
  merge: "Merge",
  look: "Look",
  accept: "Accept",
  question: "Answer",
  by_hand: "By hand",
  permission: "Permission",
  full_send: "Full send",
};

/** One column: its kind and its asks, oldest first. */
export type Column = { kind: WaitKind; waits: Wait[] };

/** The columns that hold an ask, in `KINDS` order, each oldest first. A kind the page does not
 * know yet (a newer host) gets a column of its own after the known ones. */
export function columns(waits: readonly Wait[]): Column[] {
  const kinds = [...KINDS, ...new Set(waits.map((w) => w.kind).filter((k) => !KINDS.includes(k)))];
  return kinds
    .map((kind) => ({ kind, waits: waits.filter((w) => w.kind === kind).sort((a, b) => a.since - b.since || a.id - b.id) }))
    .filter((c) => c.waits.length > 0);
}

/** The order focus walks the asks in: column by column, each oldest first. */
export const walk = (cols: readonly Column[]): Wait[] => cols.flatMap((c) => c.waits);

/** The ask focus moves to after `id`: the next in `order` that is still open and was not put off
 * for later, going round to the start; none once every ask is done or put off. */
export function nextAfter(order: readonly Wait[], id: number, later: ReadonlySet<number>): Wait | undefined {
  const at = order.findIndex((w) => w.id === id);
  const turned = [...order.slice(at + 1), ...order.slice(0, Math.max(0, at))];
  return turned.find((w) => w.id !== id && !later.has(w.id));
}

/** The session a wait is of, when the board shows it. */
export const sessionOf = (board: Pick<Board, "sessions">, key: SessionKey): Shown | undefined =>
  board.sessions.find((s) => s.key.agent === key.agent && s.key.id === key.id);

/** The session that asked, when a session asked; a work's ask has none. */
export const askedBy = (w: Wait): SessionKey | undefined => (w.by === "session" ? w.session : undefined);

/** The session behind an ask, when the board shows it: the one that asked, or for a work's ask
 * the newest that works on its repository and branch. */
export function sessionFor(board: Pick<Board, "sessions">, w: Wait): Shown | undefined {
  if (w.by === "session") return sessionOf(board, w.session);
  return board.sessions.find((s) => s.place.repository === w.work.repository && s.place.branch === w.work.branch);
}

/** Who an ask is from, to count and group asks by: its session, else its work. */
export const askerKey = (w: Wait, s: Shown | undefined): string => (s ? keyString(s.key) : w.by === "session" ? keyString(w.session) : `work ${w.work.work}`);

/** What the asker of a wait is called: its session's name, else the pull request's title. */
export function askerName(w: Wait, s: Shown | undefined): string {
  if (s) return sessionName(s, s.key);
  return w.by === "session" ? sessionName(undefined, w.session) : w.work.title;
}

/** The tool an ask came through: the session's agent tool, else the work's pull request. */
export const askerTool = (w: Wait, s: Shown | undefined): string =>
  s ? agentName(s.key.agent) : w.by === "session" ? agentName(w.session.agent) : `pull ${w.work.pull}`;

/** What a session is called: its chat's title, else its repository's name, else its folder,
 * else its agent tool. */
export function sessionName(s: Shown | undefined, key: SessionKey): string {
  if (s?.title) return s.title;
  const repository = s?.place.repository;
  if (repository) return repository.slice(repository.indexOf("/") + 1);
  return s?.place.folder ?? agentName(key.agent);
}

/** Whether a session is marked full send. */
export const isFullSend = (marks: readonly SessionKey[], key: SessionKey): boolean => marks.some((m) => keyString(m) === keyString(key));

/** The heading of an ask: what it asks, in its tool's words; a request for full send names the
 * session it is for. */
export function heading(w: Wait, s: Shown | undefined): string {
  if (w.kind === "full_send") return `Allow full send for ${askerName(w, s)}?`;
  return w.ask.words;
}

/** A short time, as the drawing writes durations: `20s`, `25m`, `2h`, `3d`. */
export function short(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h`;
  return `${Math.floor(s / 86400)}d`;
}

/** Where a card says an ask comes from: the repository's name or the folder, the agent tool (or
 * the pull request), and how long it has waited. */
export function from(w: Wait, s: Shown | undefined, now: number): string {
  const repository = s?.place.repository ?? (w.by === "work" ? w.work.repository : undefined);
  const place = repository?.split("/")[1] ?? s?.place.folder;
  return [place, askerTool(w, s), short(now - w.since)].filter(Boolean).join(" · ");
}

/** The headline of the overview: how many asks wait. */
export const asksLine = (n: number): string => (n === 1 ? "1 ask" : `${n} asks`);

/** The measure under the overview's headline: how long the oldest has waited, and from how many
 * agents (or works no agent is on) in how many efforts. */
export function overviewMeasure(waits: readonly Wait[], board: Pick<Board, "sessions" | "tree">, now: number): string {
  const oldest = Math.min(...waits.map((w) => w.since));
  const behind = waits.map((w) => sessionFor(board, w));
  const agents = new Set(waits.map((w, i) => askerKey(w, behind[i]))).size;
  const efforts = new Set(
    waits.flatMap((w, i) => {
      const key = behind[i]?.key ?? askedBy(w);
      return key ? (effortOf(board.tree, key)?.row.effort.id ?? []) : [];
    }),
  ).size;
  const parts = [`oldest waits ${short(now - oldest)}`, `from ${agents === 1 ? "1 agent" : `${agents} agents`}`];
  if (efforts) parts[1] += ` in ${efforts === 1 ? "1 effort" : `${efforts} efforts`}`;
  return parts.join(" · ");
}

/** What the empty overview says: what is running, and when the person last answered an ask. */
export function quietLine(board: Pick<Board, "sessions" | "answered" | "tree">, now: number): string {
  const working = board.sessions.filter((s) => s.standing === "working");
  const efforts = new Set(working.flatMap((s) => effortOf(board.tree, s.key)?.row.effort.id ?? [])).size;
  const running =
    working.length === 0
      ? "No agent is at work."
      : `${working.length === 1 ? "1 agent is" : `${working.length} agents are`} working${efforts ? ` in ${efforts === 1 ? "1 effort" : `${efforts} efforts`}` : ""}.`;
  const last = board.answered ? ` The last ask was answered ${short(now - board.answered)} ago.` : "";
  return running + last;
}

/** Every effort row in `tree`, depth first, each with the titles above it. */
export function rows(tree: Tree | undefined): { row: Row; path: Effort[] }[] {
  const out: { row: Row; path: Effort[] }[] = [];
  const visit = (row: Row, path: Effort[]) => {
    out.push({ row, path });
    for (const part of row.parts) visit(part, [...path, row.effort]);
  };
  for (const row of tree?.efforts ?? []) visit(row, []);
  return out;
}

/** The effort a session is attached to most closely (the deepest), with the efforts above it. */
export function effortOf(tree: Tree | undefined, key: SessionKey): { row: Row; path: Effort[] } | undefined {
  const k = keyString(key);
  const found = rows(tree).filter(({ row }) => row.sessions.some((m) => keyString(m.session.key) === k));
  return found.sort((a, b) => b.path.length - a.path.length)[0];
}

/** What an answer to a wait is sent with: the answer, the version it answers and its key. A
 * retry of the same answer keeps its key, so the host takes it once. */
export type Sending = { answer: Answer; version: number; key: string };

/** A fresh key for an answer to `w`. */
export const answerKey = (w: Wait): string => `${w.id}-${w.version}-${crypto.randomUUID()}`;

/** What became of an answer: taken; refused because the wait closed or changed first, with the
 * wait as it is now; or not sent, with why. */
export type Sent = { kind: "taken"; wait: Wait } | { kind: "conflict"; wait: Wait; why: string } | { kind: "failed"; why: string };

/** Sends `sending` as the answer to wait `id`. */
export async function sendAnswer(id: number, sending: Sending): Promise<Sent> {
  try {
    const answer = await fetch(`/api/track/v1/waits/${id}/answer`, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ...sending.answer, version: sending.version, key: sending.key }),
    });
    const said = (await answer.json().catch(() => ({}))) as { error?: string; wait?: Wait } & Partial<Wait>;
    if (answer.ok) return { kind: "taken", wait: said as Wait };
    if (answer.status === 409 && said.wait) return { kind: "conflict", wait: said.wait, why: said.error ?? "" };
    return { kind: "failed", why: said.error ?? `the host answered ${answer.status}` };
  } catch {
    return { kind: "failed", why: "the host could not be reached; try again" };
  }
}

/** Marks a session full send, or refuses its request and ends a mark it holds. */
export const sendFullSend = (session: SessionKey, approve: boolean): Promise<Said<unknown>> => post("/api/track/v1/full-send", { session, approve });

/** What a refused answer says: who answered first and where, or that the agent moved on, or
 * that the ask changed while the person looked. `title` names the ask. */
export function conflictLine(w: Wait, title: string): string {
  const closed: Closed | null | undefined = w.closed;
  const tool = askerTool(w, undefined);
  if (!closed) return `“${title}” changed while you looked; here it is as it is now.`;
  if (closed.how === "moved_on") return `“${title}” closed before your answer: the agent moved on in ${tool}.`;
  if (closed.how === "settled") return `“${title}” closed before your answer: its work no longer asks it.`;
  if (closed.who === "full_send") return `“${title}” was answered first by full send, so yours was not sent.`;
  const where = closed.where === "tool" ? `in ${tool}` : "on the host, in another tab or window";
  return `“${title}” was answered first, by you ${where}, so yours was not sent.`;
}

/** The pull request a session's work names, from the work's page path. */
export function pullOf(s: Shown | undefined): { repository: string; number: number } | undefined {
  const m = /^\/([^/]+\/[^/]+)\/pull\/(\d+)$/.exec(s?.work ?? "");
  return m ? { repository: m[1]!, number: Number(m[2]) } : undefined;
}

/** The pull request of an ask on GitHub: the work's that asked, else the one its session's work
 * names. */
export const askPull = (w: Wait, s: Shown | undefined): string | undefined =>
  w.by === "work" ? `https://github.com/${w.work.repository}/pull/${w.work.pull}` : githubPull(s);

/** The work page of an ask: the work's that asked, else its session's. */
export const askWork = (w: Wait, s: Shown | undefined): string | undefined => (w.by === "work" ? w.work.path : (s?.work ?? undefined));

/** The pull request on GitHub, when the work names one. */
export const githubPull = (s: Shown | undefined): string | undefined => {
  const pull = pullOf(s);
  return pull ? `https://github.com/${pull.repository}/pull/${pull.number}` : undefined;
};
