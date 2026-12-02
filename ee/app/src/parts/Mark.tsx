// A mark on a few words by how much attention they ask: quiet corner ticks, a pen box, or the
// strongest, a pen fill with the box drawn over it. Marks are pink and never show a key, so they
// never look like a button.

import type { JSX } from "solid-js";
import { type Layer, Sketch, type Size } from "../draw/Sketch";
import { type Rng, blob, box, ticks } from "../draw/pencil";
import "./mark.css";

export type MarkLevel = "quiet" | "normal" | "strong";

function drawn(level: MarkLevel, { w, h }: Size, r: Rng): Layer[] {
  if (level === "quiet") return [{ strokes: [{ d: ticks(-2, -1, w + 4, h + 2, 5), width: 1.7, color: "var(--soft)" }] }];
  if (level === "normal") return [{ strokes: [{ d: box(r, 0, 0, w, h, 3), width: 1.9, color: "var(--pen)" }] }];
  return [
    {
      strokes: [
        { d: blob(r, -1, -1, w + 2, h + 2, 1), fill: "var(--pen)" },
        { d: box(r, -1, -1, w + 2, h + 2, 8, 1.2), width: 1.8, color: "var(--pen)" },
      ],
    },
  ];
}

export function Mark(props: { level: MarkLevel; children: JSX.Element; seed?: string }) {
  return (
    <span class={`bp-mark bp-mark-${props.level}`}>
      <Sketch seed={props.seed} draw={(size, r) => drawn(props.level, size, r)} />
      <span class="over">{props.children}</span>
    </span>
  );
}
