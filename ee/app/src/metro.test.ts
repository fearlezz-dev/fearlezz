import { describe, expect, test } from "bun:test";

import { AHEAD, LANE, NAMES, STATION_ROOM, TOP, counted, layout, toneOf } from "./metro";
import type { Line, Recent } from "./track";

const DAY = 24 * 60 * 60 * 1000;
const NOW = 1_800_000_000_000;

const line = (effort: number, from: number, to: number | undefined, parts: Line[] = []): Line => ({
  effort,
  title: `effort ${effort}`,
  from,
  began: true,
  ...(to === undefined ? {} : { to }),
  stations: [{ at: from, kind: "started" }],
  parts,
});

const recent = (lines: Line[], days = 30): Recent => ({ now: NOW, days, from: NOW - days * DAY, week: NOW - 7 * DAY, lines });

describe("layout", () => {
  test("the scale runs from the window's start after the names to now before the ahead line", () => {
    const m = layout(recent([line(1, NOW - 30 * DAY, undefined)]), { width: 1000, compact: false });
    expect([m.left, m.right]).toEqual([NAMES, 1000 - AHEAD]);
    expect(m.lanes[0]!.x1).toBe(NAMES);
    expect(m.lanes[0]!.x2).toBe(m.right);
    expect(m.lanes[0]!.done).toBe(false);
    expect(m.week.x1).toBeCloseTo(NAMES + (23 / 30) * (m.right - NAMES));
  });

  test("parts take lanes below and above their effort by turns, and join back where they were done", () => {
    const parts = [line(2, NOW - 20 * DAY, NOW - 10 * DAY), line(3, NOW - 15 * DAY, undefined), line(4, NOW - 5 * DAY, undefined)];
    const m = layout(recent([line(1, NOW - 25 * DAY, undefined, parts), line(5, NOW - 3 * DAY, undefined)]), { width: 1000, compact: false });
    const y = (effort: number) => m.lanes.find((l) => l.effort === effort)!.y;
    // Rows: 3 above, 1 the effort, 2 and 4 below, then 5.
    expect(y(3)).toBe(TOP + LANE / 2);
    expect(y(1)).toBe(TOP + LANE + LANE / 2);
    expect(y(2)).toBe(y(1) + LANE);
    expect(y(4)).toBe(y(1) + 2 * LANE);
    expect(y(5)).toBe(y(4) + LANE);
    expect(m.lanes.map((l) => l.effort)).toEqual([3, 1, 2, 4, 5]);
    const two = m.lanes.find((l) => l.effort === 2)!;
    expect([two.parent, two.parentY, two.done]).toEqual([1, y(1), true]);
    expect(two.x2).toBeCloseTo(NAMES + (20 / 30) * (m.right - NAMES));
    expect(m.height).toBe(TOP + 5 * LANE + 34);
  });

  test("a part of a part sits further out on its side, under the part it is of", () => {
    const deep = line(3, NOW - 4 * DAY, undefined);
    const m = layout(recent([line(1, NOW - 9 * DAY, undefined, [line(2, NOW - 8 * DAY, undefined, [deep])])]), { width: 800, compact: false });
    const three = m.lanes.find((l) => l.effort === 3)!;
    const two = m.lanes.find((l) => l.effort === 2)!;
    expect([three.parent, three.parentY, three.depth]).toEqual([2, two.y, 2]);
    expect(three.y).toBeGreaterThan(two.y);
  });

  test("j and k walk the stations lane by lane, then along each line", () => {
    const a = { ...line(1, NOW - 9 * DAY, undefined), stations: [{ at: NOW - 9 * DAY, kind: "started" as const }, { at: NOW, kind: "working" as const }] };
    const m = layout(recent([a, line(2, NOW - 2 * DAY, undefined)], 7), { width: 800, compact: true });
    expect(m.stations.map((s) => s.key)).toEqual(["1:0", "1:1", "2:0"]);
    expect(m.left).toBe(12);
  });

  test("the day scale ticks every day over a week and every five days over a month", () => {
    const week = layout(recent([], 7), { width: 800, compact: false });
    expect(week.ticks.map((t) => t.label)).toEqual(["7d", "6d", "5d", "4d", "3d", "2d", "1d", "today"]);
    const month = layout(recent([]), { width: 800, compact: false });
    expect(month.ticks.map((t) => t.label)).toEqual(["30d", "25d", "20d", "15d", "10d", "5d", "today"]);
    expect(month.ticks.at(-1)!.x).toBe(month.right);
  });
});

describe("room", () => {
  test("stations closer than their own size move apart, back from now, so none hides another", () => {
    const close = { ...line(1, NOW - 9 * DAY, NOW - 3 * 60 * 60 * 1000), stations: [{ at: NOW - 9 * DAY, kind: "started" as const }, { at: NOW - 4 * 60 * 60 * 1000, kind: "merged" as const }, { at: NOW - 3 * 60 * 60 * 1000, kind: "landed" as const }] };
    const m = layout(recent([close]), { width: 900, compact: false });
    const [, merged, landed] = m.lanes[0]!.stations;
    expect(landed!.x - merged!.x).toBeGreaterThanOrEqual(STATION_ROOM);
    expect(landed!.x).toBeLessThanOrEqual(m.right);
  });

  test("on a phone a name sits above its line, after a part's branch, and moves left to fit before the edge", () => {
    const late = { ...line(2, NOW - DAY, undefined), title: "Release 0.9.1 with its notes" };
    const m = layout(recent([line(1, NOW - 20 * DAY, undefined, [line(3, NOW - 18 * DAY, undefined)]), late]), { width: 360, compact: true });
    const name = (effort: number) => m.lanes.find((l) => l.effort === effort)!.name;
    expect(name(3).x).toBeGreaterThan(m.lanes.find((l) => l.effort === 3)!.x1);
    expect(name(2).x + name(2).width).toBeLessThanOrEqual(360);
    expect(name(2).width).toBeGreaterThan(100);
  });
});

describe("fading", () => {
  test("an open line is full strength; a done one fades from its own close date, a part by its own", () => {
    const m = layout(recent([line(1, NOW - 20 * DAY, NOW - 15 * DAY, [line(2, NOW - 19 * DAY, NOW - DAY)]), line(3, NOW - DAY, undefined)]), { width: 900, compact: false });
    const o = (effort: number) => m.lanes.find((l) => l.effort === effort)!.opacity;
    expect(o(3)).toBe(1);
    expect(o(2)).toBeGreaterThan(o(1));
    expect(o(2)).toBeLessThan(1);
    expect(o(1)).toBeGreaterThanOrEqual(0.35);
  });
});

describe("stations", () => {
  test("proof, merge and done are ok, an ask is pen, a start ink, at work now left open", () => {
    expect(["proved", "merged", "landed", "needs_you", "started", "pull_opened", "working"].map((k) => toneOf(k as never))).toEqual(["ok", "ok", "ok", "pen", "ink", "ink", "open"]);
  });

  test("counts every effort shown, parts and all", () => {
    expect(counted(recent([line(1, NOW, undefined, [line(2, NOW, undefined)]), line(3, NOW, undefined)]))).toBe(3);
  });
});
