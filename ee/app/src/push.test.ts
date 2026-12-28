import { describe, expect, test } from "bun:test";
import { KINDS, browserWords, idOf, keyBytes, nextStep, testWords, toggled, whyNot } from "./push";

describe("push", () => {
  test("every kind of ask has a row, once", () => {
    const kinds = KINDS.map((k) => k.kind);
    expect(new Set(kinds).size).toBe(5);
    expect(kinds).toEqual(["merge", "look", "accept", "stuck", "conflict"]);
  });

  test("the merge row says a draft pushes nothing, as the host asks to merge none", () => {
    const merge = KINDS.find((k) => k.kind === "merge");
    expect(merge?.when).toBe("its proof passed, every picture looks right and it is not a draft");
  });

  test("a browser's row says its platform and when push was turned on", () => {
    const now = 1_795_000_000_000;
    expect(browserWords({ id: "a", name: "Firefox", platform: "Linux", added: now - 3 * 86_400_000 }, now)).toBe("Linux · added 3 days ago");
    expect(browserWords({ id: "b", name: "Chrome", platform: "macOS", added: now - 10_000 }, now)).toBe("macOS · added just now");
  });

  test("ticking a kind takes it off the list of kinds that do not push, once", () => {
    expect(toggled(["look", "merge"], "look", true)).toEqual(["merge"]);
    expect(toggled(["merge"], "look", false)).toEqual(["merge", "look"]);
    expect(toggled(["look"], "look", false)).toEqual(["look"]);
  });

  test("a browser that cannot push says why, and one that can says nothing", () => {
    expect(whyNot({ kind: "off" })).toBeUndefined();
    expect(whyNot({ kind: "on", id: "x" })).toBeUndefined();
    expect(whyNot({ kind: "home-screen" })).toContain("Add to Home Screen");
    expect(whyNot({ kind: "blocked" })).toContain("blocked");
    expect(whyNot({ kind: "host-off" })).toContain("not set up");
    expect(whyNot({ kind: "stale", id: "x" })).toContain("Turn push on again");
    expect(whyNot({ kind: "unsupported" })).toContain("another browser");
  });

  test("the page names a next step only when push should work here and does not", () => {
    expect(nextStep({ kind: "stale", id: "x" }, false)).toBe("Push no longer reaches this browser.");
    expect(nextStep(undefined, true)).toBe("Your notifications could not be loaded.");
    // Push that is off, blocked or not to be had is a choice or a fact, not something to mend.
    for (const kind of ["off", "blocked", "home-screen", "unsupported", "host-off"] as const) expect(nextStep({ kind }, false)).toBeUndefined();
    expect(nextStep({ kind: "on", id: "x" }, false)).toBeUndefined();
    expect(nextStep(undefined, false)).toBeUndefined();
  });

  test("a test push says how many browsers took it, and what to do about those that did not", () => {
    const on = { kind: "on", id: "x" } as const;
    expect(testWords({ sent: 1, gone: 0, failed: 0 }, on)).toBe("Sent to 1 browser.");
    expect(testWords({ sent: 2, gone: 1, failed: 0 }, on)).toBe("Sent to 2 browsers. 1 had turned push off and is gone.");
    expect(testWords({ sent: 0, gone: 1, failed: 0 }, { kind: "off" })).toBe("No browser took it. 1 had turned push off and is gone.");
    // It may be the push service, or push there may be from before the host had a new key.
    expect(testWords({ sent: 1, gone: 0, failed: 1 }, on)).toBe(
      "Sent to 1 browser. 1 could not be reached. Try again in a few minutes; if it still fails, turn push off and on again in that browser.",
    );
    expect(testWords({ sent: 0, gone: 0, failed: 2 }, undefined)).toBe(
      "No browser took it. 2 could not be reached. Try again in a few minutes; if it still fails, turn push off and on again in those browsers.",
    );
  });

  test("a test push that fails since the host has a new key says to turn push on again, not to wait", () => {
    const stale = { kind: "stale", id: "x" } as const;
    expect(testWords({ sent: 1, gone: 0, failed: 1 }, stale)).toBe("Sent to 1 browser. 1 could not be reached. Turn push on again here.");
    expect(testWords({ sent: 0, gone: 0, failed: 3 }, stale)).toBe(
      "No browser took it. 3 could not be reached. Turn push on again here, and in each of the others that still fails in a few minutes.",
    );
  });

  test("a browser's id is the start of its endpoint's SHA-256, as the host makes it", async () => {
    // sha256("abc")
    expect(await idOf("abc")).toBe("ba7816bf8f01cfea414140de5dae2223");
  });

  test("a base64url key becomes its bytes", () => {
    expect([...keyBytes("AQID-_8")]).toEqual([1, 2, 3, 251, 255]);
  });
});
