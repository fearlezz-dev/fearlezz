// Reading efforts from the person's space, and what an effort's history says as revisions: each
// event a row (what happened, by whom, how long ago), oldest numbered first.

import type { Revision } from "./parts/Revision";
import { KIND_WORDS, short } from "./needs";
import { agentName } from "./space";
import type { Detail, Effort, Event, Source, Tree } from "./track";
import { LINK_WORDS } from "./tree";

/** The efforts' tree, or none when it could not be read; the page says so by showing no tree. */
export async function readTree(): Promise<Tree | undefined> {
  try {
    const answer = await fetch("/api/track/v1/efforts", { credentials: "same-origin" });
    return answer.ok ? ((await answer.json()) as Tree) : undefined;
  } catch {
    return undefined;
  }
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

const BY: Record<Source, string> = { seen: "seen", told: "agent", person: "you" };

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
      return { change: `“${e.report.words}”`, by: agentName(e.report.session.agent) };
    case "waited": {
      const closed = e.wait.closed;
      const ask = e.wait.ask.words;
      if (!closed) return { change: `Asked you (${KIND_WORDS[e.wait.kind].toLowerCase()}): ${ask}`, by: agentName(e.wait.session.agent) };
      if (closed.how === "moved_on") return { change: `${ask}: it moved on`, by: agentName(e.wait.session.agent) };
      return { change: `${ask}: answered`, by: closed.who === "full_send" ? "full send" : "you" };
    }
  }
}

/** An effort's events (newest first, as the host gives them) as revisions, newest first, the
 * oldest numbered 1; a link names the efforts by `titles`. */
export function eventRevisions(events: readonly Event[], now: number, titles: ReadonlyMap<number, Effort> = new Map()): Revision[] {
  return events.map((e, i) => ({ n: events.length - i, ...said(e, titles), time: short(now - e.at) }));
}
