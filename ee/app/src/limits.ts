// What a proof leaves open, for the run a work's page shows. The proof model decides and words
// it (`Proof::unshown`), and the host sends it with the run whose proof says it; this only finds
// that run, so nothing is said twice and nothing a proof did not say is made up.

import type { Item, Run } from "./proof";

/** What the proof of `run` does not show. A leg knows only its own checks, so the gate of its
 * workflow run says it, over every leg: the newest one that came after the leg's attempt began,
 * and nothing while that one still runs or when there is none. */
export function limitsOf(run: Run, runs: Run[]): Item[] {
  const leg = run.source;
  if (leg.kind !== "ci" || !leg.leg) return run.unshown ?? [];
  const gate = runs.find(
    ({ head, source }) => source.kind === "ci" && source.gate && head === run.head && source.run_id === leg.run_id && source.run_attempt >= leg.run_attempt,
  );
  return gate?.unshown ?? [];
}

/** `text` in runs of plain words and code, as the proof model marks code with backticks. Text
 * whose backticks do not pair is plain, whole. */
export function worded(text: string): { code: boolean; text: string }[] {
  const parts = text.split("`");
  if (parts.length % 2 === 0) return [{ code: false, text }];
  return parts.map((text, i) => ({ code: i % 2 === 1, text })).filter((p) => p.text);
}
