// Revisions: a triangle drawn by hand around how many rounds a session or proof took, and its
// history as a real table (a header on the band colour, ruled rows, its own sheet).

import { For } from "solid-js";
import { Sketch } from "../draw/Sketch";
import { type Rng, ln, triangle } from "../draw/pencil";
import "./conventions.css";

export function RevisionMark(props: { n: number }) {
  return (
    <span class="bp-rev" data-wide={props.n > 9 ? "" : undefined} aria-label={`Revision ${props.n}`}>
      <Sketch pad={4} seed={`revision ${props.n}`} draw={({ w, h }, r) => [{ strokes: [{ d: triangle(r, w, h), width: 1.7, color: "var(--chalk)" }] }]} />
      <b class="over">{props.n}</b>
    </span>
  );
}

export type Revision = { n: number; change: string; by: string; time: string };

export function RevisionTable(props: { revisions: Revision[] }) {
  let table!: HTMLTableElement;
  // A pencil rule above each row but the first, where the rows sit now.
  const rules = (w: number, r: Rng) =>
    [...table.tBodies[0]!.rows].slice(1).map((row) => {
      const y = table.offsetTop + row.offsetTop;
      return { d: ln(r, 8, y, w - 8, y, 0.6), width: 1, color: "var(--soft)", opacity: 0.45 };
    });
  return (
    <div class="bp-revisions">
      <Sketch pad={4} seed="revisions" draw={({ w }, r) => [{ strokes: rules(w, r) }]} />
      <table ref={table}>
        <thead>
          <tr>
            <th class="rev">Rev</th>
            <th>Change</th>
            <th class="by">By</th>
            <th class="time">Time</th>
          </tr>
        </thead>
        <tbody>
          <For each={props.revisions}>
            {(v) => (
              <tr>
                <td>
                  <RevisionMark n={v.n} />
                </td>
                <td>{v.change}</td>
                <td class="quiet">{v.by}</td>
                <td class="quiet">{v.time}</td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
    </div>
  );
}
