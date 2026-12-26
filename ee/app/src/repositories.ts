// What the repositories page says, apart from the DOM: how the default branches stand, what of a
// repository's open work waits or fails, and a line about each work of the person's own.

import { asksLine, gapLine } from "./needs";
import type { Home, Listed, ListedStanding, Watched } from "./proof";
import { failedSoFar } from "./repository";

/** The way to the overview, by the overview's own count of asks. */
export const inboxLine = (asks: number): string => (asks === 0 ? "Nothing needs you" : `${asksLine(asks)} ${asks === 1 ? "needs" : "need"} you`);

/** How many asks are known, never a plain count while more may wait. */
export function asksKnown(home: Pick<Home, "asks" | "unsure" | "finding">): string {
  const n = home.asks.length;
  if (!gapLine(home)) return String(n);
  return n ? `${n} or more` : "not known";
}

const isLocal = (listed: Listed): boolean => listed.latest?.source.kind === "local";

/** Where a repository's default branch stands: `local` when its newest run was a local one,
 * however that went, since it proves nothing of the branch. */
export function mainStands({ main }: Watched): ListedStanding | "local" {
  if (!main) return "none";
  return isLocal(main) ? "local" : main.standing;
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

/** The line under a work's title: its repository, what waits on it, and what its word does not
 * say of its newest run. */
export function detailOf(listed: Listed): string {
  const failed = failedSoFar(listed);
  return [
    listed.work.repository,
    listed.waits.join(", "),
    isLocal(listed) ? "local run, not reviewed" : "",
    failed ? `${failed} failed so far` : "",
  ]
    .filter(Boolean)
    .join(" · ");
}
