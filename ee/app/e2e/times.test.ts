import { expect, test } from "bun:test";
import { type Animated, listed } from "./times";

const panel: Animated = { who: ".body", what: "transition gap", ms: 320, after: 0 };
const film = (view: string, ...animated: Animated[]) => ({ view, animated });

test("each time an animation is set to take is one line, with the views it runs in", () => {
  expect(listed([film("mobile", panel), film("desktop", panel, { who: "path.in", what: "animation draw", ms: 380, after: 140 })])).toBe(
    ".body  transition gap  320 ms  desktop, mobile\npath.in  animation draw  380 ms after 140 ms  desktop\n",
  );
});

test("the list is the same whichever film ends first and however often an animation runs", () => {
  const slow = { ...panel, ms: 1600 };
  const a = film("desktop", panel, slow, panel);
  const b = film("mobile", slow);
  expect(listed([a, b])).toBe(listed([b, film("desktop", slow, panel), a]));
});

test("a shorter time of the same animation is not hidden by a longer one", () => {
  const before = listed([film("desktop", panel, { ...panel, ms: 900 })]);
  const after = listed([film("desktop", { ...panel, ms: 640 }, { ...panel, ms: 900 })]);
  expect(before).not.toBe(after);
});

test("a time that changes in one view only shows", () => {
  const both = [film("desktop", panel), film("mobile", panel)];
  expect(listed(both)).not.toBe(listed([both[0]!, film("mobile", { ...panel, ms: 640 })]));
});

test("two animations of one time are told apart, and a delay is not taken for a duration", () => {
  const other = { ...panel, who: ".side" };
  expect(listed([film("desktop", panel, other)]).trimEnd().split("\n")).toHaveLength(2);
  expect(listed([film("desktop", panel)])).not.toBe(listed([film("desktop", { ...panel, ms: 220, after: 100 })]));
});

test("properties one style moves together are one line", () => {
  const sides = ["top", "left"].map((s) => ({ ...panel, what: `transition border-${s}-color` }));
  expect(listed([film("desktop", ...sides)])).toBe(".body  transition border-left-color, border-top-color  320 ms  desktop\n");
});

/** Strokes drawn one after another: the first after `from`, each `step` later. */
const strokes = (n: number, from: number, step: number) =>
  Array.from({ length: n }, (_, i): Animated => ({ who: ".fill path", what: "transition offset", ms: 120, after: from + i * step }));

test("strokes drawn one after another are one line, however many there are", () => {
  expect(listed([film("desktop", ...strokes(20, 0, 11))])).toBe(".fill path  transition offset  120 ms after 0 ms and every 11 ms on  desktop\n");
  expect(listed([film("desktop", ...strokes(20, 0, 11))])).toBe(listed([film("desktop", ...strokes(31, 0, 11))]));
});

test("strokes that start later, follow slower, or of which one waits differently show", () => {
  const was = listed([film("desktop", ...strokes(9, 140, 90))]);
  expect(listed([film("desktop", ...strokes(9, 240, 90))])).not.toBe(was);
  expect(listed([film("desktop", ...strokes(9, 140, 100))])).not.toBe(was);
  expect(listed([film("desktop", ...strokes(9, 140, 90), { ...strokes(1, 510, 0)[0]! })])).not.toBe(was);
});

test("two delays are both said", () => {
  expect(listed([film("desktop", panel, { ...panel, after: 100 })])).toBe(".body  transition gap  320 ms after 0, 100 ms  desktop\n");
});
