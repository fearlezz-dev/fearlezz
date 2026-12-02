// A pencil layer over an element: an SVG as big as the element plus a margin, behind its words,
// drawn from the element's size and redrawn whenever that changes. The drawing is a function of
// the size and a seeded source, so the same element always looks the same.

import { For, Show, createMemo, createSignal, createUniqueId, onCleanup, onMount } from "solid-js";
import { type Rng, seeded } from "./pencil";
import "./sketch.css";

/** One path: a stroke, or a fill when `fill` is set. Colours are CSS, such as `var(--pen)`, so a
 * theme change needs no redraw. `cls` is `d` for a stroke that draws in; `i` its place in line. */
export type Stroke = {
  d: string;
  color?: string;
  width?: number;
  fill?: string;
  opacity?: number;
  cls?: string;
  i?: number;
  dash?: string;
};

/** Paths drawn together: `cls` names the group for the CSS that shows it, `clip` cuts it to a
 * rectangle of the element. */
export type Layer = { cls?: string; clip?: { x: number; y: number; w: number; h: number }; opacity?: number; strokes: Stroke[] };

export type Size = { w: number; h: number };

/** Draws `draw` over the element this sits in, which must be positioned. `pad` is how far the
 * drawing may run past the element's edges; `seed` defaults to the element's own words. */
export function Sketch(props: { draw: (size: Size, r: Rng) => Layer[]; pad?: number; seed?: string | undefined }) {
  let svg!: SVGSVGElement;
  const [size, setSize] = createSignal<Size>();
  const [words, setWords] = createSignal("");
  const pad = () => props.pad ?? 14;
  onMount(() => {
    const host = svg.parentElement;
    if (!host) return;
    setWords(host.textContent ?? "");
    // The layout size, which ignores transforms, so a pressed button that shrinks keeps its drawing.
    const measure = () => {
      const next = { w: host.offsetWidth, h: host.offsetHeight };
      const was = size();
      if (!was || was.w !== next.w || was.h !== next.h) setSize(next);
    };
    const watch = new ResizeObserver(measure);
    watch.observe(host);
    measure();
    onCleanup(() => watch.disconnect());
  });
  const layers = createMemo(() => {
    const s = size();
    return s && s.w > 0 && s.h > 0 ? props.draw(s, seeded(props.seed ?? words())) : [];
  });
  const id = createUniqueId();
  return (
    <svg
      ref={svg}
      class="sketch"
      aria-hidden="true"
      width={(size()?.w ?? 0) + 2 * pad()}
      height={(size()?.h ?? 0) + 2 * pad()}
      viewBox={`${-pad()} ${-pad()} ${(size()?.w ?? 0) + 2 * pad()} ${(size()?.h ?? 0) + 2 * pad()}`}
      style={{ left: `${-pad()}px`, top: `${-pad()}px` }}
    >
      <For each={layers()}>
        {(layer, n) => (
          <>
            <Show when={layer.clip}>
              {(c) => (
                <clipPath id={`${id}-${n()}`}>
                  <rect x={c().x} y={c().y} width={c().w} height={c().h} />
                </clipPath>
              )}
            </Show>
            <g class={layer.cls} clip-path={layer.clip ? `url(#${id}-${n()})` : undefined} opacity={layer.opacity}>
              <For each={layer.strokes}>{(s) => <Path stroke={s} />}</For>
            </g>
          </>
        )}
      </For>
    </svg>
  );
}

function Path(props: { stroke: Stroke }) {
  const s = () => props.stroke;
  return (
    <path
      d={s().d}
      pathLength="1"
      class={[s().fill ? "solid" : "", s().cls ?? ""].join(" ").trim() || undefined}
      stroke-width={s().fill ? undefined : (s().width ?? 2)}
      stroke-dasharray={s().dash}
      opacity={s().opacity}
      style={{ ...(s().fill ? { fill: s().fill } : { stroke: s().color ?? "var(--ink)" }), ...(s().i != null ? { "--i": String(s().i) } : {}) }}
    />
  );
}
