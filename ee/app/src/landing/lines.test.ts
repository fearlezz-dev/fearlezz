import { expect, test } from "bun:test";
import { seeded } from "../draw/pencil";
import { arrow, ring } from "./lines";

const numbers = (d: string) => (d.match(/-?\d+\.\d+/g) ?? []).map(Number);

test("an arrow runs from its first point to its last, and its head draws after its line", () => {
  const [line, ...barbs] = arrow(seeded("a"), [10, 20], [50, 0], [90, 40], 1);
  expect(numbers(line!.d)).toEqual([10, 20, 50, 0, 90, 40]);
  expect(barbs).toHaveLength(2);
  for (const barb of barbs) {
    expect(barb.i!).toBeGreaterThan(line!.i!);
    // Each barb leaves the tip, back toward where the arrow came from.
    const [x, y] = numbers(barb.d);
    expect(Math.hypot(x! - 90, y! - 40)).toBeLessThan(2);
    const [endX, endY] = numbers(barb.d).slice(-2);
    expect(Math.hypot(endX! - 50, endY!)).toBeLessThan(Math.hypot(90 - 50, 40));
  }
});

test("a ring goes all the way around what it marks", () => {
  const at = numbers(ring(seeded("r"), [100, 100], 60, 30));
  const xs = at.filter((_, i) => i % 2 === 0);
  const ys = at.filter((_, i) => i % 2 === 1);
  expect(Math.min(...xs)).toBeLessThan(44);
  expect(Math.max(...xs)).toBeGreaterThan(156);
  expect(Math.min(...ys)).toBeLessThan(73);
  expect(Math.max(...ys)).toBeGreaterThan(127);
});
