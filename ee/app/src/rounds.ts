// What a work's runs mean to a person: which round each is of, which of them hold pictures that
// wait for a look, and which another run took the place of. The host's review says what waits; this
// only finds the run that shows it, so an earlier round, a local run or a run again never asks for
// a look the host does not.

import { type Shown, picturesOf } from "./pictures";
import type { Run, Snapshot } from "./proof";
import { keyOf, standingOf } from "./review";

/** Which round `head` is: how many heads were pushed up to it, the first one round 1. A head no
 * run proves yet is the next round. */
export function roundOf(runs: Run[], head: string): number {
  const heads = [...new Set(runs.map((r) => r.head))].reverse();
  const at = heads.indexOf(head);
  return at < 0 ? heads.length + 1 : at + 1;
}

/** A run's job as GitHub names its check: a leg's job is the same for every leg, so its name says
 * the leg too. A local run says who ran it. */
export function jobOf(run: Run): string {
  const source = run.source;
  if (source.kind !== "ci") return "local";
  return source.leg && !source.job.includes(source.leg) ? `${source.job} ${source.leg}` : source.job;
}

/** The pictures of `run` that wait for a look. */
export type Looks = { run: Run; pictures: Shown[] };

/** Every picture that waits for a look, by the run that shows it, newest run first: what the host's
 * review of the head says waits, less what a person already said on this page. A picture that
 * several runs of the head show the same is the newest one's, so none counts twice. */
export function looksOf(state: Snapshot): Looks[] {
  const review = state.review;
  if (!review || state.work.closed) return [];
  const waits = new Set(review.pictures.filter((p) => p.standing === "waits").map((p) => `${p.check}/${p.name} ${p.key}`));
  return state.runs.flatMap((run) => {
    if (!waits.size || run.head !== review.head || run.source.kind !== "ci" || run.state === "cancelled") return [];
    const pictures = picturesOf(run).filter((p) => waits.delete(`${p.key} ${keyOf(run, p)}`) && standingOf(state, run, p) === "none");
    return pictures.length ? [{ run, pictures }] : [];
  });
}

/** What two CI runs of a head share when one is the other run again: the leg of a split proof, its
 * gate, or else the job. */
function part(run: Run): string | undefined {
  const s = run.source;
  if (s.kind !== "ci") return undefined;
  return s.leg ? `leg ${s.leg}` : s.gate ? "gate" : `job ${s.job}`;
}

/** Whether every check of `run` ended, none failed. */
const passed = (run: Run) => run.state === "done" && run.checks.every((c) => c.entry && c.entry.outcome !== "failed");

/** The CI run that stands in the place of `run`, one of the same head and the same leg, gate or
 * job: the newest that did not stop, before or after it. None when `run` itself stands, or when
 * it cannot be told. */
export function tookOver(run: Run, runs: Run[]): Run | undefined {
  if (run.source.kind !== "ci") return undefined;
  const of = runs.filter((r) => r.head === run.head && part(r) === part(run));
  const attempt = (r: Run) => (r.source.kind === "ci" ? `${r.source.run_id}/${r.source.run_attempt}` : "");
  // The jobs of a matrix share their name, so which of them ran again cannot be told, but that
  // one that passed usually did not: GitHub runs again what did not pass.
  if (new Set(of.map(attempt)).size < of.length) return undefined;
  if (!run.source.leg && !run.source.gate && passed(run)) return undefined;
  const stands = of.find((r) => r.state !== "cancelled") ?? of[0];
  return stands === run ? undefined : stands;
}

/** The runs, by id, that another took the place of: those of a head pushed over, a local run once
 * CI or a newer local run is of the same head, and a CI run whose leg ran again. A stopped run
 * gives way to any that did not stop, and stays when there is none, since its proof is what is
 * missing. One still going, or whose pictures wait for a look, is never among them. */
export function replacedOf(state: Snapshot): ReadonlySet<string> {
  const { runs } = state;
  const ci = runs.filter((r) => r.source.kind === "ci");
  // An agent's local run may be of a head that is not pushed: what CI last proved still stands.
  const current = new Set([runs[0]?.head, state.review?.head ?? ci[0]?.head]);
  const waits = new Set(looksOf(state).map((l) => l.run.id));
  const gaveWay = (run: Run) => {
    if (!current.has(run.head)) return true;
    if (run.source.kind === "local") return ci.some((r) => r.head === run.head) || runs.find((r) => r.source.kind === "local" && r.head === run.head) !== run;
    return tookOver(run, runs) !== undefined;
  };
  return new Set(runs.filter((r) => r.state !== "running" && !waits.has(r.id) && gaveWay(r)).map((r) => r.id));
}

/** The runs, by id, the list folds behind its break line: those of earlier rounds that were
 * replaced. What still runs, stands or waits for a look is always in sight. */
export function foldedOf(state: Snapshot): ReadonlySet<string> {
  const replaced = replacedOf(state);
  return new Set(state.runs.filter((r) => r.head !== state.runs[0]?.head && replaced.has(r.id)).map((r) => r.id));
}
