// What a proof leaves open, for the run a work's page shows. The proof model decides and words
// it (`Proof::unshown`), and the host sends it with the run whose proof says it; this only finds
// that run, so nothing is said twice and nothing a proof did not say is made up.

import type { Item, Run } from "./proof";
import { tookOver } from "./rounds";

/** What the proof of `run` does not show. A leg knows only its own checks, so the gate that
 * combined it says it, over every leg: the newest one of the same head that opened after the leg
 * and did not stop, also one of a later workflow run, which keeps a leg that proved the same
 * commit (after the pull request's title changed). Nothing while that one still runs or when
 * there is none. A gate or whole run that stopped leaves the one before it standing, so it says
 * what that one does. `runs` is newest first. */
export function limitsOf(run: Run, runs: Run[]): Item[] {
  const leg = run.source;
  if (leg.kind !== "ci" || !leg.leg) {
    const stands = run.state === "cancelled" ? tookOver(run, runs) : undefined;
    return (stands ?? run).unshown ?? [];
  }
  const since = runs.slice(0, Math.max(0, runs.findIndex((r) => r.id === run.id)));
  const gate = since.find(({ head, source, state }) => source.kind === "ci" && source.gate && head === run.head && state !== "cancelled");
  return gate?.unshown ?? [];
}

/** `text` in runs of plain words and code, as the proof model marks code with backticks. Text
 * whose backticks do not pair is plain, whole. */
export function worded(text: string): { code: boolean; text: string }[] {
  const parts = text.split("`");
  if (parts.length % 2 === 0) return [{ code: false, text }];
  return parts.map((text, i) => ({ code: i % 2 === 1, text })).filter((p) => p.text);
}
