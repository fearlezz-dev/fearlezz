// Review in two passes. First the changes: pictures of one check that show exactly the same
// change, judged and noted as one, the biggest first. Then the rest, alone, in the order the
// tool took them (screen, state, then its variants). A person may split a picture off a change
// when it does not belong, and it joins the rest.

import { type Shown, isFilm, screensOf } from "./pictures";
import type { Box } from "./pictures";
import type { Run } from "./proof";
import { toLookAt } from "./review";

/** One change many pictures show: what a person judges and notes once. */
export type Change = {
  /** The check and the change's word: the same change across runs. */
  key: string;
  check: string;
  /** Its pictures, in the order the tool took them. */
  members: Shown[];
};

/** The two passes: the changes, then the rest. */
export type Pass = "changes" | "rest";

/** A changed still's whole change as one word, as the proof model's `same_change` compares it:
 * the hash of every changed spot's exact pixels and how the spots lie to each other. None for a
 * picture that joins no change: a film, a still that is not changed or whose marks changed, a
 * flaky one, and one from a CLI that did not say it, whose colour keys alone could hide a
 * change. */
export function changeOf(p: Shown): string | undefined {
  const c = p.picture.comparison;
  if (!c || !c.still || c.verdict !== "changed" || isFilm(p.picture) || !toLookAt(p)) return undefined;
  return c.change ?? undefined;
}

/** The changes among `pictures`, `apart` (keys of pictures split off) left out: pictures of one
 * check whose change is exactly the same, two or more, the biggest first and otherwise in the
 * order the tool took their first picture. A missed change only costs time; a wrong one would
 * hide a picture, so nothing looser joins. */
export function changesOf(run: Run, pictures: Shown[], apart: ReadonlySet<string>): Change[] {
  const byKey = new Map<string, Change>();
  for (const p of tookOrder(run, pictures)) {
    const change = apart.has(p.key) ? undefined : changeOf(p);
    if (!change) continue;
    const key = `${p.check}\0${change}`;
    const known = byKey.get(key);
    if (known) known.members.push(p);
    else byKey.set(key, { key, check: p.check, members: [p] });
  }
  // Sort is stable, so changes of one size keep the tool's order.
  return [...byKey.values()].filter((c) => c.members.length > 1).sort((a, b) => b.members.length - a.members.length);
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
