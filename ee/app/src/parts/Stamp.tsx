// The approval stamp for a proof a person signed off: a double pencil box, tilted.

import type { JSX } from "solid-js";
import { Sketch } from "../draw/Sketch";
import { box } from "../draw/pencil";
import "./conventions.css";

export function Stamp(props: { children: JSX.Element; seed?: string }) {
  return (
    <span class="bp-stamp">
      <Sketch
        pad={10}
        seed={props.seed}
        draw={({ w, h }, r) => [
          {
            strokes: [
              { d: box(r, 0, 0, w, h, 0, 0.8), width: 2, color: "var(--ok)" },
              { d: box(r, 3, 3, w - 6, h - 6, 0, 0.8), width: 1, color: "var(--ok)" },
            ],
          },
        ]}
      />
      <span class="over">{props.children}</span>
    </span>
  );
}
