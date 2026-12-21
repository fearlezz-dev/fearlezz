// Where Recent's pencil metro puts things: each effort's line in a lane of its own, its parts
// in lanes beside it (above and below by turns for an effort at the top, further out on their
// side for a part of a part), each station at its time along the line, the boxes of this week
// and of now, and the day scale. Pure, so its tests read the same layout the page draws.

import type { Line, Recent, Station, StationKind } from "./track";

const DAY = 24 * 60 * 60 * 1000;

/** How the metro is drawn: its width, where the line's names go, and its spacing. */
export type Frame = {
  width: number;
  /** On a phone each line's name sits above its line, not in a column on its left. */
  compact: boolean;
};

/** The name column's width on a wide screen, the room kept after now for the ahead line, the
 * height of a lane and the room above the first one and below the last for the boxes. */
export const NAMES = 210;
export const AHEAD = 44;
export const LANE = 34;
export const COMPACT_LANE = 46;
export const TOP = 30;
export const SCALE = 34;
/** The least room between two stations on a line, a little more than one is wide. */
export const STATION_ROOM = 13;
/** How far a part's line bends off its effort's before it runs on. */
export const BEND = 14;

/** One effort's or part's line as drawn. */
export type Lane = {
  effort: number;
  title: string;
  /** Its parent's effort, for a part. */
  parent?: number;
  /** How many effort lines it is under: 0 at the top. */
  depth: number;
  /** Its line's height; where its parent's is, for a part. */
  y: number;
  parentY?: number;
  /** Where it starts and ends along the scale: it branches off at `x1` when it began in the
   * window, and joins back at `x2` once done. */
  x1: number;
  x2: number;
  began: boolean;
  done: boolean;
  /** Where its name goes: in the column on the left, or on a phone above its line. */
  name: { x: number; width: number };
  /** How strong it is drawn: full while open; once done it fades from its own close date over
   * the window, to a floor that stays readable. */
  opacity: number;
  /** Its stations along it. */
  stations: Spot[];
};

/** A station as drawn. */
export type Spot = Station & { key: string; effort: number; x: number; y: number };

/** The metro: its height, its lanes top to bottom, every station in reading order (lane by
 * lane, then along the line) for j and k, the boxes and the scale. */
export type Metro = {
  width: number;
  height: number;
  /** Where the scale runs: the window's start to now. */
  left: number;
  right: number;
  lanes: Lane[];
  stations: Spot[];
  week: { x1: number; x2: number };
  now: { x1: number; x2: number };
  ticks: { x: number; label: string }[];
};

/** Lays out `recent` in `frame`. */
export function layout(recent: Recent, frame: Frame): Metro {
  const left = frame.compact ? 12 : NAMES;
  const right = Math.max(left + 40, frame.width - AHEAD);
  const span = Math.max(1, recent.now - recent.from);
  const xOf = (at: number) => left + ((Math.min(Math.max(at, recent.from), recent.now) - recent.from) / span) * (right - left);
  const lane = frame.compact ? COMPACT_LANE : LANE;
  const lanes: Lane[] = [];
  let row = 0;
  for (const line of recent.lines) {
    // Rows taken above and below the effort's own line, filled by its parts.
    const above: Line[][] = [];
    const below: Line[][] = [];
    line.parts.forEach((part, i) => (i % 2 === 0 ? below : above).push(stack(part)));
    const up = above.reduce((n, s) => n + s.length, 0);
    const own = row + up;
    const place = (l: Line, at: number, depth: number, parent: Lane | undefined) => {
      const y = TOP + at * lane + lane / 2;
      const drawn: Lane = {
        effort: l.effort,
        title: l.title,
        ...(parent ? { parent: parent.effort, parentY: parent.y } : {}),
        depth,
        y,
        x1: xOf(l.from),
        x2: l.to == null ? right : xOf(l.to),
        began: l.began,
        done: l.to != null,
        opacity: l.to == null ? 1 : faded(recent.now - l.to, span),
        name: { x: 0, width: 0 },
        stations: [],
      };
      drawn.name = named(drawn, l.title, frame);
      drawn.stations = apart(l.stations.map((s, i) => ({ ...s, key: `${l.effort}:${i}`, effort: l.effort, x: xOf(s.at), y })), left);
      lanes.push(drawn);
      return drawn;
    };
    const top = place(line, own, 0, undefined);
    // Above, the first part sits next to its effort's line and each further one further out.
    let at = own;
    for (const parts of above) {
      for (const [i, part] of parts.entries()) place(part, at - 1 - i, depth(part, line), i === 0 ? top : lanes.find((l) => l.effort === parentOf(parts, i))!);
      at -= parts.length;
    }
    at = own;
    for (const parts of below) {
      for (const [i, part] of parts.entries()) place(part, at + 1 + i, depth(part, line), i === 0 ? top : lanes.find((l) => l.effort === parentOf(parts, i))!);
      at += parts.length;
    }
    row = at + 1;
  }
  lanes.sort((a, b) => a.y - b.y);
  const height = TOP + row * lane + SCALE;
  const stations = lanes.flatMap((l) => l.stations);
  return {
    width: frame.width,
    height,
    left,
    right,
    lanes,
    stations,
    week: { x1: xOf(recent.week), x2: right },
    now: { x1: xOf(recent.now - DAY / 2), x2: right + 10 },
    ticks: ticks(recent, xOf),
  };
}

/** Where `lane`'s name `title` goes: on a wide screen in the column on the left, a part's a
 * little in; on a phone above its line, after a part's branch, moved left so it ends before the
 * edge, at its own width (about 8px a letter of its bold small type) or what room is left. */
function named(lane: Lane, title: string, frame: Frame): { x: number; width: number } {
  if (!frame.compact) return { x: 6 + lane.depth * 12, width: NAMES - 18 - lane.depth * 12 };
  const wanted = title.length * 8 + 10;
  const start = lane.x1 + (lane.parentY !== undefined && lane.began ? BEND + 2 : 0);
  const width = Math.min(wanted, frame.width - 8);
  return { x: Math.max(4, Math.min(start, frame.width - 4 - width)), width };
}

/** `spots` along one line moved apart so each has `STATION_ROOM` before the next: from the
 * newest back, since none may pass now, and never before `left`. */
function apart(spots: Spot[], left: number): Spot[] {
  const out = [...spots].sort((a, b) => a.x - b.x);
  for (let i = out.length - 2; i >= 0; i--) {
    const next = out[i + 1]!;
    if (next.x - out[i]!.x < STATION_ROOM) out[i] = { ...out[i]!, x: Math.max(left, next.x - STATION_ROOM) };
  }
  return out;
}

/** How strong a line done `ago` milliseconds before now is drawn, over a window `span` long. */
function faded(ago: number, span: number): number {
  return Math.max(0.35, 0.8 - 0.45 * Math.min(1, Math.max(0, ago) / span));
}

/** A part and its own parts, outward: the part first, then each part of it after it. */
function stack(part: Line): Line[] {
  return [part, ...part.parts.flatMap(stack)];
}

/** The effort a part in `parts` (a stack) at `i` is part of: the nearest before it that holds
 * it. */
function parentOf(parts: Line[], i: number): number {
  const id = parts[i]!.effort;
  for (let k = i - 1; k >= 0; k--) if (parts[k]!.parts.some((p) => p.effort === id)) return parts[k]!.effort;
  return parts[0]!.effort;
}

/** How deep `part` is under `top`. */
function depth(part: Line, top: Line): number {
  const find = (l: Line, d: number): number => (l.effort === part.effort ? d : Math.max(0, ...l.parts.map((p) => find(p, d + 1))));
  return find(top, 0);
}

/** The day scale: a tick every day over a week, every five days over longer, each labelled by
 * how many days ago, the last "today". */
function ticks(recent: Recent, xOf: (at: number) => number): { x: number; label: string }[] {
  const step = recent.days <= 7 ? 1 : 5;
  const out: { x: number; label: string }[] = [];
  for (let d = recent.days; d >= 0; d -= step) out.push({ x: xOf(recent.now - d * DAY), label: d === 0 ? "today" : `${d}d` });
  if (out.at(-1)?.label !== "today") out.push({ x: xOf(recent.now), label: "today" });
  return out;
}

/** What a station says, in a few words. */
export const KIND_WORDS: Record<StationKind, string> = {
  started: "Started",
  pull_opened: "Pull request opened",
  proved: "Proof passed",
  needs_you: "Needed you",
  merged: "Merged",
  landed: "Done",
  working: "Working now",
};

/** How a station is drawn: shaded in ok for what proved good, in pen for what needs a person,
 * in ink for a start, and left open for at work now. */
export type Tone = "ok" | "pen" | "ink" | "open";

export function toneOf(kind: StationKind): Tone {
  if (kind === "proved" || kind === "merged" || kind === "landed") return "ok";
  if (kind === "needs_you") return "pen";
  if (kind === "working") return "open";
  return "ink";
}

/** How many efforts Recent shows, parts and all. */
export function counted(recent: Recent): number {
  const count = (l: Line): number => 1 + l.parts.reduce((n, p) => n + count(p), 0);
  return recent.lines.reduce((n, l) => n + count(l), 0);
}
