// The small signs of a result: a tick, a cross, or a dash for what did not run. `Drawn` makes a
// mark beside one draw its box in at the same pace.

import type { JSX } from "solid-js";
import { Sketch, type Stroke } from "../draw/Sketch";
import { ln } from "../draw/pencil";
import { crossed, drawnIn, ticked } from "./lines";

export type Sign = "yes" | "no" | "skipped";

/** `at` is when it draws in; one without stands from the start. */
export function Tick(props: { sign: Sign; seed: string; at?: number }) {
  return (
    <span class="l-tick" data-sign={props.sign}>
      <Sketch
        seed={props.seed}
        draw={({ w, h }, r) => {
          const color = props.sign === "yes" ? "var(--ok)" : "var(--pen)";
          const paths = props.sign === "yes" ? [ticked(0, 0, w)] : props.sign === "no" ? crossed(w) : [ln(r, w * 0.12, h * 0.52, w * 0.88, h * 0.5, 0.8)];
          const at = props.at;
          return [{ strokes: paths.map((d, k): Stroke => (at === undefined ? { d, width: 3.4, color } : drawnIn(at + k * 0.2, { d, width: 3.4, color }))) }];
        }}
      />
    </span>
  );
}

/** A mark whose box draws in at `at`; its words and its fill are always there. */
export function Drawn(props: { at: number; children: JSX.Element }) {
  return (
    <span class="l-mark" style={{ "--i": String(props.at) }}>
      {props.children}
    </span>
  );
}
