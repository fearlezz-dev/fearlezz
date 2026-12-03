// A scale bar for a timeline: a thin box cut at each step, every other piece hatched, and the
// steps named underneath.

import { For } from "solid-js";
import { type Layer, Sketch, type Size } from "../draw/Sketch";
import { type Rng, box, hatch } from "../draw/pencil";
import "./conventions.css";

/** A step of the bar: `at` from 0 (its start) to 1 (its end), and its name. */
export type Step = { at: number; label: string };

const BAR = { top: 6, height: 7, side: 8 };

function drawn(steps: Step[], { w }: Size, r: Rng): Layer[] {
  const length = w - 2 * BAR.side;
  const shade: string[] = [];
  steps.slice(0, -1).forEach((s, i) => {
    const next = steps[i + 1];
    if (i % 2 === 0 && next) shade.push(...hatch(r, BAR.side + s.at * length, BAR.top, (next.at - s.at) * length, BAR.height, 1.6, false, 0.2));
  });
  return [
    {
      strokes: [
        { d: box(r, BAR.side, BAR.top, length, BAR.height, 0, 0.5), width: 1.4, color: "var(--soft)" },
        { d: shade.join(" "), width: 1.6, color: "var(--soft)" },
      ],
    },
  ];
}

export function ScaleBar(props: { steps: Step[]; seed?: string }) {
  return (
    <div class="bp-scale">
      <Sketch pad={4} seed={props.seed ?? "scale"} draw={(size, r) => drawn(props.steps, size, r)} />
      <For each={props.steps}>
        {(s) => (
          <span class="bp-scale-step" style={{ left: `calc(${BAR.side}px + (100% - ${2 * BAR.side}px) * ${s.at})` }}>
            {s.label}
          </span>
        )}
      </For>
    </div>
  );
}
