// Where letters come to rest when they fall out of a form: a heap on a floor. Each rolls to the
// lowest spot near where it lands, so they pile up instead of lying through each other.

import type { Rng } from "../draw/pencil";

/** A letter at rest: its middle, up from the floor, and how far it has turned, in degrees. */
export type Rest = { x: number; up: number; turn: number };

/** Rests `count` letters of `size` on a floor between `from` and `to`, highest in the middle. */
export function heap(r: Rng, count: number, size: number, from: number, to: number): Rest[] {
  const at: Rest[] = [];
  const reach = size * 0.72;
  const upAt = (x: number) => at.reduce((up, other) => (Math.abs(other.x - x) < reach ? Math.max(up, other.up + size * 0.68) : up), size * 0.42);
  for (let k = 0; k < count; k++) {
    const lands = from + ((r(0, 1) + r(0, 1) + r(0, 1)) / 3) * (to - from);
    let x = lands;
    for (const step of [-1, -0.5, 0.5, 1]) {
      const near = Math.min(to, Math.max(from, lands + step * size));
      if (upAt(near) < upAt(x)) x = near;
    }
    at.push({ x, up: upAt(x), turn: r(-75, 75) });
  }
  return at;
}
