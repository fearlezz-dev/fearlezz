// What a repository page knows: every work of the repository, newest activity first, from the
// listing its live connection sends first, with each work replaced as it changes, and how the
// page groups them. The host words where each stands and what waits on it.

import type { Listed, Listing } from "./proof";

/** The works of a repository as its page shows them, with its default branch when known. */
export type Works = { repository: string; main?: string | null | undefined; works: Listed[] };

/** What a group of works asks of a person, in the order the page shows them. */
export type GroupKind = "waits" | "failing" | "running" | "passed" | "closed";

/** One group of works, newest activity first. */
export type Group = { kind: GroupKind; works: Listed[] };

const ORDER: GroupKind[] = ["waits", "failing", "running", "passed", "closed"];

/** Which group a work is in: a closed pull request's is done whatever its run said, and a head
 * that conflicts with its base fails, since no CI proves it until a push. */
function groupOf(listed: Listed): GroupKind {
  if (listed.work.closed) return "closed";
  switch (listed.standing) {
    case "waits":
      return "waits";
    case "failed":
    case "cancelled":
    case "conflict":
      return "failing";
    case "running":
      return "running";
    case "passed":
    case "none":
      return "passed";
  }
}

/** How many checks of the newest run failed, for a row whose word does not say it: a run still
 * going. A failed row says it already, and a conflicting head has no run of its own, so its
 * newest run's failures are an older head's. */
export function failedSoFar(listed: Listed): number {
  if (listed.standing === "failed" || listed.standing === "conflict") return 0;
  return listed.latest?.failed ?? 0;
}

/** The works as the page lays them out: the default branch's work apart, then the others in
 * groups by what they ask of a person, leaving out empty ones. */
export function sections(state: Works): { main: Listed | undefined; groups: Group[] } {
  const main = state.main == null ? undefined : state.works.find((w) => w.work.branch === state.main);
  const rest = state.works.filter((w) => w !== main);
  const groups = ORDER.map((kind) => ({ kind, works: rest.filter((w) => groupOf(w) === kind) })).filter((g) => g.works.length > 0);
  return { main, groups };
}

/** The works with `listed` in place of the same work, newest activity first; the same works
 * when they hold that work's change already (by its sequence number). */
export function upsert(state: Works, listed: Listed): Works {
  const old = state.works.find((w) => w.path === listed.path);
  if (old && old.seq >= listed.seq) return state;
  const works = [listed, ...state.works.filter((w) => w.path !== listed.path)];
  works.sort((a, b) => b.active - a.active);
  return { ...state, works };
}

/** Takes the messages of one live connection in order, keeping works that arrive before the
 * listing until it comes. */
export class ListingFeed {
  private state: Works | undefined;
  private early: Listed[] = [];

  take(message: Listing): Works | undefined {
    if (message.kind === "snapshot") {
      this.state = this.early.reduce(upsert, { repository: message.repository, main: message.main, works: message.works });
      this.early = [];
    } else {
      const { kind: _, ...listed } = message;
      if (this.state) this.state = upsert(this.state, listed);
      else this.early.push(listed);
    }
    return this.state;
  }
}

/** Which tab of the repository page shows: its works, the pictures of its default branch, or
 * how its proof holds up. */
export type Tab = "works" | "looks" | "health";

/** The tab a page's hash names; any other hash shows the works. */
export function tabOf(hash: string): Tab {
  return hash === "#looks" ? "looks" : hash === "#health" ? "health" : "works";
}
