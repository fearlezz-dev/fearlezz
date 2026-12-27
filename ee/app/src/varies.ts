// Which changed film varies by itself, so it asks nobody for a look: the proof model's rule
// (`Item::varies_by_itself`), said once more for the page. Both answer the same made up cases
// (`varies.json` beside the comparison's fixtures).

import type { Comparison, Moment, Picture, Varies } from "./proof";

/** How late a film with the same pictures may come, in seconds, before a person looks at it:
 * the proof model's `TIMING_BUDGET`. */
const TIMING_BUDGET = 1;

/** How far a change may lie outside a moment that covers it, in seconds and in pixels: the proof
 * model's `SLACK_S` and `SLACK_PX`. */
const SLACK_S = 0.1;
const SLACK_PX = 8;

/** Whether a film comes no later than a person needs to look at: in a held state, its tail and
 * its length outside free spans. Never when its comparison did not say its tail. */
export function withinBudget(c: Comparison): boolean {
  const within = (s: number) => Math.abs(s) <= TIMING_BUDGET;
  return c.tail != null && within(c.tail) && within(c.max_shift) && within(c.longer ?? c.total_after - c.total_before);
}

/** Whether change `m` lies within `v`, a moment of a comparison with the same before film. */
function covers(v: Moment, m: Moment): boolean {
  const time = (a: [number, number], b: [number, number], slack: number) => b[0] >= a[0] - slack && b[1] <= a[1] + slack;
  return (
    time(v.before, m.before, SLACK_S) &&
    time(v.after, m.after, TIMING_BUDGET) &&
    m.box[0] + SLACK_PX >= v.box[0] &&
    m.box[1] + SLACK_PX >= v.box[1] &&
    m.box[2] <= v.box[2] + SLACK_PX &&
    m.box[3] <= v.box[3] + SLACK_PX
  );
}

/** Whether the base's other film looks like the change's from start to end, and is surely no
 * later than a film may be. */
const looksAlike = ({ shows }: Varies) => !shows.marks_changed && (shows.verdict === "same" || (shows.verdict === "timing" && withinBudget(shows)));

/** Whether a changed film shows nothing the base commit did not show by itself. Whatever is
 * missing or unclear leaves the film to a person. Never one called flaky, which is said instead. */
export function variesByItself(p: Picture): boolean {
  const c = p.comparison;
  const varies = p.varies;
  return (
    !!varies &&
    !!c &&
    !p.flaky &&
    p.kind === "film" &&
    p.change === "changed" &&
    looksAlike(varies) &&
    !c.marks_changed &&
    c.size_before[0] === c.size_after[0] &&
    c.size_before[1] === c.size_after[1] &&
    withinBudget(c) &&
    c.moments.length > 0 &&
    c.moments.every((m) => varies.moments.some((v) => covers(v, m)))
  );
}
