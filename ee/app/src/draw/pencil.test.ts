import { describe, expect, test } from "bun:test";
import { box, hatch, ln, seeded, zigzag } from "./pencil";

describe("seeded", () => {
  test("the same seed gives the same drawing, so stills hold", () => {
    expect(box(seeded("Allow"), 0, 0, 80, 30, 4)).toBe(box(seeded("Allow"), 0, 0, 80, 30, 4));
    expect(box(seeded("Allow"), 0, 0, 80, 30, 4)).not.toBe(box(seeded("Deny"), 0, 0, 80, 30, 4));
  });

  test("a zero seed still draws", () => {
    expect(ln(seeded(0), 0, 0, 10, 0)).not.toContain("NaN");
  });
});

describe("ln", () => {
  test("splits a line into pieces of about 22px, each a curve", () => {
    expect(ln(seeded(1), 0, 0, 110, 0).match(/Q/g)).toHaveLength(5);
    expect(ln(seeded(1), 0, 0, 5, 0).match(/Q/g)).toHaveLength(1);
  });

  test("wobbles across the line, never along it beyond the ends", () => {
    const xs = [...ln(seeded(3), 0, 0, 100, 0, 1).matchAll(/(-?\d+\.\d) (-?\d+\.\d)/g)].map((m) => Number(m[1]));
    expect(Math.min(...xs)).toBeGreaterThanOrEqual(0);
    expect(Math.max(...xs)).toBeLessThanOrEqual(100);
  });
});

describe("hatch", () => {
  test("leaves out pieces too short to show as more than a dot", () => {
    const lines = hatch(seeded(2), 0, 0, 40, 20, 3);
    for (const d of lines) {
      const [x1, y1] = d.slice(1).split(" ").map(Number);
      const end = d.trim().split(" ").slice(-2).map(Number);
      expect(Math.hypot(end[0]! - x1!, end[1]! - y1!)).toBeGreaterThan(2);
    }
  });
});

describe("zigzag", () => {
  test("is one continuous path, so it draws in stroke after stroke", () => {
    expect(zigzag(seeded(4), 120, 16, 6.5).match(/M/g)).toHaveLength(1);
  });
});
