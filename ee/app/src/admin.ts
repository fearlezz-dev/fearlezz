// What the automation could not settle by itself, as the repository page's admin section reads
// it from the host (`GET /api/v2/admin/<owner>/<repo>`), and the words it says it in: stuck work,
// a weaker proof to accept, what GitHub is owed and who may review. A review is stuck when it
// has not settled though GitHub says its CI ended (`Stuck` in the proof model); the host lists
// only those past their grace.

import type { ReviewState, Stuck, Weakening } from "./proof";

/** A work as a row of the section names it. */
export type Named = { path: string; branch: string; pull?: number; title: string };

/** What the host answers for the admin section. */
export type Admin = {
  role: "admin" | "write" | "read";
  stuck: (Named & { stuck: Stuck })[];
  weaker: (Named & { run?: string; head: string; weakened: Weakening[] })[];
  owed: {
    check_runs: number;
    comments: number;
    tried_at: number | null;
    error: string | null;
    next_at: number | null;
    blocked: { kind: string; pull: number; why: string }[];
  };
  roles: { read_at: number | null; admin: string[]; write: string[]; read: string[] } | null;
  /** How many open works were looked at; `cut` when that is as many as the host looks at. */
  swept: { at: number | null; open: number; cut?: boolean };
};

/** What the page knows of the admin section now: the host's answer (`old` once reading it again
 * failed), or why there is none. */
export type AdminRead = { kind: "admin"; admin: Admin; old?: boolean } | { kind: "loading" } | { kind: "failed" } | { kind: "signed-out" };

/** What Check again answers: where the review stands once GitHub was asked, or that the host is
 * still asking and the page hears of it live. */
export type Checked = { checked: true; review: { state: ReviewState; stuck?: Stuck } | null } | { checked: false };

/** A time span as the drawing writes it, without a space: `42s`, `41m`, `3h`, `26 days`. */
export function span(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h`;
  const days = Math.floor(s / 86400);
  return days === 1 ? "1 day" : `${days} days`;
}

/** How long ago, as the drawing writes it: `just now`, `3m ago`. */
export function agoShort(seconds: number): string {
  return seconds < 60 ? "just now" : `${span(seconds)} ago`;
}

/** A work's label in a row: its pull request with its number, or its branch. */
export function label(w: Named): string {
  return w.pull != null ? `pull ${w.pull}${w.title ? ` · ${w.title}` : ""}` : w.branch;
}

/** Why a work is stuck, in one line with when GitHub said its CI ended. */
export function stuckLine(stuck: Stuck, now: number): string {
  const [review, github] = stuck.cause === "proving" ? ["Review still says CI is proving", "the proof job ended"] : ["Review says the proof was cancelled", "every job passed"];
  return `${review} · ${github} ${agoShort(now - stuck.since)} · nothing heard since`;
}

/** What is owed to GitHub, in a few words: `2 check runs, 1 comment`. */
export function owedCount(owed: Admin["owed"]): string {
  const parts: string[] = [];
  if (owed.check_runs) parts.push(`${owed.check_runs} check ${owed.check_runs === 1 ? "run" : "runs"}`);
  if (owed.comments) parts.push(`${owed.comments} ${owed.comments === 1 ? "comment" : "comments"}`);
  return parts.join(", ");
}

/** Whether anything is owed to GitHub: waiting to be sent, or refused for good. */
export const owes = (owed: Admin["owed"]) => owed.check_runs + owed.comments + owed.blocked.length > 0;

/** When the next try is, as a measure line says it: `next try in 2m, by itself`. */
export function nextTry(owed: Admin["owed"], now: number): string | undefined {
  if (owed.next_at == null) return undefined;
  const wait = owed.next_at - now;
  return wait <= 0 ? "next try now, by itself" : `next try in ${span(wait)}, by itself`;
}

/** Whether nothing waits on a person here: nothing stuck, nothing owed, nothing to accept. */
export const allClear = (a: Admin) => a.stuck.length === 0 && a.weaker.length === 0 && !owes(a.owed);

/** Why a person of `role` may not use a tool that needs `needs`, or nothing when they may. */
export function cannot(role: Admin["role"] | undefined, needs: "write" | "admin"): string | undefined {
  if (role === undefined) return "Sign in with write access on GitHub to use it.";
  if (needs === "admin" && role !== "admin") return "Needs admin rights on GitHub.";
  if (role === "read") return "Needs write access on GitHub.";
  return undefined;
}

/** What happens by itself to a stuck review, also when nobody presses Check again. */
export const SWEEP_SENTENCE = "Fearlezz looks again by itself within 10 minutes.";

/** A way a part weakened, without the "it" it starts with: it stands beside the part's name. */
export const bare = (how: string) => how.replace(/^it /, "");

/** How a result is marked: good news filled in ok, a problem filled in pen, what still runs in
 * quiet ticks. */
export type Tone = "ok" | "pen" | "quiet";

/** The one line a Check again result sheet leads with, and its mark: what review stands at
 * now. */
export function checkedLine(state: ReviewState, stuck: Stuck | undefined): { mark: string; tone: Tone; says: string } {
  if (stuck) return { mark: "still stuck", tone: "pen", says: `${stuck.said}. Run the proof job again on GitHub.` };
  switch (state) {
    case "approved":
      return { mark: "proof passed", tone: "ok", says: "Review is done." };
    case "waits":
      return { mark: "proof passed", tone: "ok", says: "Its pictures wait for a look." };
    case "needs_change":
      return { mark: "proof passed", tone: "ok", says: "The notes on its pictures wait for the agent." };
    case "failed":
      return { mark: "proof failed", tone: "pen", says: "The proof failed: the work page says why." };
    case "cancelled":
      return { mark: "cancelled", tone: "pen", says: "A job ended without its proof: run it again on GitHub." };
    case "conflict":
      return { mark: "conflict", tone: "pen", says: "The pull request conflicts with its base: no CI runs until a push." };
    case "running":
    case "ci":
      return { mark: "proving", tone: "quiet", says: "GitHub says CI still runs: review waits for it." };
  }
}
