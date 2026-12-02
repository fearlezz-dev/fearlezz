// A timing against its usual range: shown plainly inside it, and marked, with which way it went,
// only when it falls outside.

import { Show } from "solid-js";
import { Mark } from "./Mark";
import "./conventions.css";

/** Whether `value` is below, inside or above the range `usual`. */
export function outside(value: number, usual: [number, number]): "faster" | "slower" | undefined {
  if (value < usual[0]) return "faster";
  if (value > usual[1]) return "slower";
  return undefined;
}

/** A timing named `label`, `value` and `usual` in seconds, written as durations are (`42s`). */
export function Tolerance(props: { label: string; value: number; usual: [number, number] }) {
  const way = () => outside(props.value, props.usual);
  return (
    <div class="bp-tolerance">
      <span class="bp-tolerance-name">
        {props.label}
        <small>
          usually {props.usual[0]}s to {props.usual[1]}s
        </small>
      </span>
      <Show when={way()} fallback={<span class="bp-tolerance-value">{props.value}s</span>}>
        <Mark level="normal">{props.value}s</Mark>
      </Show>
      <span class="bp-tolerance-way">{way() ?? "usual"}</span>
    </div>
  );
}
