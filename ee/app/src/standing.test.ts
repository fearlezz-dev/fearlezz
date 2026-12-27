import { describe, expect, test } from "bun:test";
import type { Check, Review, ReviewPicture, Run, RunCheck } from "./proof";
import { conflictBeside, conflictLine, draftHeld, headline } from "./standing";

const passed = (id: string): RunCheck => ({ id, entry: { id, outcome: "passed", seconds: 1 } as Check });
const failed = (id: string): RunCheck => ({ id, entry: { id, outcome: "failed", seconds: 1 } as Check });
const run = (checks: RunCheck[], more: Partial<Run> = {}): Run => ({
  id: "r1",
  head: "8f3c2a1aaaa",
  base: "main",
  source: { kind: "ci", job: "proof", run_id: 1, run_attempt: 1, runner_name: "runner" },
  state: "done",
  opened: 1,
  checks,
  ...more,
});
const waiting = { check: "screens", name: "card.png", key: "k", standing: "waits" } as ReviewPicture;
const review = (state: Review["state"], more: Partial<Review> = {}): Review => ({
  head: "8f3c2a1aaaa",
  state,
  pictures: [],
  weakened: [],
  title: { read: `read: ${state}`, write: `write: ${state}`, admin: `admin: ${state}` },
  ...more,
});
const writer = { login: "w", role: "write" } as const;
const admin = { login: "a", role: "admin" } as const;

describe("headline", () => {
  test("failed checks lead, whatever the review says, and every part agrees", () => {
    const line = headline(run([passed("lint"), failed("test"), failed("look")]), review("waits", { pictures: [waiting] }), writer);
    expect(line).toEqual({ tone: "bad", icon: "cross", word: "2 failed", detail: "test and look", title: "2 checks failed at 8f3c2a1" });
  });

  test("a running run counts its checks and names the ones running", () => {
    const line = headline(run([passed("lint"), { id: "test", started: 5 }, { id: "look" }], { state: "running" }), undefined, writer);
    expect(line.tone).toBe("run");
    expect(line.word).toBe("Proving 1 of 3");
    expect(line.detail).toBe("test running");
  });

  test("pictures waiting for a look wait for a writer, and for a look from a reader", () => {
    const r = review("waits", { pictures: [waiting, waiting] });
    expect(headline(run([passed("look")]), r, writer)).toMatchObject({ tone: "look", word: "Waits for you", detail: "2 pictures to look at", title: "write: waits" });
    expect(headline(run([passed("look")]), r, undefined)).toMatchObject({ word: "Waits for a look", title: "read: waits" });
    const again = { ...waiting, changed_since: { verdict: null, notes: [] } } as ReviewPicture;
    expect(headline(run([passed("look")]), review("waits", { pictures: [waiting, again] }), writer).detail).toBe("2 pictures to look at, 1 changed since a look");
    const noted = { ...waiting, standing: "needs_change", changed_since: { notes: ["n1"] } } as ReviewPicture;
    expect(headline(run([passed("look")]), review("needs_change", { pictures: [noted] }), writer).detail).toBe("1 picture needs change, 1 changed since a look");
  });

  test("a weakening waiting for an accept is a decision, for an admin to take", () => {
    const r = review("failed", { weakened: [{} as Review["weakened"][number]] });
    expect(headline(run([passed("lint")]), r, admin)).toMatchObject({ tone: "look", word: "Waits for you" });
    expect(headline(run([passed("lint")]), r, writer)).toMatchObject({ tone: "look", word: "Waits for an admin" });
  });

  test("a run that passed while CI has not opened a run of the head pushed since waits for CI", () => {
    const pushed = review("ci", { head: "77aa11bbbb" });
    expect(headline(run([passed("lint")]), pushed, writer)).toEqual({
      tone: "run",
      icon: "spinner",
      word: "Waits for CI",
      detail: "No CI run of 77aa11b yet",
      title: "write: ci",
    });
  });

  test("a leg that passed while another still runs is still proving", () => {
    expect(headline(run([passed("lint")]), review("running"), writer)).toEqual({
      tone: "run",
      icon: "spinner",
      word: "Proving",
      detail: "Another CI job still runs",
      title: "write: running",
    });
  });

  test("a local run is unproven and waits for no one", () => {
    const local = run([passed("lint")], { source: { kind: "local", login: "claude" } });
    expect(headline(local, review("waits", { pictures: [waiting] }), writer)).toMatchObject({
      tone: "local",
      word: "Unproven",
      title: "Unproven: claude's local run of 8f3c2a1: its checks passed",
    });
  });

  test("a leg that never reached the host stops the head, though the run that came passed", () => {
    const missing: Review["missing"] = [{ cause: "unopened", leg: "macos", job: { id: 7, name: "leg macos" } }];
    expect(headline(run([passed("lint")]), review("cancelled", { missing }), writer)).toEqual({
      tone: "bad",
      icon: "stop",
      word: "Stopped",
      detail: "macos never reached the host",
      title: "write: cancelled",
    });
  });

  test("a job that ended without its proof stops the head", () => {
    const missing: Review["missing"] = [{ cause: "ended", leg: null, job: null }];
    expect(headline(run([passed("lint")]), review("cancelled", { missing }), writer)).toMatchObject({ word: "Stopped", detail: "A CI job ended without its proof" });
  });

  test("an approved head with nothing to review is proved", () => {
    expect(headline(run([passed("lint")]), review("approved"), writer)).toMatchObject({ tone: "ok", word: "Proved", detail: "Every check passed, nothing to review" });
  });
});

describe("conflictLine", () => {
  test("a head that conflicts with its base says so, with the host's line for the viewer", () => {
    expect(conflictLine(review("conflict", { conflict: "main" }), writer)).toEqual({
      tone: "bad",
      icon: "alert",
      word: "Merge conflict",
      detail: "Conflicts with main, so no CI runs",
      title: "write: conflict",
    });
    expect(conflictLine(review("ci"), writer)).toBeUndefined();
    expect(conflictLine(undefined, writer)).toBeUndefined();
  });

  test("an approved head whose base moved into a conflict keeps its own line, the conflict beside it", () => {
    const approved = review("approved", { conflict: "main" });
    expect(conflictLine(approved, writer)).toBeUndefined();
    expect(headline(run([passed("lint")]), approved, writer)).toMatchObject({ tone: "ok", word: "Proved" });
    expect(conflictBeside(approved, false)).toBe("main");
    expect(conflictBeside(review("waits", { conflict: "main" }), false)).toBe("main");
    // Said once where no CI came, never of a work that closed, nor of one that merges.
    expect(conflictBeside(review("conflict", { conflict: "main" }), false)).toBeUndefined();
    expect(conflictBeside(approved, true)).toBeUndefined();
    expect(conflictBeside(review("approved"), false)).toBeUndefined();
    expect(conflictBeside(undefined, false)).toBeUndefined();
  });

  test("a proven draft is held as one while it is open, and its line stays", () => {
    const draft = review("approved", { draft: true });
    expect(draftHeld(draft, false)).toBe(true);
    expect(headline(run([passed("lint")]), draft, writer)).toMatchObject({ tone: "ok", word: "Proved" });
    // What it waits for first is said instead, and nothing of one that closed, merged or is ready.
    expect(draftHeld(review("waits", { draft: true }), false)).toBe(false);
    expect(draftHeld(draft, true)).toBe(false);
    expect(draftHeld(review("approved", { draft: true, merging: { kind: "merged" } }), false)).toBe(false);
    expect(draftHeld(review("approved"), false)).toBe(false);
    expect(draftHeld(undefined, false)).toBe(false);
  });
});
