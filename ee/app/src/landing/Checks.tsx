// What a green result is worth, in two parts: whether the test would have caught the bug, from
// running it on the old code too, with the bug itself under a glass or walking off the page; and
// whether a check went since the main branch. A skipped test stands on the list still and is only
// a warning; a required check that was removed is cut out of it, and holds the change until an
// admin approves.

import { Sketch } from "../draw/Sketch";
import { createBoxes } from "../draw/boxes";
import { ln } from "../draw/pencil";
import { Mark } from "../parts/Mark";
import { Walk } from "./Bug";
import { Drawn, type Sign, Tick } from "./Tick";
import { arrow, drawnIn } from "./lines";
import { createPlay } from "./play";

export function Tests() {
  let table!: HTMLTableElement;
  createPlay(() => table);
  return (
    <section class="l-part l-prove" aria-labelledby="l-prove-title">
      <div class="l-top">
        <h2 id="l-prove-title">What did the test prove?</h2>
        <p class="l-say">A test can pass and still miss the bug. So Fearlezz also runs the changed tests on your old code, where they should fail.</p>
      </div>
      <table ref={table}>
        <thead>
          <tr>
            <th scope="col">
              <span class="visually-hidden">Test</span>
            </th>
            <th scope="col">Old code</th>
            <th scope="col">New code</th>
            <th scope="col">
              <span class="visually-hidden">What it proves</span>
            </th>
          </tr>
        </thead>
        <tbody>
          <tr data-test="catches">
            <th scope="row">
              Keeps details after a failed payment
              <Walk seed="to the glass" caught />
            </th>
            <Result on="Old code" sign="no" at={0.2} />
            <Result on="New code" sign="yes" at={0.7} />
            <td>
              <Drawn at={1.1}>
                <Mark level="normal" tone="ok" seed="catches">
                  Catches the bug
                </Mark>
              </Drawn>
            </td>
          </tr>
          <tr data-test="misses">
            <th scope="row">
              Opens the checkout
              <Walk seed="off the page" />
            </th>
            <Result on="Old code" sign="yes" at={1.6} />
            <Result on="New code" sign="yes" at={2.1} />
            <td>
              <Drawn at={2.5}>
                <Mark level="normal" seed="misses">
                  Misses the bug
                </Mark>
              </Drawn>
            </td>
          </tr>
        </tbody>
      </table>
    </section>
  );
}

/** How a test did on one side; a phone, which has no head of columns, names the side in it. */
function Result(props: { on: string; sign: Exclude<Sign, "skipped">; at: number }) {
  return (
    <td data-on={props.on}>
      <span class="l-res">
        <Tick sign={props.sign} seed={`${props.on} ${props.at}`} at={props.at} />
        {props.sign === "yes" ? "Passes" : "Fails"}
      </span>
    </td>
  );
}

export function Yesterday() {
  let drawing!: HTMLDivElement;
  createPlay(() => drawing);
  const lines = createBoxes<"sheet" | "hole" | "asks">();
  return (
    <section class="l-part l-guard l-blue l-sheet" aria-labelledby="l-guard-title">
      <div
        ref={(e) => {
          drawing = e;
          lines.host(e);
        }}
        class="l-guards"
      >
        <div class="l-why">
          <h2 id="l-guard-title">Would this still pass yesterday’s checks?</h2>
          <p class="l-say">Fearlezz compares your checks with the main branch. A skipped test is a warning. Removing a required check needs an admin’s approval.</p>
          <p class="l-hand l-asks">
            <span ref={lines.part("asks")} data-asks>
              Who checked this on a phone?
            </span>
          </p>
        </div>
        <div class="l-lists">
          <div class="l-list l-white" data-list="main">
            <h3>Main branch</h3>
            <ul>
              <li>
                <Tick sign="yes" seed="types, main" />
                Types
              </li>
              <li>
                <Tick sign="yes" seed="retry, main" />
                Retry test
              </li>
              <li>
                <Tick sign="yes" seed="phone, main" />
                Phone check
              </li>
            </ul>
          </div>
          <div ref={lines.part("sheet")} class="l-list l-white" data-list="change">
            <h3>This change</h3>
            <ul>
              <li>
                <Tick sign="yes" seed="types, change" at={0.2} />
                Types
              </li>
              <li data-gap="skipped">
                <Tick sign="skipped" seed="retry, change" at={0.7} />
                Retry test skipped
                <Drawn at={0.9}>
                  <Mark level="normal" seed="warning">
                    Warning
                  </Mark>
                </Drawn>
              </li>
              {/* Cut out of the sheet, so the blueprint under it shows, with the piece below. */}
              <li ref={lines.part("hole")} class="l-hole l-blue l-sheet" data-gap="removed">
                <span class="l-piece l-white" data-gone>
                  <Sketch seed="struck" draw={({ w, h }, r) => [{ cls: "l-strike", strokes: [drawnIn(1.9, { d: ln(r, 10, h / 2 + 3, w - 10, h / 2 - 2, 1.4), width: 3.2, color: "var(--pen)" })] }]} />
                  Phone check<span class="visually-hidden"> removed</span>
                </span>
                <Mark level="strong" seed="approval">
                  Needs approval
                </Mark>
              </li>
            </ul>
          </div>
        </div>
        <Sketch
          seed="the check that went"
          draw={(_, r) => {
            const [sheet, hole, asks] = (["sheet", "hole", "asks"] as const).map((name) => lines.at(name));
            if (!sheet || !hole || !asks) return [];
            // Beside the sheets it points into the hole, else up at the sheet from under it.
            const strokes =
              asks.left > hole.right
                ? arrow(r, [asks.left - 12, asks.middle], [(asks.left + hole.right) / 2, asks.middle + 8], [hole.right - 18, hole.top + 20], 2.4)
                : arrow(r, [asks.left + 30, asks.top - 6], [asks.left + 14, (asks.top + sheet.bottom) / 2], [asks.left + 34, sheet.bottom + 8], 2.4);
            return [{ cls: "l-to-gap", strokes }];
          }}
        />
      </div>
    </section>
  );
}
