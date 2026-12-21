// A measure line for an age or a duration under a headline: the words between two lines that end
// in short stops, as a drawing dimensions a length.

import type { JSX } from "solid-js";
import "./conventions.css";

export function Measure(props: { children: JSX.Element }) {
  return (
    <div class="bp-measure">
      <span />
      {props.children}
      <span />
    </div>
  );
}
