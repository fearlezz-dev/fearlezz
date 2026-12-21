// A break line drawn by hand where a long list is folded, with what the fold hides.

import type { JSX } from "solid-js";
import { Sketch } from "../draw/Sketch";
import { breakLine } from "../draw/pencil";
import "./conventions.css";

export function BreakLine(props: { children: JSX.Element; seed?: string }) {
  return (
    <div class="bp-break">
      <span class="bp-break-line">
        <Sketch pad={4} seed={props.seed ?? "break"} draw={({ w, h }, r) => [{ strokes: [{ d: breakLine(r, w, h / 2, w * 0.45), width: 1.5, color: "var(--soft)" }] }]} />
      </span>
      <span class="bp-break-label">{props.children}</span>
    </div>
  );
}
