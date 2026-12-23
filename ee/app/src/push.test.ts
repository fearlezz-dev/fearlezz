import { describe, expect, test } from "bun:test";
import { KINDS, browserWords, idOf, keyBytes, toggled, whyNot } from "./push";

describe("push", () => {
  test("every kind of ask has a row, once", () => {
    const kinds = KINDS.map((k) => k.kind);
    expect(new Set(kinds).size).toBe(5);
    expect(kinds).toEqual(["merge", "look", "accept", "stuck", "conflict"]);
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
  });

  test("a browser's id is the start of its endpoint's SHA-256, as the host makes it", async () => {
    // sha256("abc")
    expect(await idOf("abc")).toBe("ba7816bf8f01cfea414140de5dae2223");
  });

  test("a base64url key becomes its bytes", () => {
    expect([...keyBytes("AQID-_8")]).toEqual([1, 2, 3, 251, 255]);
  });
});
