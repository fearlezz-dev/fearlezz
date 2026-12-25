// What to do about a head whose proof did not come out, when no check of the run shown failed:
// then the failed checks do not say it, and the headline only says that it is so.

import { failedOf } from "./failed";
import type { Run, Snapshot } from "./proof";
import { jobOf, replacedOf } from "./rounds";

/** Names in a list as a sentence says them: `a`, `a and b`, `a, b and c`. */
export const list = (names: string[]) => (names.length <= 1 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

/** The next step for `run`, which has no failed check of its own. */
export function nextOf(run: Run, state: Snapshot): string {
  const review = state.review?.head === run.head ? state.review : undefined;
  if (run.state === "cancelled") {
    return replacedOf(state).has(run.id) ? "A newer run took its place. Pick it under Runs." : "Run its job on GitHub again, or push again.";
  }
  if (review?.state === "needs_change") return "The agent reads the notes on its pictures and pushes again; the proof runs on that push.";
  // The host's own line names the job that has no proof and says to run it again.
  if (review?.state === "cancelled") return review.title.read;
  const unshown = run.checks.filter((c) => c.entry?.red?.blocks).map((c) => c.id);
  if (unshown.length) return `No test shows the fix. Add one to ${list(unshown)} that fails without it.`;
  const unstable = run.checks.filter((c) => c.entry?.unstable).map((c) => c.id);
  if (unstable.length) return `${list(unstable)} passed and failed on the same files. Find what makes it differ.`;
  const other = state.runs.find((r) => r.id !== run.id && r.head === run.head && r.source.kind === "ci" && failedOf(r).length);
  if (other) return `${list(failedOf(other).map((c) => c.id))} failed in ${jobOf(other)}. Pick that run under Runs to see why.`;
  return "Its job on GitHub says why.";
}
