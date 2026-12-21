// Lines drawn by hand, as SVG path data. The wobble is baked into each path once: a line is
// split into pieces of about 22px, each a quadratic curve bent a little along the line's
// normal. Never an SVG filter: a filtered stroke that animates made the page crawl. Every
// shape takes the random numbers it bends by from a seeded source, so the same element is
// drawn the same way on every load, which keeps pictures of the page stable.

/** Random numbers in a range, from a seed: the same seed always gives the same numbers. */
export type Rng = (low: number, high: number) => number;

/** A Park and Miller source seeded by `seed`, a word hashed or a number. */
export function seeded(seed: string | number): Rng {
  let state = typeof seed === "number" ? seed : hash(seed);
  state = Math.abs(Math.floor(state)) % 2147483646;
  if (state === 0) state = 1;
  return (low, high) => {
    state = (state * 16807) % 2147483647;
    return low + (state / 2147483647) * (high - low);
  };
}

/** FNV-1a of a word, as a positive number. */
function hash(word: string): number {
  let h = 2166136261;
  for (let i = 0; i < word.length; i++) {
    h ^= word.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

const f = (n: number) => n.toFixed(1);

/** How many pieces a line of `length` is split into. */
const pieces = (length: number) => Math.max(1, Math.round(length / 22));

/** A hand drawn line from one point to another; `j` is how far it wobbles. */
export function ln(r: Rng, x1: number, y1: number, x2: number, y2: number, j = 1): string {
  const len = Math.hypot(x2 - x1, y2 - y1) || 1;
  const nx = -(y2 - y1) / len;
  const ny = (x2 - x1) / len;
  const n = pieces(len);
  const off = () => r(-j, j) * 0.7;
  let o = off();
  let d = `M${f(x1 + nx * o)} ${f(y1 + ny * o)}`;
  for (let k = 1; k <= n; k++) {
    const t = k / n;
    const tm = (k - 0.5) / n;
    const om = off() * 1.4;
    o = k === n ? off() * 0.5 : off();
    d += ` Q${f(x1 + (x2 - x1) * tm + nx * om)} ${f(y1 + (y2 - y1) * tm + ny * om)} ${f(x1 + (x2 - x1) * t + nx * o)} ${f(y1 + (y2 - y1) * t + ny * o)}`;
  }
  return d;
}

/** A bent line on from the current point, for one continuous path (browsers restart dashes at
 * every subpath, so a stroke drawn in as one must be one). */
export function seg(r: Rng, x1: number, y1: number, x2: number, y2: number, j: number): string {
  const len = Math.hypot(x2 - x1, y2 - y1) || 1;
  const nx = -(y2 - y1) / len;
  const ny = (x2 - x1) / len;
  const n = pieces(len);
  let d = "";
  for (let k = 1; k <= n; k++) {
    const t = k / n;
    const tm = (k - 0.5) / n;
    const om = r(-j, j);
    d += ` Q${f(x1 + (x2 - x1) * tm + nx * om)} ${f(y1 + (y2 - y1) * tm + ny * om)} ${f(x1 + (x2 - x1) * t)} ${f(y1 + (y2 - y1) * t)}`;
  }
  return d;
}

/** A pencil box: four lines whose ends run past the corners by about `o`, so they cross. */
export function box(r: Rng, x: number, y: number, w: number, h: number, o: number, j = 1): string {
  return [
    ln(r, x - o, y, x + w + o * 0.6, y, j),
    ln(r, x + w, y - o * 0.6, x + w, y + h + o, j),
    ln(r, x + w + o, y + h, x - o * 0.5, y + h, j),
    ln(r, x, y + h + o * 0.5, x, y - o, j),
  ].join(" ");
}

/** A filled shape a little off a rectangle, the ground of a filled pencil box. */
export function blob(r: Rng, x: number, y: number, w: number, h: number, j: number): string {
  return `M${f(x)} ${f(y)} Q${f(x + w / 2)} ${f(y + r(-j, j))} ${f(x + w)} ${f(y + r(-j, j))} Q${f(x + w + r(-j, j))} ${f(y + h / 2)} ${f(x + w)} ${f(y + h)} Q${f(x + w / 2)} ${f(y + h + r(-j, j))} ${f(x)} ${f(y + h)} Q${f(x + r(-j, j))} ${f(y + h / 2)} ${f(x)} ${f(y)} Z`;
}

/** Corner ticks around a rectangle, `s` long: the quiet mark. */
export function ticks(x: number, y: number, w: number, h: number, s: number): string {
  return `M${x} ${y + s} V${y} H${x + s} M${x + w - s} ${y} H${x + w} V${y + s} M${x + w} ${y + h - s} V${y + h} H${x + w - s} M${x + s} ${y + h} H${x} V${y + h - s}`;
}

/** Hatching: parallel lines at 45 degrees, `gap` apart, cut to the rectangle, one path each so
 * each can draw in after the one before. `flip` leans them the other way. Pieces under 3px are
 * left out, since a stroke that short shows as a dot. */
export function hatch(r: Rng, x: number, y: number, w: number, h: number, gap: number, flip = false, j = 0.5): string[] {
  const out: string[] = [];
  for (let i = -h; i < w; i += gap) {
    let x1 = Math.max(i, 0);
    let x2 = Math.min(i + h, w);
    const y1 = h - (x1 - i);
    const y2 = h - (x2 - i);
    if (Math.hypot(x2 - x1, y2 - y1) < 3) continue;
    if (flip) {
      x1 = w - x1;
      x2 = w - x2;
    }
    out.push(ln(r, x + x1, y + y1, x + x2, y + y2, j));
  }
  return out;
}

/** Pencil shading as one continuous zigzag: leaning strokes joined at their ends, running past
 * the rectangle `w` by `h`, so it needs clipping to it. */
export function zigzag(r: Rng, w: number, h: number, gap: number): string {
  const lean = h * 0.9;
  let x = -lean;
  let d = `M${f(x)} ${f(h)}`;
  let up = true;
  let px = x;
  let py = h;
  while (x < w + gap) {
    const nx = up ? x + lean : x;
    const ny = up ? 0 : h;
    d += seg(r, px, py, nx, ny, 0.35);
    px = nx;
    py = ny;
    const tx = px + gap * 0.5 + r(-0.3, 0.3);
    d += seg(r, px, py, tx, py, 0.2);
    px = tx;
    x = up ? px - lean : px;
    up = !up;
  }
  return d;
}

/** A revision triangle drawn by hand in a `w` by `h` box. */
export function triangle(r: Rng, w: number, h: number): string {
  return [ln(r, w / 2, 1, w - 1, h - 1, 0.7), ln(r, w - 1, h - 1, 0, h - 1.5, 0.7), ln(r, 0, h - 1, w / 2 + 1, 0, 0.7)].join(" ");
}

/** A pencil tick through a `w` by `h` check box, running out past its top right. */
export function tick(w: number, h: number): string {
  return `M2 ${f(h * 0.5)} Q${f(w * 0.3)} ${f(h * 0.7)} ${f(w * 0.4)} ${f(h + 1)} Q${f(w * 0.7)} ${f(h * 0.2)} ${f(w + 5)} -4`;
}

/** A break line across `w` at height `y`: a gentle line with one sharp zigzag at `at`. */
export function breakLine(r: Rng, w: number, y: number, at: number): string {
  return `M0 ${y} Q${f(at / 2)} ${f(y - 1 + r(-1, 1))} ${f(at)} ${y} L${f(at + 7)} ${y - 7} L${f(at + 15)} ${y + 7} L${f(at + 22)} ${y} Q${f(at + 22 + (w - at - 22) / 2)} ${f(y + 1 + r(-1, 1))} ${f(w)} ${y}`;
}
