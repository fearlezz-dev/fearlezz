// A section not yet filled in, drawn as a technical drawing draws what is not there yet: its
// real shape in hidden lines (dashed, soft), so a person sees what will appear. Each ghost is
// the shape its section takes with data: rows with a mark at their end and maybe a trend,
// lanes on a scale, bars on a base line, or the whole page in miniature. A `Fill` sets the one
// sentence (and the one action) on it.

import { type JSX, Show } from "solid-js";
import { type Layer, Sketch, type Size, type Stroke } from "./draw/Sketch";
import { type Rng, box, ln, seg } from "./draw/pencil";
import "./ghost.css";

/** A hidden line's dashes for a path about `length` pixels long: the path is one unit long to
 * the browser, so its dashes are fractions of it. */
const dashes = (length: number) => {
  const l = Math.max(length, 1);
  return `${(5 / l).toFixed(4)} ${(4 / l).toFixed(4)}`;
};

const SOFT = "var(--soft)";

/** A dashed line from one point to another. */
function line(r: Rng, x1: number, y1: number, x2: number, y2: number): Stroke {
  return { d: ln(r, x1, y1, x2, y2, 0.4), width: 1.2, color: SOFT, dash: dashes(Math.hypot(x2 - x1, y2 - y1)) };
}

/** A dashed box. */
function frame(r: Rng, x: number, y: number, w: number, h: number): Stroke {
  return { d: box(r, x, y, w, h, 1.5, 0.4), width: 1.2, color: SOFT, dash: dashes(2 * (w + h)) };
}

/** A dashed wave, as a trend line not yet measured. */
function wave(r: Rng, x: number, y: number, w: number, lift: number): Stroke {
  const n = 6;
  let d = `M${x.toFixed(1)} ${y.toFixed(1)}`;
  for (let k = 1; k <= n; k++) d += seg(r, x + ((k - 1) * w) / n, y + (k % 2 ? lift : -lift), x + (k * w) / n, y + (k % 2 ? -lift : lift), 0.3);
  return { d, width: 1.2, color: SOFT, dash: dashes(w * 1.2) };
}

/** How wide each row's name runs, so the rows read as a list of differing lines. */
const NAMES = [0.34, 0.26, 0.42, 0.3, 0.22];

/** How tall a ghost row is, as tall as a filled one. */
const ROW = 36;

/** Rows of a list: a name and the word or mark where it stands (a work, a release, a flaky
 * test), with a trend before it where there is room (a check). */
export function GhostRows(props: { rows: number; trend?: boolean }) {
  const draw = ({ w }: Size, r: Rng): Layer[] => {
    const strokes: Stroke[] = [];
    for (let i = 0; i < props.rows; i++) {
      const mid = i * ROW + ROW / 2;
      strokes.push(line(r, 0, mid, w * NAMES[i % NAMES.length]!, mid));
      strokes.push(frame(r, w - 64, mid - 9, 64, 18));
      if (props.trend && w > 420) strokes.push(wave(r, w - 230, mid, 132, 4));
      if (i > 0) strokes.push(line(r, 0, i * ROW, w, i * ROW));
    }
    return [{ strokes }];
  };
  return (
    <div class="gh-shape" style={{ height: `${props.rows * ROW}px` }} aria-hidden="true">
      <Sketch pad={4} seed={`rows-${props.rows}-${props.trend ? "t" : "n"}`} draw={draw} />
    </div>
  );
}

/** Where each lane's checks sit, from 0 to 1 of the run: a few lanes of differing lengths. */
const LANES = [
  [
    [0.02, 0.18],
    [0.2, 0.55],
  ],
  [[0.05, 0.8]],
  [
    [0.12, 0.3],
    [0.32, 0.92],
  ],
];

/** Lanes on one time scale, as how a run spends its time draws them: a name, its checks' boxes,
 * and the scale bar under them. */
export function GhostLanes() {
  const LANE = 46;
  const draw = ({ w, h }: Size, r: Rng): Layer[] => {
    const name = Math.min(92, w * 0.22);
    const track = w - name;
    const strokes: Stroke[] = [];
    LANES.forEach((checks, i) => {
      const top = i * LANE + 8;
      strokes.push(line(r, 0, top + 15, name * 0.55, top + 15));
      for (const [from, to] of checks) strokes.push(frame(r, name + from! * track, top, (to! - from!) * track, 30));
      if (i > 0) strokes.push(line(r, 0, i * LANE, w, i * LANE));
    });
    const bar = h - 12;
    strokes.push(frame(r, name, bar, track, 7));
    for (let k = 1; k < 8; k++) strokes.push(line(r, name + (k * track) / 8, bar, name + (k * track) / 8, bar + 7));
    return [{ strokes }];
  };
  return (
    <div class="gh-shape" style={{ height: `${LANES.length * LANE + 26}px` }} aria-hidden="true">
      <Sketch pad={4} seed="lanes" draw={draw} />
    </div>
  );
}

/** How tall each run's bar may stand, as a share of the plot: mostly passes, a few failures. */
const BARS = [0, 0, 0.5, 0, 0, 0, 0.3, 0, 0, 0, 0, 0.8, 0, 0, 0, 0.4, 0, 0, 0, 0, 0, 0.5, 0, 0];

/** Bars on a base line, one per run, inside `w` by `h` from `x`, `y`. */
function bars(r: Rng, x: number, y: number, w: number, h: number): Stroke[] {
  const col = w / BARS.length;
  const bar = Math.max(2, Math.min(12, col * 0.6));
  const base = y + h;
  const strokes = BARS.map((v, i) => {
    const tall = Math.min(7, h * 0.2) + v * h * 0.8;
    return frame(r, x + i * col + (col - bar) / 2, base - tall, bar, tall);
  });
  strokes.push(line(r, x, base, x + w, base));
  return strokes;
}

/** Health's big numbers as empty cells, then a bar per run on a base line. */
export function GhostBars() {
  const draw = ({ w, h }: Size, r: Rng): Layer[] => {
    const cell = Math.min(80, (w - 40) / 3);
    const strokes = [0, 1, 2].map((i) => frame(r, i * (cell + 20), 2, cell, 34));
    strokes.push(...bars(r, 0, 60, w, h - 62));
    return [{ strokes }];
  };
  return (
    <div class="gh-shape gh-bars" aria-hidden="true">
      <Sketch pad={4} seed="bars" draw={draw} />
    </div>
  );
}

/** The whole repository page in miniature: its five sections as the shapes they take, each
 * under a strip, as a fresh sheet shows what the drawing will hold. */
export function GhostPage() {
  const draw = ({ w }: Size, r: Rng): Layer[] => {
    const strokes: Stroke[] = [];
    const GAP = 12;
    const STRIP = 14;
    let y = 0;
    /** A section's frame and strip, `h` tall inside; gives where its inside starts. */
    const section = (x: number, top: number, sw: number, h: number) => {
      strokes.push(frame(r, x, top, sw, STRIP + h));
      strokes.push(line(r, x, top + STRIP, x + sw, top + STRIP));
      strokes.push(line(r, x + 8, top + STRIP / 2, x + 8 + sw * 0.18, top + STRIP / 2));
      return top + STRIP;
    };
    const rows = (x: number, top: number, sw: number, n: number, trend: boolean) => {
      for (let i = 0; i < n; i++) {
        const mid = top + 10 + i * 16;
        strokes.push(line(r, x + 8, mid, x + 8 + sw * NAMES[i % NAMES.length]! * 0.8, mid));
        strokes.push(frame(r, x + sw - 40, mid - 5, 32, 10));
        if (trend && sw > 260) strokes.push(wave(r, x + sw - 130, mid, 70, 3));
      }
    };
    // 1 open work.
    let at = section(0, y, w, 52);
    rows(0, at, w, 3, false);
    y = at + 52 + GAP;
    // 2 time: lanes and a scale bar.
    at = section(0, y, w, 66);
    const name = Math.min(60, w * 0.18);
    const track = w - name - 16;
    LANES.forEach((checks, i) => {
      const top = at + 6 + i * 16;
      strokes.push(line(r, 8, top + 5, 8 + name * 0.6, top + 5));
      for (const [from, to] of checks) strokes.push(frame(r, name + 8 + from! * track, top, (to! - from!) * track, 11));
    });
    strokes.push(frame(r, name + 8, at + 56, track, 5));
    y = at + 66 + GAP;
    // 3 health and the flaky tests, side by side.
    const left = w > 520 ? (w - GAP) * 0.56 : w;
    at = section(0, y, left, 70);
    for (let i = 0; i < 3; i++) strokes.push(frame(r, 8 + i * 48, at + 6, 38, 16));
    strokes.push(...bars(r, 8, at + 30, left - 16, 32));
    if (left < w) {
      const fx = left + GAP;
      const fw = w - fx;
      section(fx, y, fw, 70);
      rows(fx, at, fw, 3, false);
    }
    y = at + 70 + GAP;
    // 4 checks with their trends.
    at = section(0, y, w, 52);
    rows(0, at, w, 3, true);
    y = at + 52 + GAP;
    // 5 releases.
    at = section(0, y, w, 36);
    rows(0, at, w, 2, false);
    return [{ strokes }];
  };
  return (
    <div class="gh-shape gh-page" aria-hidden="true">
      <Sketch pad={4} seed="page" draw={draw} />
    </div>
  );
}

/** The sentence a ghost carries, and the one action that fills it, set on a patch of sheet so
 * the dashes never run under the words; `icon` comes first, in pen when `pen`. A `status` is
 * said by a screen reader as it changes, as loading is. */
export function Fill(props: { icon: JSX.Element; children: JSX.Element; action?: JSX.Element; pen?: boolean; status?: boolean }) {
  return (
    <p class="gh-fill" classList={{ "is-pen": !!props.pen }} role={props.status ? "status" : undefined} aria-busy={props.status ? "true" : undefined} data-fill>
      <span class="gh-icon">{props.icon}</span>
      <span>{props.children}</span>
      <Show when={props.action}>{props.action}</Show>
    </p>
  );
}

/** A ghost with what fills it set over its middle; without a `fill` it is the shape alone. */
export function Ghost(props: { shape: JSX.Element; fill?: JSX.Element }) {
  return (
    <div class="gh" data-empty>
      {props.shape}
      <Show when={props.fill}>
        <div class="gh-over">{props.fill}</div>
      </Show>
    </div>
  );
}
