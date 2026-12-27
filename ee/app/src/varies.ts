// Which changed film varies by itself, so it asks nobody for a look: the proof model's rule
// (`Item::varies_by_itself`), said once more for the page. Both answer the same made up cases
// (`varies.json` beside the comparison's fixtures).

import type { Shown } from "./pictures";
import type { Comparison, Moment } from "./proof";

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
  const time = (a: [number, number], b: [number, number], slack: number) => b[0] <= b[1] && b[0] >= a[0] - slack && b[1] <= a[1] + slack;
  return (
    time(v.before, m.before, SLACK_S) &&
    time(v.after, m.after, TIMING_BUDGET) &&
    m.box[0] <= m.box[2] &&
    m.box[1] <= m.box[3] &&
    m.box[0] + SLACK_PX >= v.box[0] &&
    m.box[1] + SLACK_PX >= v.box[1] &&
    m.box[2] <= v.box[2] + SLACK_PX &&
    m.box[3] <= v.box[3] + SLACK_PX
  );
}

/** Whether it compares two films that can surely be laid beside each other: of one size, with the
 * same marks, and neither later than a film may be. */
const isSure = (c: Comparison) => !c.still && !c.marks_changed && c.size_before[0] === c.size_after[0] && c.size_before[1] === c.size_after[1] && withinBudget(c);

/** What a comparison says its films are: their size, length and number of states. */
const before = (c: Comparison) => `${c.size_before.join("x")} ${c.total_before} ${c.states_before}`;
const after = (c: Comparison) => `${c.size_after.join("x")} ${c.total_after} ${c.states_after}`;

/** Whether a changed film shows nothing the base commit did not show by itself. Whatever is
 * missing, unclear, at odds with itself or of another commit than the look's base leaves the film
 * to a person. Never one called flaky, which is said instead. */
export function variesByItself({ look, picture: p }: Shown): boolean {
  const c = p.comparison;
  const varies = p.varies;
  if (!c || p.flaky || p.kind !== "film" || p.change !== "changed") return false;
  // Older evidence names no commit, or lacks a comparison.
  if (varies?.commit !== look.base_commit || !Number.isInteger(varies.run) || varies.run < 0 || !varies.shows || !varies.differs) return false;
  const { shows, differs, films } = varies;
  // Older evidence does not say which files it is of, and a film never differs from itself. That
  // they are the very files is the host's to check, before a page gets it.
  if (!films?.saved || !films.before || !films.after || films.before === films.saved || films.before === films.after) return false;
  return (
    [c, shows, differs].every(isSure) &&
    before(differs) === before(c) &&
    after(differs) === before(shows) &&
    after(shows) === after(c) &&
    shows.verdict !== "changed" &&
    shows.moments.length === 0 &&
    shows.pairs.every((p) => p.px === 0) &&
    c.verdict === "changed" &&
    differs.verdict === "changed" &&
    c.moments.length > 0 &&
    c.moments.every((m) => differs.moments.some((v) => covers(v, m)))
  );
}
