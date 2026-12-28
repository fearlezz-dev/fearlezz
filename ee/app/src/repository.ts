// What a repository page knows: every work of the repository, newest activity first, from the
// listing its live connection sends first, with each work replaced as it changes, and how the
// page groups them. The host words where each stands and what waits on it. Then how the page
// lays out its sections: which key jumps to which, and the shapes its drawings take from the
// repository's health (how a run spends its time, each check's trend).

import type { CheckHealth, LaneCheck, Lane, Listed, ListedStanding, Listing } from "./proof";

/** The works of a repository as its page shows them, with its default branch when known. */
export type Works = { repository: string; main?: string | null | undefined; works: Listed[]; cut?: boolean };

/** What a group of works asks of a person, in the order the page shows them. */
export type GroupKind = "waits" | "failing" | "running" | "passed" | "closed";

/** One group of works, newest activity first. */
export type Group = { kind: GroupKind; works: Listed[] };

const ORDER: GroupKind[] = ["waits", "failing", "running", "passed", "closed"];

/** The base branch an open work conflicts with, where its word does not say it: it passed, waits or
 * runs, and cannot merge until a push resolves it. */
export function conflictOf(listed: Listed): string | undefined {
  if (listed.work.closed || listed.standing === "conflict") return undefined;
  return listed.conflict ?? undefined;
}

/** Whether its newest run is a local one, the word of whoever ran it. */
export const isLocal = (listed: Listed): boolean => listed.latest?.source.kind === "local";

/** Where a default branch stands by its work: `local` when its newest run was a local one, however
 * that went, since it proves nothing of the branch. */
export const branchStands = (main: Listed): ListedStanding | "local" => (isLocal(main) ? "local" : main.standing);

/** Where an open work stands in the list of them: `local` in place of passed when its newest run
 * was a local one, which proves nothing. Everywhere else it stands as ever: a local run that failed
 * still needs action, and its word (`wordOf`) says whose it is. */
export const openStands = (work: Listed): ListedStanding | "local" => (isLocal(work) && work.standing === "passed" ? "local" : work.standing);

/** The word for where a work stands, which says so when it is only how a local run went. What waits
 * for a person and a conflict keep their word: neither is settled by that run. */
export function wordOf(listed: Listed): string {
  if (!isLocal(listed)) return listed.word;
  switch (listed.standing) {
    case "failed":
    case "cancelled":
      return `local run ${listed.word}`;
    case "running":
      return "runs locally";
    case "waits":
    case "conflict":
    case "passed":
    case "none":
      return listed.word;
  }
}

/** Which group a work is in: a closed pull request's is done whatever its run said, and a head
 * that conflicts with its base needs a push, also one that passed. What waits for a person is
 * theirs first. */
function groupOf(listed: Listed): GroupKind {
  if (listed.work.closed) return "closed";
  if (conflictOf(listed) && listed.standing !== "waits") return "failing";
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
 * when they hold that work's change already (by its sequence number). A work is its branch's:
 * its address changes once a pull request opens. */
export function upsert(state: Works, listed: Listed): Works {
  const old = state.works.find((w) => w.work.branch === listed.work.branch);
  if (old && old.seq >= listed.seq) return state;
  const works = [listed, ...state.works.filter((w) => w.work.branch !== listed.work.branch)];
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
      this.state = this.early.reduce(upsert, { repository: message.repository, main: message.main, works: message.works, ...(message.cut ? { cut: true } : {}) });
      this.early = [];
    } else {
      const { kind: _, ...listed } = message;
      if (this.state) this.state = upsert(this.state, listed);
      else this.early.push(listed);
    }
    return this.state;
  }
}

/** The page's sections, in order; the key of each is its place. */
export const SECTIONS = [
  { id: "work", title: "Open work", short: "Open work" },
  { id: "time", title: "How a run spends its time", short: "Time" },
  { id: "health", title: "Health", short: "Health" },
  { id: "checks", title: "Checks", short: "Checks" },
  { id: "releases", title: "Releases", short: "Releases" },
  { id: "admin", title: "Admin", short: "Admin" },
] as const;

export type SectionId = (typeof SECTIONS)[number]["id"];

/** The section a key jumps to: 1 the first, and so on. */
export function sectionOfKey(key: string): SectionId | undefined {
  return /^[1-9]$/.test(key) ? SECTIONS[Number(key) - 1]?.id : undefined;
}

/** Every open work but the default branch's, in the order of its groups: those that wait for a
 * person first, then failing, running and passed, newest activity first in each. */
export function openWork(state: Works): Listed[] {
  return sections(state)
    .groups.filter((g) => g.kind !== "closed")
    .flatMap((g) => g.works);
}

/** How many works are open and how many of them need a person, in a few words. */
export function openSummary(works: Listed[]): string {
  if (works.length === 0) return "none open";
  const needs = works.filter((w) => w.standing === "waits").length;
  return needs ? `${works.length} open, ${needs} needs you` : `${works.length} open`;
}

/** A duration as the drawing writes it: no space before its unit, at most two parts. */
export function dur(seconds: number): string {
  const whole = Math.round(seconds);
  if (whole < 60) return `${whole}s`;
  if (whole < 3600) {
    const m = Math.floor(whole / 60);
    const s = whole % 60;
    return s ? `${m}m ${s}s` : `${m}m`;
  }
  // Rounded to whole minutes once, so 1h 59m 30s reads 2h, never 1h 60m.
  const minutes = Math.round(whole / 60);
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m ? `${h}h ${m}m` : `${h}h`;
}

/** Step sizes a scale may take, in seconds. */
const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200];

/** The steps of a scale across `total` seconds: the smallest whole step that gives at most
 * eight, each where it falls from 0 to 1. */
export function steps(total: number): { at: number; label: string }[] {
  if (total <= 0) return [{ at: 0, label: "0" }];
  const step = STEPS.find((s) => total / s <= 8) ?? STEPS[STEPS.length - 1]!;
  const out = [];
  for (let t = 0; t <= total + 1e-9; t += step) out.push({ at: t / total, label: t === 0 ? "0" : dur(t) });
  return out;
}

/** A lane's checks in rows, so none overlaps another: each goes in the first row it fits in,
 * the first to start first. */
export function stacked(checks: LaneCheck[]): LaneCheck[][] {
  const rows: { end: number; checks: LaneCheck[] }[] = [];
  for (const c of [...checks].sort((a, b) => a.from - b.from)) {
    const row = rows.find((r) => r.end <= c.from);
    if (row) {
      row.checks.push(c);
      row.end = c.from + c.seconds;
    } else rows.push({ end: c.from + c.seconds, checks: [c] });
  }
  return rows.map((r) => r.checks);
}

/** The job whose lane ends last, which sets how long a run takes; a gate only waits for it. */
export function pace(lanes: Lane[]): Lane | undefined {
  return lanes.filter((l) => !l.gate).reduce<Lane | undefined>((last, l) => (!last || l.ends > last.ends ? l : last), undefined);
}

/** A check's time in each run it ran, oldest first. */
export function trend(check: CheckHealth): number[] {
  return [...check.trail].reverse().flatMap((m) => (m.kind === "passed" || m.kind === "failed" ? [m.seconds] : []));
}

/** The check that failed most often, if any failed. */
export function failsMost(checks: CheckHealth[]): CheckHealth | undefined {
  return checks.reduce<CheckHealth | undefined>((most, c) => (c.failed > (most?.failed ?? 0) ? c : most), undefined);
}
