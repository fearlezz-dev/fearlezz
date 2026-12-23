import { describe, expect, test } from "bun:test";
import { largeStyle } from "./large";

describe("largeStyle", () => {
  test("a picture keeps its own shape and is never drawn above its own size", () => {
    expect(largeStyle([1280, 800], [0, 0, 10, 10])).toEqual({ width: "min(100%, 1280px, 57.60vh)", "aspect-ratio": "1.6000", "object-position": "50% 0.0%" });
    expect(largeStyle([390, 844], undefined)?.["aspect-ratio"]).toBe("0.4621");
  });

  test("a very tall one is cut to where it changed, kept on the picture", () => {
    const at = (top: number, bottom: number) => largeStyle([1200, 6000], [0, top, 100, bottom])?.["object-position"];
    expect(at(2900, 3100)).toBe("50% 50.0%");
    expect(at(0, 100)).toBe("50% 0.0%");
    expect(at(5900, 6000)).toBe("50% 100.0%");
  });

  test("a picture whose size is not known keeps no room", () => {
    expect(largeStyle(undefined, undefined)).toBeUndefined();
  });
});
