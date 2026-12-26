// What to do about a head whose proof did not come out, when no check of the run shown failed:
// then the failed checks do not say it, and the headline only says that it is so.

import { failedOf } from "./failed";
import { type Check, DID_NOT_RUN_FIX, RED_NEXT, type Run, type Snapshot } from "./proof";
import { jobOf, replacedOf, tookOver } from "./rounds";
import { list, sentence, stopped } from "./words";

/** The next step for `run`, which has no failed check of its own, in whole sentences. */
export function nextOf(run: Run, state: Snapshot): string {
  const review = state.review?.head === run.head ? state.review : undefined;
  if (run.state === "cancelled") return afterStop(run, state);
  if (review?.state === "needs_change") return "The agent reads the notes on its pictures and pushes again; the proof runs on that push.";
  // The host's own line names the job that has no proof and says to run it again.
  if (review?.state === "cancelled") return sentence(review.title.read);
  // What blocks may be in another run of the head: a leg that failed, or the gate, which alone
  // judges the whole of a split proof. A run that stopped or ran again no longer counts.
  const others = state.runs.filter((r) => r.id !== run.id && r.head === run.head && r.source.kind === "ci" && r.state !== "cancelled" && !tookOver(r, state.runs));
  const failed = others.filter((r) => failedOf(r).length);
  // The gate repeats what its legs said; the leg's own run is where it failed.
  const other = failed.find((r) => r.source.kind === "ci" && !r.source.gate) ?? failed[0];
  if (other) return `${list(failedOf(other).map((c) => c.id))} failed in ${jobOf(other)}. Pick that run under Runs to see why.`;
  const checks = [run, ...others].flatMap((r) => r.checks.flatMap((c) => (c.entry ? [c.entry] : [])));
  const unstable = [...new Set(checks.filter((c) => c.unstable).map((c) => c.id))];
  if (unstable.length) return `${list(unstable)} passed and failed on the same files. Find what makes ${unstable.length === 1 ? "it" : "them"} differ.`;
  return unproven(checks.filter((c) => c.red?.blocks)) || "Its job on GitHub says why.";
}

/** What a stopped run waits for: nothing when another run of its job or a newer push stands. */
function afterStop(run: Run, state: Snapshot): string {
  const by = tookOver(run, state.runs);
  if (by) {
    const newer = state.runs.indexOf(by) < state.runs.indexOf(run);
    return `${newer ? "A newer run took its place" : "The run before it still stands"}. Pick it under Runs.`;
  }
  if (replacedOf(state).has(run.id)) return "A newer push took its place. Pick its run under Runs.";
  return "Run its job on GitHub again, or push again.";
}

/** A fix that `checks` leave unproven, each by what red before green came to, with the proof
 * model's own way out. What several runs say of a check stands once. */
function unproven(checks: Check[]): string {
  const unrun = new Set(checks.filter((c) => c.red?.verdict === "did_not_run").map((c) => stopped(`Red before green did not run for ${c.id}${c.red?.why ? `: ${c.red.why}` : ""}`)));
  const passes = new Set(checks.filter((c) => c.red?.verdict !== "did_not_run").map((c) => c.id));
  return [
    ...(passes.size ? [`The tests of ${list([...passes])} do not show the fix.`, sentence(RED_NEXT)] : []),
    ...unrun,
    ...(unrun.size ? [sentence(DID_NOT_RUN_FIX)] : []),
  ].join(" ");
}
