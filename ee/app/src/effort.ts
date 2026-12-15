// Reading efforts from the person's space, and what an effort's history says as revisions: each
// event a row (what happened, by whom, how long ago), oldest numbered first.

import type { Revision } from "./parts/Revision";
import { KIND_WORDS, short } from "./needs";
import { agentName } from "./space";
import type { Shown } from "./space";
import type { Detail as Told, Effort, Event, Source, Tree } from "./track";
import { LINK_WORDS, type Marked } from "./tree";

/** The efforts' tree, or none when it could not be read; the page says so by showing no tree. */
export async function readTree(): Promise<Tree | undefined> {
  try {
    const answer = await fetch("/api/track/v1/efforts", { credentials: "same-origin" });
    return answer.ok ? ((await answer.json()) as Tree) : undefined;
  } catch {
    return undefined;
  }
}

/** A work a session of the effort is on, as the host joins it (`ee/host/src/space/worked.rs`):
 * its pull request, its newest run, how many runs it had, and its pictures. Times are
 * milliseconds since the epoch. */
export type Worked = {
  repository: string;
  branch: string;
  page: string;
  pull: { number: number; title: string | null; url: string | null; open: boolean } | null;
  run: { state: "passed" | "failed" | "running" | "cancelled"; checks: number; failed: number; at: number; took: number | null } | null;
  runs: number;
  pictures: { count: number; files: string | null; thumbs: string[]; looked: { by: string; at: number } | null } | null;
};

/** An effort in full, with the works its sessions are on that the person may read. */
export type Detail = Told & { works?: Worked[] };

/** The work `session` is on, when the effort's works hold it: GitHub ignores a repository's
 * case, and so does the host. */
export function workOf(works: readonly Worked[] | undefined, session: Shown | undefined): Worked | undefined {
  const repo = session?.place.repository?.toLowerCase();
  const branch = session?.place.branch;
  if (!repo || !branch) return undefined;
  return works?.find((w) => w.repository.toLowerCase() === repo && w.branch === branch);
}

/** A run's facts after its mark: its checks, how long it took and how many rounds the work
 * had, as "4 checks · 12m · 2 rounds". */
/** How a run stands, as a mark, the same as a work on its repository's page: passed is good
 * news filled in ok, failed asks for a person filled in pen, a run still going or cancelled is
 * quiet. */
export function runMark(state: NonNullable<Worked["run"]>["state"]): Marked {
  if (state === "passed") return { level: "strong", tone: "ok", words: "passed" };
  if (state === "failed") return { level: "strong", tone: "pen", words: "failed" };
  return { level: "quiet", words: state };
}

export function runFacts(work: Worked): string {
  const run = work.run;
  if (!run) return "";
  const checks = run.failed ? `${run.failed} of ${run.checks} checks failed` : run.checks === 1 ? "1 check" : `${run.checks} checks`;
  return [checks, run.took === null ? "still running" : short(run.took), work.runs === 1 ? "1 round" : `${work.runs} rounds`].join(" · ");
}

/** What the pictures' line says: how many, and who last said one looks right and when. */
export function picturesLine(pictures: NonNullable<Worked["pictures"]>, me: string | undefined, now: number): string {
  const looked = pictures.looked;
  if (!looked) return `${pictures.count}, not looked at yet`;
  return `${pictures.count}, looked by ${looked.by === me ? "you" : looked.by} ${short(now - looked.at)} ago`;
}

/** What reading an effort came to: the effort, or why there is none. */
export type Read = { kind: "effort"; detail: Detail } | { kind: "missing" } | { kind: "failed"; why: string };

/** Effort `id` in full. */
export async function readDetail(id: number): Promise<Read> {
  try {
    const answer = await fetch(`/api/track/v1/efforts/${id}`, { credentials: "same-origin" });
    if (answer.status === 404) return { kind: "missing" };
    if (!answer.ok) return { kind: "failed", why: `The host answered ${answer.status}; try again.` };
    return { kind: "effort", detail: (await answer.json()) as Detail };
  } catch {
    return { kind: "failed", why: "The host could not be reached; try again." };
  }
}

/** Effort `id` in full, or none when it could not be read. */
export async function readEffort(id: number): Promise<Detail | undefined> {
  const read = await readDetail(id);
  return read.kind === "effort" ? read.detail : undefined;
}

/** Who made a change, one word per actor: an agent's own word is "agent" on every row, since a
 * link it told names no session to take its name from. */
const AGENT = "agent";
const BY: Record<Source, string> = { seen: "seen", told: AGENT, person: "you" };

/** One event, as a revision's change and who made it. */
function said(e: Event, titles: ReadonlyMap<number, Effort>): { change: string; by: string } {
  switch (e.what) {
    case "attached":
      return { change: `${agentName(e.attachment.session.agent)} session joined`, by: BY[e.attachment.by] };
    case "linked":
      return {
        change: `${titles.get(e.link.from)?.title ?? "It"} ${LINK_WORDS[e.link.link]} ${titles.get(e.link.to)?.title ?? "an effort"}`,
        by: BY[e.link.by],
      };
    case "reported":
      return { change: `“${e.report.words}”`, by: AGENT };
    case "waited": {
      const closed = e.wait.closed;
      const ask = e.wait.ask.words;
      if (!closed) return { change: `Asked you (${KIND_WORDS[e.wait.kind].toLowerCase()}): ${ask}`, by: AGENT };
      if (closed.how === "moved_on") return { change: `${ask}: it moved on`, by: AGENT };
      if (closed.how === "settled") return { change: `${ask}: no longer asked`, by: "its work" };
      return { change: `${ask}: answered`, by: closed.who === "full_send" ? "full send" : "you" };
    }
    case "finished":
      return e.by === "person" ? { change: "Done", by: BY.person } : { change: "Done: its pull request merged", by: BY[e.by] };
  }
}

/** An effort's events (newest first, as the host gives them) as revisions, newest first, the
 * oldest numbered 1; a link names the efforts by `titles`. */
export function eventRevisions(events: readonly Event[], now: number, titles: ReadonlyMap<number, Effort> = new Map()): Revision[] {
  return events.map((e, i) => ({ n: events.length - i, ...said(e, titles), time: short(now - e.at) }));
}
