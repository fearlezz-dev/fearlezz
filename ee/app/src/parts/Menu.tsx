// The menu band: Fearlezz, the pages, and whether the page is live. The current page has the
// pencil box with shading; hover draws the box in and shades it quickly, and hovering the current
// page shades it once more from the other direction.

import { type JSX, Show } from "solid-js";
import { type Layer, Sketch, type Size } from "../draw/Sketch";
import { type Rng, box, hatch } from "../draw/pencil";
import "./menu.css";

function drawn({ w, h }: Size, r: Rng): Layer[] {
  const pencil = "var(--band-ink)";
  return [
    { cls: "fill", strokes: hatch(r, 2, 2, w - 4, h - 4, 3).map((d, i) => ({ d, width: 1.6, color: pencil, cls: "d", i })) },
    { cls: "fill2", strokes: hatch(r, 2, 2, w - 4, h - 4, 4, true).map((d, i) => ({ d, width: 1.4, color: pencil, cls: "d", i })) },
    { cls: "box", strokes: [{ d: box(r, 0, 0, w, h, 4), width: 1.6, color: pencil, cls: "d" }] },
    { cls: "focus", strokes: [{ d: box(r, -4, -4, w + 8, h + 8, 3, 1.2), width: 2.2, color: "var(--chalk)" }] },
  ];
}

/** A page in the menu; `current` when it is the page shown, `label` what it is called aloud when
 * it shows more than its name, `hovered` pins hover for a still. */
export function MenuItem(props: { href: string; label?: string; current?: boolean; hovered?: boolean; children: JSX.Element; seed?: string }) {
  return (
    <a
      class={["bp-menu-item", props.current ? "is-current" : "", props.hovered ? "is-hover" : ""].join(" ").trim()}
      href={props.href}
      aria-current={props.current ? "page" : undefined}
      aria-label={props.label}
    >
      <Sketch pad={12} seed={props.seed} draw={drawn} />
      <span class="over">{props.children}</span>
    </a>
  );
}

/** The band on top of every page: `items` are its MenuItems, `live` whether the page is live,
 * and `end` what closes the band, such as the way to the palette. */
export function Band(props: { items: JSX.Element; live?: boolean | undefined; end?: JSX.Element }) {
  return (
    <header class="bp-band">
      <span class="bp-brand">Fearlezz</span>
      <nav class="bp-menu">{props.items}</nav>
      <Show when={props.live != null}>
        <span class="bp-live">
          <Show when={props.live}>
            <i />
          </Show>
          {props.live ? "Live" : "Offline"}
        </span>
      </Show>
      <Show when={props.end}>
        <span class="bp-band-end">{props.end}</span>
      </Show>
    </header>
  );
}
