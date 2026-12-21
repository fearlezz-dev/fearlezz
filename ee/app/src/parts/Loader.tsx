// What shows while rows load: each placeholder's outline is sketched, then shaded with one
// continuous pencil zigzag, then the shading is rubbed out in the same direction and the outline
// fades. Plain CSS runs it, one animated line per part; rows start 70ms apart.

import { For } from "solid-js";
import { type Layer, Sketch, type Size } from "../draw/Sketch";
import { type Rng, box, zigzag } from "../draw/pencil";
import "./loader.css";

/** How wide each row's first placeholder is, so the rows read as a list of differing lines. */
const WIDTHS = [100, 80, 65, 90, 72];

function drawn(n: number, { w, h }: Size, r: Rng): Layer[] {
  return [
    { strokes: [{ d: box(r, 0, 0, w, h, 2, 0.8), width: 1.2, color: "var(--soft)", cls: "d o", i: n }] },
    { clip: { x: 0.5, y: 0.5, w: w - 1, h: h - 1 }, strokes: [{ d: zigzag(r, w, h, 6.5), width: 1.3, color: "var(--soft)", opacity: 0.5, cls: "d s", i: n }] },
  ];
}

/** `rows` placeholder rows; `label` is what a screen reader hears. */
export function Loader(props: { rows?: number; label?: string }) {
  const rows = () => Array.from({ length: props.rows ?? 3 }, (_, i) => i);
  return (
    <div class="bp-loader" role="status" aria-busy="true" aria-label={props.label ?? "Loading"}>
      <For each={rows()}>
        {(row) => (
          <div class="bp-loader-row">
            <For each={[0, 1, 2]}>
              {(cell) => {
                const n = row * 3 + cell;
                return (
                  <span class={cell === 0 ? "bp-loader-cell tall" : "bp-loader-cell"} style={cell === 0 ? { width: `${WIDTHS[row % WIDTHS.length]}%` } : {}}>
                    <Sketch pad={4} seed={`loader ${n}`} draw={(size, r) => drawn(n, size, r)} />
                  </span>
                );
              }}
            </For>
          </div>
        )}
      </For>
    </div>
  );
}
