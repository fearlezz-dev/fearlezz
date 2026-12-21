// Title block cells: counts in cells with gaps beside a headline, and the footer every page
// ends with (space, updated, sheet, live).

import { For, type JSX } from "solid-js";
import "./conventions.css";

export type Cell = { label: string; value: JSX.Element; ok?: boolean };

/** Counts in cells on sheets, with gaps between them. */
export function TitleCells(props: { cells: Cell[] }) {
  return (
    <div class="bp-cells">
      <For each={props.cells}>
        {(c) => (
          <div>
            {c.label}
            <b>{c.value}</b>
          </div>
        )}
      </For>
    </div>
  );
}

/** The title block at the foot of a page, on the band colour; the first cell is widest. */
export function TitleFooter(props: { cells: Cell[] }) {
  return (
    <footer class="bp-footer">
      <For each={props.cells}>
        {(c) => (
          <div>
            {c.label}
            <b classList={{ ok: !!c.ok }}>{c.value}</b>
          </div>
        )}
      </For>
    </footer>
  );
}
