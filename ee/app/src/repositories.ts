// What the repositories page says, apart from the DOM: how the default branches stand, what of a
// repository's open work waits or fails, and a line about each work of the person's own.

import { asksLine, gapLine, quietHead } from "./needs";
import type { Home, Listed, ListedStanding, Watched } from "./proof";
import { branchStands, failedSoFar, isLocal } from "./repository";

/** The way to the overview, by the overview's own count of asks; with none, what it says then. */
export const inboxLine = (asks: number, home: Pick<Home, "starts" | "starts_unread">): string => (asks === 0 ? quietHead(home) : `${asksLine(asks)} ${asks === 1 ? "needs" : "need"} you`);

/** How many asks are known, never a plain count while more may wait. */
export function asksKnown(home: Pick<Home, "asks" | "unsure" | "finding">): string {
  const n = home.asks.length;
  if (!gapLine(home)) return String(n);
  return n ? `${n} or more` : "not known";
}

/** Where a repository's default branch stands, `none` while no run of it is known. */
export const mainStands = ({ main }: Watched): ListedStanding | "local" => (main ? branchStands(main) : "none");

/** Where a work of the person's stands: `local` in place of how its newest run went, when that was
 * a local one, which proves nothing. What waits for a person and a conflict keep their word: neither
 * is settled by that run. */
export function workStands(work: Listed): ListedStanding | "local" {
  return isLocal(work) && work.standing !== "waits" && work.standing !== "conflict" ? "local" : work.standing;
}

/** How many repositories there are and how their default branches stand: how many fail, or that
 * every one here passed, which is only said when each has a run that did and all of them are
 * `known` now: one that is missing may be the one that fails. */
export function healthLine(repositories: readonly Watched[], known: boolean): string {
  const n = repositories.length;
  const count = `${n} ${n === 1 ? "repository" : "repositories"}`;
  const failing = repositories.filter((r) => mainStands(r) === "failed").length;
  if (failing) return `${count} · ${failing} default ${failing === 1 ? "branch fails" : "branches fail"}`;
  return known && n > 0 && repositories.every((r) => mainStands(r) === "passed") ? `${count} · every default branch here passed` : count;
}

/** What of a repository's open work waits for a person, whoever that is, or fails; empty when
 * none does. */
export function openLine(watched: Watched): string {
  const waits = watched.waiting ? `${watched.waiting} ${watched.waiting === 1 ? "waits" : "wait"} for a person` : "";
  const failing = watched.failing ? `${watched.failing} failing` : "";
  return [waits, failing].filter(Boolean).join(", ");
}

/** The word for a local run that did not end, as a work's standing says it. */
const UNFINISHED = { running: "running", cancelled: "stopped" } as const;

/** The line under a work's title: its repository, what waits on it, and what its word does not
 * say of its newest run. */
export function detailOf(listed: Listed): string {
  // No mark says how a local run went, so this does: from the run itself, since a conflict stands
  // before it.
  const local = isLocal(listed) ? listed.latest : null;
  const failed = local ? local.failed : failedSoFar(listed);
  return [
    listed.work.repository,
    listed.waits.join(", "),
    local ? "local run, not reviewed" : "",
    local && local.state !== "done" ? UNFINISHED[local.state] : "",
    // No line breaks between the number and its word.
    failed ? `${failed}\u00a0failed${local?.state === "done" ? "" : " so far"}` : "",
  ]
    .filter(Boolean)
    .join(" · ");
}
