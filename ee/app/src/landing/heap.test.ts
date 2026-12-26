import { expect, test } from "bun:test";
import { seeded } from "../draw/pencil";
import { heap } from "./heap";

test("letters rest on the floor or on each other, never through one another", () => {
  const size = 30;
  const at = heap(seeded("letters"), 29, size, 40, 460);
  expect(at).toHaveLength(29);
  for (const [n, a] of at.entries()) {
    expect(a.x).toBeGreaterThanOrEqual(40);
    expect(a.x).toBeLessThanOrEqual(460);
    expect(a.up).toBeGreaterThan(0);
    for (const b of at.slice(n + 1)) expect(Math.hypot(a.x - b.x, a.up - b.up)).toBeGreaterThan(size * 0.55);
  }
  // A heap, not a row and not a tower.
  const high = Math.max(...at.map((a) => a.up));
  expect(high).toBeGreaterThan(size);
  expect(high).toBeLessThan(size * 5);
});

test("the same letters rest the same way each time", () => {
  expect(heap(seeded("a"), 12, 30, 0, 300)).toEqual(heap(seeded("a"), 12, 30, 0, 300));
});
