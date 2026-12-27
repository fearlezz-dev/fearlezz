import { expect, test } from "bun:test";
import { passRate, slower } from "./checks";

test("a newest run is slower only when it took a quarter more and at least five seconds more", () => {
  expect(slower(100, 130)).toBe(true);
  expect(slower(100, 120)).toBe(false);
  expect(slower(8, 12)).toBe(false);
  expect(slower(20, 26)).toBe(true);
});

test("how many runs passed", () => {
  expect(passRate([{ passed: true }, { passed: false }, { passed: true }])).toEqual({ passed: 2, percent: 67 });
  expect(passRate([])).toEqual({ passed: 0, percent: 0 });
});
