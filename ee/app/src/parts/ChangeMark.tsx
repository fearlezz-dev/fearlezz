// A change marked on a picture: a sketched box whose lines cross at the corners, and no note
// beside it. It sits in a positioned picture plate, its place in percent of the picture. Each
// of its four lines is its own stroke, so they draw in one after another where motion is on.
// `filled` lays pen over what changed, as a redline does.

import { Sketch } from "../draw/Sketch";
import { ln } from "../draw/pencil";
import "./conventions.css";

export type Region = { x: number; y: number; w: number; h: number };

export function ChangeMark(props: { region: Region; seed?: string; filled?: boolean | undefined; class?: string }) {
  const r = () => props.region;
  return (
    <span
      class={`bp-change ${props.class ?? ""}`}
      style={{ left: `${r().x * 100}%`, top: `${r().y * 100}%`, width: `${r().w * 100}%`, height: `${r().h * 100}%` }}
    >
      <Sketch
        pad={10}
        seed={props.seed ?? `change ${r().x} ${r().y}`}
        draw={({ w, h }, rng) => {
          const o = Math.min(6, w / 3, h / 3) + 1;
          const lines = [
            ln(rng, -o, 0, w + o * 0.6, 0, 1.2),
            ln(rng, w, -o * 0.6, w, h + o, 1.2),
            ln(rng, w + o, h, -o * 0.5, h, 1.2),
            ln(rng, 0, h + o * 0.5, 0, -o, 1.2),
          ];
          return [
            ...(props.filled ? [{ cls: "fill", strokes: [{ d: `M0 0H${w}V${h}H0Z`, fill: "currentColor", opacity: 0.22 }] }] : []),
            { cls: "lines", strokes: lines.map((d, i) => ({ d, width: 2, color: "currentColor", cls: "in", i })) },
          ];
        }}
      />
    </span>
  );
}
