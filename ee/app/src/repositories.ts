// What the repositories page says, apart from the DOM: how the default branches stand, what of a
// repository's open work waits or fails, and a line about each work of the person's own.

import { asksLine, gapLine } from "./needs";
import type { Home, Listed, Watched } from "./proof";
import { failedSoFar } from "./repository";

/** The way to the overview, by the overview's own count of asks. */
export const inboxLine = (asks: number): string => (asks === 0 ? "Nothing needs you" : `${asksLine(asks)} ${asks === 1 ? "needs" : "need"} you`);

/** How many asks are known, never a plain count while more may wait. */
export function asksKnown(home: Pick<Home, "asks" | "unsure" | "finding">): string {
  const n = home.asks.length;
  if (!gapLine(home)) return String(n);
  return n ? `${n} or more` : "not known";
}

const LOCAL = "local run, not reviewed";
const isLocal = (listed: Listed | null | undefined): boolean => listed?.latest?.source.kind === "local";

/** How many repositories there are and how their default branches stand: how many fail, or that
 * every one here passed, which is only said when each has a run that did and all of them are
 * `known` now: one that is missing may be the one that fails. A local run says neither, since it
 * proves nothing of the branch. */
export function healthLine(repositories: readonly Watched[], known: boolean): string {
  const n = repositories.length;
  const count = `${n} ${n === 1 ? "repository" : "repositories"}`;
  const stands = (r: Watched) => (isLocal(r.main) ? undefined : r.main?.standing);
  const failing = repositories.filter((r) => stands(r) === "failed").length;
  if (failing) return `${count} · ${failing} default ${failing === 1 ? "branch fails" : "branches fail"}`;
  return known && n > 0 && repositories.every((r) => stands(r) === "passed") ? `${count} · every default branch here passed` : count;
}

/** What the mark of its default branch does not say (that its newest run was a local one), then
 * what of a repository's open work waits for a person, whoever that is, or fails; empty when there
 * is none of it. */
export function openLine(watched: Watched): string {
  const waits = watched.waiting ? `${watched.waiting} ${watched.waiting === 1 ? "waits" : "wait"} for a person` : "";
  const failing = watched.failing ? `${watched.failing} failing` : "";
  const open = [waits, failing].filter(Boolean).join(", ");
  return [isLocal(watched.main) ? LOCAL : "", open].filter(Boolean).join(" · ");
}

/** The line under a work's title: its repository, what waits on it, and what its word does not
 * say of its newest run. */
export function detailOf(listed: Listed): string {
  const failed = failedSoFar(listed);
  return [
    listed.work.repository,
    listed.waits.join(", "),
    isLocal(listed) ? LOCAL : "",
    failed ? `${failed} failed so far` : "",
  ]
    .filter(Boolean)
    .join(" · ");
}
