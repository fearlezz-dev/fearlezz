// The story the landing page tells as it scrolls, frame by frame: the board of agents, S asks
// one and it answers, its proof, its pictures, it needs you, then you sign off and it merges.
// Where the story stands is one number, `p`, in frames: 2.5 is halfway through the proof's
// scroll. Every motion is a window of one frame's scroll and runs only in the first `MOTION` of
// it, so each frame rests whole before the next begins; the page snaps onto that rest.

export const FRAMES = ["board", "ask", "proof", "pictures", "needs", "merged"] as const;
export type Frame = (typeof FRAMES)[number];

/** The last frame's place. */
export const LAST = FRAMES.length - 1;

/** The share of a frame's scroll its motion runs in. */
export const MOTION = 0.8;

/** Where frame `i` rests, in frames: the first at the top, each other once its motion is done. */
export const restOf = (i: number) => (i === 0 ? 0 : i + 0.82);

/** How long a headline takes to fade, in frames: the next fades in as this one fades out. */
export const FADE = 0.12;

/** The frame whose headline shows at `p`: the next takes over halfway through their crossfade. */
export const shownAt = (p: number) => Math.max(0, Math.min(LAST, Math.floor(p + FADE / 2)));

/** Where a story without motion draws `p`: its frame, whole, before its headline fades. */
export const whole = (p: number) => shownAt(p) + 0.85;

/** A motion: frame `frame`, from `from` to `to` of the part of its scroll motion runs in. */
export type Window = readonly [frame: number, from: number, to: number];

const clamp = (v: number) => Math.max(0, Math.min(1, v));

/** Slow in and out, so a motion starts and lands softly. */
const ease = (t: number) => (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2);

/** How far `w` has run at `p`, eased, from 0 to 1. */
export function along(p: number, [frame, from, to]: Window): number {
  return ease(clamp((p - frame - from * MOTION) / ((to - from) * MOTION)));
}

/** How far `w` has run at `p`, straight, from 0 to 1. */
export function straight(p: number, [frame, from, to]: Window): number {
  return clamp((p - frame - from * MOTION) / ((to - from) * MOTION));
}

/** The `k`th of `n` equal parts of `w`, for strokes drawn in one after another. */
export function part(w: Window, k: number, n: number): Window {
  const step = (w[2] - w[1]) / n;
  return [w[0], w[1] + step * k, w[1] + step * (k + 1)];
}

/** How much a headline shows at `p`: it crossfades with the next over the end of its frame. */
export function headline(p: number, i: number): number {
  const fadeIn = i === 0 ? 1 : clamp((p - (i - FADE)) / FADE);
  const fadeOut = i === LAST ? 1 : clamp((i + 1 - p) / FADE);
  return Math.min(fadeIn, fadeOut);
}

/** A press that lands and lifts: 0 at rest, 1 fully pressed. */
export function press(p: number, w: Window): number {
  const half: Window = [w[0], w[1], (w[1] + w[2]) / 2];
  const back: Window = [w[0], (w[1] + w[2]) / 2, w[2]];
  return straight(p, half) - straight(p, back);
}

/** Overshoot that settles, for a stamp that thumps down. */
export function thump(t: number): number {
  const c1 = 1.9;
  return 1 + (c1 + 1) * (t - 1) ** 3 + c1 * (t - 1) ** 2;
}
