// The pencil strokes the landing page draws between its words and its pictures, as paths. A
// stroke with a moment `at` draws in that many seconds after its drawing begins (landing.css).

import type { Stroke } from "../draw/Sketch";
import { type Rng, ln } from "../draw/pencil";

export type Point = readonly [x: number, y: number];

/** A stroke that draws in at `at`. */
export const drawnIn = (at: number, stroke: Stroke): Stroke => ({ ...stroke, cls: "w", i: at });

const said = (p: Point) => p.map((n) => n.toFixed(1)).join(" ");

/** The open head of an arrow that lands on `to` going in the direction `angle`. */
export function head(r: Rng, to: Point, angle: number, at: number, color: string): Stroke[] {
  const [x, y] = to;
  return [0.5, -0.5].map((turn) => drawnIn(at, { d: ln(r, x, y, x - 15 * Math.cos(angle + turn), y - 15 * Math.sin(angle + turn), 0.5), width: 2.6, color }));
}

/** An arrow in pen from `from` to `to`, bent toward `by`: the line, then its head. */
export function arrow(r: Rng, from: Point, by: Point, to: Point, at: number): Stroke[] {
  const line = { d: `M${said(from)} Q${said(by)} ${said(to)}`, width: 2.6, color: "var(--pen)" };
  return [drawnIn(at, line), ...head(r, to, Math.atan2(to[1] - by[1], to[0] - by[0]), at + 0.35, "var(--pen)")];
}

/** A ring drawn in one go around a middle, its end running a little past its start. */
export function ring(r: Rng, [x, y]: Point, wide: number, high: number): string {
  let d = "";
  for (let k = 0; k <= 26; k++) {
    const turn = -2.2 + (k / 24) * Math.PI * 2;
    const grown = 1 + k * 0.0035 + r(-0.02, 0.02);
    d += `${k === 0 ? "M" : "L"}${said([x + Math.cos(turn) * wide * grown, y + Math.sin(turn) * high * grown])}`;
  }
  return d;
}

/** A tick in a square `s` wide, its corner at `x`, `y`. */
export const ticked = (x: number, y: number, s: number) =>
  `M${said([x + s * 0.1, y + s * 0.55])} Q${said([x + s * 0.28, y + s * 0.66])} ${said([x + s * 0.4, y + s * 0.88])} Q${said([x + s * 0.6, y + s * 0.4])} ${said([x + s * 0.94, y + s * 0.12])}`;

/** The two strokes of a cross in a square `s` wide. */
export const crossed = (s: number) => [
  `M${said([s * 0.16, s * 0.16])} Q${said([s * 0.5, s * 0.44])} ${said([s * 0.84, s * 0.86])}`,
  `M${said([s * 0.84, s * 0.14])} Q${said([s * 0.5, s * 0.5])} ${said([s * 0.16, s * 0.84])}`,
];
