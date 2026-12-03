// A change marked on a picture: a sketched box whose lines cross at the corners, and no note
// beside it. It sits in a positioned picture plate, its place in percent of the picture.

import { Sketch } from "../draw/Sketch";
import { box } from "../draw/pencil";
import "./conventions.css";

export type Region = { x: number; y: number; w: number; h: number };

export function ChangeMark(props: { region: Region; seed?: string }) {
  const r = () => props.region;
  return (
    <span
      class="bp-change"
      style={{ left: `${r().x * 100}%`, top: `${r().y * 100}%`, width: `${r().w * 100}%`, height: `${r().h * 100}%` }}
    >
      <Sketch
        seed={props.seed ?? `change ${r().x} ${r().y}`}
        draw={({ w, h }, rng) => [{ strokes: [{ d: box(rng, 0, 0, w, h, 6, 1.2), width: 2, color: "var(--pen)" }] }]}
      />
    </span>
  );
}
