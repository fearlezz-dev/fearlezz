import { describe, expect, test } from "bun:test";

import { DAYS, refetches, recentPath } from "./recent";
import type { BoardMessage } from "./space";

describe("recentPath", () => {
  test("asks the host for one of the two windows", () => {
    expect(DAYS).toEqual([7, 30]);
    expect(recentPath(7)).toBe("/api/track/v1/recent?days=7");
    expect(recentPath(30)).toBe("/api/track/v1/recent?days=30");
  });
});

describe("refetches", () => {
  test("Recent is read again when waits or the efforts changed, not for sessions or marks", () => {
    const of = (kind: BoardMessage["kind"]) => ({ kind }) as BoardMessage;
    expect(refetches(of("waits"))).toBe(true);
    expect(refetches(of("efforts"))).toBe(true);
    expect(refetches(of("sessions"))).toBe(false);
    expect(refetches(of("full_send"))).toBe(false);
    expect(refetches(of("board"))).toBe(false);
  });
});
