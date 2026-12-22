// Review in two passes. First the changes: pictures of one check that one look answers for,
// since all that changed on the others changed the same on the first, judged as one, the biggest
// first. Then the rest, alone, in the order the tool took them (screen, state, then its
// variants). A person may split a picture off a change when it does not belong, and it joins
// the rest.

import { type Shown, isFilm, screensOf } from "./pictures";
import type { Box } from "./pictures";
import type { Run, Spot } from "./proof";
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

/** The spots of a changed still: each by its word (the same for exactly the same change) and the
 * places it is at. */
type Laid = { spots: { change: string; x: number; y: number }[]; at: Map<string, Set<number>> };

/** A place as one number, for the sets of places. */
const place = (x: number, y: number) => x * 1_000_000 + y;

/** What was read of a comparison's spots, which never change: a step through a large change asks
 * for those of all its pictures. */
const read = new WeakMap<Spot[], Laid | undefined>();

/** All that changed on a changed still. None for a picture that joins no change: a film, a still
 * that is not changed or whose marks changed, a flaky one, and one from a CLI that did not say
 * it, whose colour keys alone could hide a change. */
function laid(p: Shown): Laid | undefined {
  const c = p.picture.comparison;
  if (!c || !c.still || c.verdict !== "changed" || isFilm(p.picture) || !toLookAt(p) || !c.spots?.length) return undefined;
  if (!read.has(c.spots)) read.set(c.spots, readSpots(c.spots));
  return read.get(c.spots);
}

function readSpots(all: Spot[]): Laid | undefined {
  const spots: Laid["spots"] = [];
  const at: Laid["at"] = new Map();
  for (const { change, boxes } of all) {
    const [first] = boxes;
    if (!first) return undefined;
    const [x, y] = first;
    spots.push({ change, x, y });
    at.set(change, (at.get(change) ?? new Set()).add(place(x, y)));
  }
  return { spots, at };
}

/** Whether all that changed on `other` changed the same on `seen` and lies the same to each other
 * there, so who looked at `seen` has seen it (the proof model's `Comparison::shows`). */
function holds(seen: Laid, other: Laid): boolean {
  const [first] = other.spots;
  if (!first || other.spots.length > seen.spots.length) return false;
  for (const change of other.at.keys()) if (!seen.at.has(change)) return false;
  // Every spot moved by the same distance, tried at each place the first one is.
  return seen.spots.some((to) => {
    if (to.change !== first.change) return false;
    const [dx, dy] = [to.x - first.x, to.y - first.y];
    return other.spots.every((s) => seen.at.get(s.change)!.has(place(s.x + dx, s.y + dy)));
  });
}

/** Whether who looked at `seen` has seen all that changed on `other`, a picture of its check. */
export function shows(seen: Shown, other: Shown): boolean {
  const [a, b] = [laid(seen), laid(other)];
  return seen.check === other.check && !!a && !!b && holds(a, b);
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
  const took = tookOrder(run, pictures).flatMap((p, at) => {
    const spots = apart.has(p.key) ? undefined : laid(p);
    return spots ? [{ p, at, spots }] : [];
  });
  // Sort is stable, so of two on which as much changed the first is looked at.
  let left = [...took].sort((a, b) => b.spots.spots.length - a.spots.spots.length);
  const changes: { at: number; change: Change }[] = [];
  for (let first = left[0]; first; first = left[0]) {
    const seen = first;
    const others = left.filter((o) => o !== seen && o.p.check === seen.p.check && holds(seen.spots, o.spots));
    const held = new Set([seen, ...others]);
    left = left.filter((o) => !held.has(o));
    if (!others.length) continue;
    others.sort((a, b) => a.at - b.at);
    const words = seen.spots.spots.map((s) => s.change).sort().join(" ");
    changes.push({ at: seen.at, change: { key: `${seen.p.check}\0${words}`, check: seen.p.check, members: [seen, ...others].map((o) => o.p) } });
  }
  return changes.sort((a, b) => b.change.members.length - a.change.members.length || a.at - b.at).map((c) => c.change);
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
