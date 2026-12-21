// Cards by how much attention they ask: a pencil frame in pen for what needs a person, a title strip
// for the normal, a hatched margin for the quiet, and a plain inner sheet inside a card.

import { type JSX, Show } from "solid-js";
import { Sketch } from "../draw/Sketch";
import { box } from "../draw/pencil";
import "./card.css";

export type CardLevel = "needs" | "normal" | "quiet";

/** A card of `level` headed `title`, with an optional `count` at the heading's end. */
export function Card(props: { level: CardLevel; title: string; count?: JSX.Element; children: JSX.Element; seed?: string }) {
  const sheet = (
    <section class={`bp-card bp-card-${props.level}`}>
      <Show when={props.level === "needs"}>
        <Sketch seed={props.seed ?? props.title} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 7, 1.4), width: 1.5, color: "var(--pen)" }] }]} />
      </Show>
      <h4 class="bp-card-title">
        <span>{props.title}</span>
        <Show when={props.count != null}>
          <span class="bp-card-count">{props.count}</span>
        </Show>
      </h4>
      {props.children}
    </section>
  );
  return props.level === "quiet" ? <div class="bp-hatched">{sheet}</div> : sheet;
}

/** A card inside a card: a plain sheet2, no marks. */
export function Inner(props: { children: JSX.Element }) {
  return <div class="bp-inner">{props.children}</div>;
}
