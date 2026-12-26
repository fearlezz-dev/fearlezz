// Pointing at what is wrong: a recording stopped at its bad moment with a person's note on it,
// what of that the agent gets, and the recording the next run brings. The note changes nothing by
// itself, and whether the new recording is right stays the person's to say, so both runs stand
// here from the start.

import { Sketch } from "../draw/Sketch";
import { createBoxes } from "../draw/boxes";
import { box } from "../draw/pencil";
import { Button } from "../parts/Button";
import { Phone } from "./Shop";
import { arrow, drawnIn, ring } from "./lines";
import { createPlay, moves } from "./play";

export function Recording() {
  let film!: HTMLDivElement;
  let next!: HTMLElement;
  const lines = createBoxes<"phone" | "pay" | "note" | "got" | "next">();
  const first = createPlay(() => film);
  // On a phone the next run stands far below, so it plays when it is reached itself.
  const second = createPlay(() => next);
  const again = () => {
    first.again();
    second.again();
    film.scrollIntoView({ block: "nearest" });
  };
  return (
    <section class="l-part l-point l-blue l-sheet" aria-labelledby="l-point-title">
      <div
        ref={(e) => {
          film = e;
          lines.host(e);
        }}
        class="l-film"
        data-film
      >
        <div class="l-stop">
          <h2 id="l-point-title">Not right yet? Point at it.</h2>
          <p class="l-say">Stop a recording where it goes wrong, circle the spot and say it in your own words.</p>
          <div class="l-acts" hidden={!moves()}>
            <Button kind="outline" seed="play again" onClick={again} data-again>
              Play it again
            </Button>
          </div>
        </div>
        <figure class="is-now">
          <figcaption>This run</figcaption>
          <Phone button="covered" phoneRef={lines.part("phone")} payRef={lines.part("pay")} />
          <div class="l-time" aria-hidden="true">
            <div class="l-head" />
            <span>0:03</span>
          </div>
        </figure>
        <p class="l-hand l-note">
          <span class="visually-hidden">Your note: </span>
          {/* The arrow starts from the words, not from the space around them. */}
          <span ref={lines.part("note")} data-note>
            The keyboard hides the Pay button.
          </span>
        </p>
        <div class="l-told">
          <div ref={lines.part("got")} class="l-got" data-framed data-got>
            <Sketch seed="what the agent gets" draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 8), width: 1.8, color: "var(--ink)" }] }]} />
            <p>
              <b>Your agent gets the picture, the moment and your words.</b>
            </p>
            <p>It works on a fix, then the checks run again.</p>
          </div>
        </div>
        <figure
          ref={(e) => {
            next = e;
            lines.part("next")(e);
          }}
          class="is-next"
          data-next
        >
          <figcaption>The next run</figcaption>
          <Phone button="clear" />
          <p class="l-after">You see the button now. You decide if it’s right.</p>
        </figure>
        <Sketch
          seed="the note"
          draw={(_, r) => {
            const [phone, pay, note, got, next] = (["phone", "pay", "note", "got", "next"] as const).map((name) => lines.at(name));
            if (!phone || !pay || !note || !got || !next) return [];
            // What shows of the button above the keyboard.
            const spot = pay.top + 14;
            const middle = (next.left + next.right) / 2;
            const ringed = { cls: "l-ring", strokes: [drawnIn(2, { d: ring(r, [(phone.left + phone.right) / 2, spot], (phone.right - phone.left) * 0.46, 30), width: 3.6, color: "var(--paper-pen)" })] };
            // Beside each other the note stands left of the phone, else under it.
            return note.right < phone.left
              ? [
                  ringed,
                  { cls: "l-to-spot", strokes: arrow(r, [note.right + 12, note.middle], [phone.left - 26, note.middle - 4], [phone.left - 8, spot + 8], 2.5) },
                  { cls: "l-to-agent", strokes: arrow(r, [phone.right + 8, spot - 40], [phone.right + 22, got.middle + 20], [got.left - 12, got.middle], 3.1) },
                  { cls: "l-to-next", strokes: arrow(r, [middle, got.bottom + 10], [middle + 10, (got.bottom + next.top) / 2], [middle, next.top - 8], 3.7) },
                ]
              : [
                  ringed,
                  { cls: "l-to-spot", strokes: arrow(r, [phone.right - 24, note.top - 6], [phone.right + 52, phone.bottom - 50], [phone.right + 8, spot + 4], 2.5) },
                  { cls: "l-to-agent", strokes: arrow(r, [note.left + 34, note.bottom + 10], [note.left + 25, (note.bottom + got.top) / 2], [note.left + 35, got.top - 12], 3.1) },
                  { cls: "l-to-next", strokes: arrow(r, [middle, got.bottom + 12], [middle - 9, (got.bottom + next.top) / 2], [middle, next.top - 10], 3.7) },
                ];
          }}
        />
      </div>
    </section>
  );
}
