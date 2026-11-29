import { expect, test } from "bun:test";
import { slower, took } from "./checks";

test("a check's time reads in seconds, then minutes and seconds", () => {
  expect(took(0.4)).toBe("under 1 s");
  expect(took(47)).toBe("47 s");
  expect(took(412)).toBe("6 min 52 s");
  expect(took(120)).toBe("2 min");
});

test("a newest run is slower only when it took a quarter more and at least five seconds more", () => {
  expect(slower(100, 130)).toBe(true);
  expect(slower(100, 120)).toBe(false);
  expect(slower(8, 12)).toBe(false);
  expect(slower(20, 26)).toBe(true);
});
