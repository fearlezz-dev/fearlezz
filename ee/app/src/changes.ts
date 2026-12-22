// Review in two passes. First the changes: pictures of one check that one look answers for,
// since all that changed on the others changed the same on the first, judged as one, the biggest
// first. Then the rest, alone, in the order the tool took them (screen, state, then its
// variants). A person may split a picture off a change when it does not belong, and it joins
// the rest.

import { type Shown, isFilm, screensOf } from "./pictures";
import type { Box } from "./pictures";
import type { Run } from "./proof";
import { toLookAt } from "./review";

/** Pictures a person judges at once. */
export type Change = {
  /** The check and all that changed on the first picture: the same change across runs. */
  key: string;
  check: string;
  /** The picture to look at first, on which most changed, then those on which only some of that
   * changed, in the order the tool took them. */
  members: Shown[];
};

/** The two passes: the changes, then the rest. */
export type Pass = "changes" | "rest";

/** All that changed on a changed still, as the proof model's `same_change` reads it: a word for
 * each spot, the same word for exactly the same change. None for a picture that joins no
 * change: a film, a still that is not changed or whose marks changed, a flaky one, and one from
 * a CLI that did not say it, whose colour keys alone could hide a change. */
function wordsOf(p: Shown): string[] {
  const c = p.picture.comparison;
  if (!c || !c.still || c.verdict !== "changed" || isFilm(p.picture) || !toLookAt(p)) return [];
  return (c.spots ?? []).map((s) => s.change);
}

/** Whether who looked at `seen` has seen all that changed on `other`, as often as it is there
 * (the proof model's `Comparison::shows`). */
export function shows(seen: Shown, other: Shown): boolean {
  const [has, needs] = [wordsOf(seen), wordsOf(other)];
  const times = (words: string[], word: string) => words.filter((w) => w === word).length;
  return seen.check === other.check && has.length > 0 && needs.length > 0 && needs.every((w) => times(has, w) >= times(needs, w));
}

/** Of a change's `members`, those a yes on `seen` answers for: itself first, then each on which
 * nothing changed that `seen` does not show. On the first picture of a change, all of them. */
export function answeredBy(seen: Shown, members: Shown[]): Shown[] {
  return [seen, ...members.filter((m) => m.key !== seen.key && shows(seen, m))];
}

/** Of a change's `members`, those on which exactly the same changed as on `seen`, itself first:
 * a note about it is about each of them. */
export function alikeOf(seen: Shown, members: Shown[]): Shown[] {
  return answeredBy(seen, members).filter((m) => m.key === seen.key || shows(m, seen));
}

/** The changes among `pictures`, `apart` (keys of pictures split off) left out, two pictures or
 * more, the biggest first and otherwise in the order the tool took their first picture. A missed
 * change only costs time; a wrong one would hide a picture, so nothing looser joins. */
export function changesOf(run: Run, pictures: Shown[], apart: ReadonlySet<string>): Change[] {
  const took = tookOrder(run, pictures).filter((p) => !apart.has(p.key) && wordsOf(p).length);
  const at = new Map(took.map((p, i) => [p.key, i]));
  // Sort is stable, so of two on which as much changed the first is looked at.
  let left = [...took].sort((a, b) => wordsOf(b).length - wordsOf(a).length);
  const changes: Change[] = [];
  for (let first = left[0]; first; first = left[0]) {
    const seen = first;
    const others = left.filter((p) => p !== seen && shows(seen, p));
    const held = new Set([seen, ...others]);
    left = left.filter((p) => !held.has(p));
    others.sort((a, b) => at.get(a.key)! - at.get(b.key)!);
    if (others.length) changes.push({ key: `${seen.check}\0${wordsOf(seen).sort().join(" ")}`, check: seen.check, members: [seen, ...others] });
  }
  return changes.sort((a, b) => b.members.length - a.members.length || at.get(a.members[0]!.key)! - at.get(b.members[0]!.key)!);
}

/** The pictures no change holds, in the tool's order: screen by screen as it took them, a
 * screen's states apart, each screen's variants together (films first, light before dark). */
export function restOf(run: Run, pictures: Shown[], changes: Change[]): Shown[] {
  const held = new Set(changes.flatMap((c) => c.members.map((m) => m.key)));
  return screensOf(tookOrder(run, pictures).filter((p) => !held.has(p.key))).flatMap((s) => s.variants);
}

/** `pictures` in the order the run's checks took them: each check's look as it lists them. */
function tookOrder(run: Run, pictures: Shown[]): Shown[] {
  const at = new Map<string, number>();
  for (const check of run.checks) for (const item of check.look?.items ?? []) at.set(`${check.id}/${item.name}`, at.size);
  return [...pictures].sort((a, b) => (at.get(a.key) ?? 0) - (at.get(b.key) ?? 0));
}

/** Room kept around a changed spot, in pixels of the picture. */
const ROOM = 16;

/** Where a picture of a change changed: the box around its parts, with some room, kept on the
 * picture; none when it has no parts. */
export function spotOf(p: Shown): Box | undefined {
  const c = p.picture.comparison;
  const parts = c?.parts ?? [];
  if (!c || !parts.length) return undefined;
  const [w, h] = c.size_after;
  const x0 = Math.min(...parts.map((q) => q.box[0]));
  const y0 = Math.min(...parts.map((q) => q.box[1]));
  const x1 = Math.max(...parts.map((q) => q.box[2]));
  const y1 = Math.max(...parts.map((q) => q.box[3]));
  return [Math.max(0, x0 - ROOM), Math.max(0, y0 - ROOM), Math.min(w, x1 + ROOM), Math.min(h, y1 + ROOM)];
}
