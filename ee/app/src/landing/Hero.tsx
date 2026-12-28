// The top of the landing page: on paper what an agent says of its work, on the blueprint what the
// proof shows of each thing it said, with an arrow from one to the other. The three come out
// differently on purpose: one shown, one that only a person can judge, one that did not run. Said
// to be an example; no run sends the host such a list.

import { For, type JSX } from "solid-js";
import { type Layer, Sketch, type Size } from "../draw/Sketch";
import { type Box, createBoxes } from "../draw/boxes";
import { type Rng, box, hatch, ln } from "../draw/pencil";
import { LinkButton } from "../parts/Button";
import { Mark } from "../parts/Mark";
import { Drawn } from "./Tick";
import { drawnIn, head, ticked } from "./lines";
import { createPlay } from "./play";

type Claim = {
  /** What the agent says. */
  says: string;
  /** How the proof answers: its picture, its mark, and in words. */
  picture: (size: Size, r: Rng, at: number) => Layer[];
  mark: () => JSX.Element;
  title: string;
  shows: string;
};

const CLAIMS: readonly Claim[] = [
  {
    says: "The customer’s details are kept.",
    picture: kept,
    mark: () => (
      <Mark level="normal" tone="ok" seed="shown">
        Shown
      </Mark>
    ),
    title: "They are still there",
    shows: "The test failed on the old checkout and passes on the new one.",
  },
  {
    says: "The error is easy to spot.",
    picture: looked,
    mark: () => (
      <Mark level="strong" seed="waits">
        Waits for your look
      </Mark>
    ),
    title: "That’s for you to say",
    shows: "Here is the screenshot. No test can judge it for you.",
  },
  {
    says: "All tests pass.",
    picture: skipped,
    mark: () => (
      <Mark level="normal" seed="skipped">
        Warning
      </Mark>
    ),
    title: "One test was skipped",
    shows: "Nothing checked if the customer can pay again.",
  },
];

/** When the drawing comes to a claim, in seconds: each is read before the next. */
const turnOf = (n: number) => n * 0.9;

export function Hero() {
  let open!: HTMLDivElement;
  createPlay(() => open);
  const lines = createBoxes<`says ${number}` | `shows ${number}`>();
  return (
    <div class="l-hero">
      {/* The blueprint half, where the page is wide enough for two. */}
      <div class="l-half l-sheet" />
      <div
        ref={(e) => {
          open = e;
          lines.host(e);
        }}
        class="l-open"
      >
        <h1>
          <span>
            Your agent says <br />
            it’s done.{" "}
          </span>
          <span class="l-blue">
            Did you get what <br />
            you asked for?
          </span>
        </h1>
        <div class="l-intro">
          <p class="l-say">
            Fearlezz puts your agent’s screenshots, recordings and test results in one place. See what changed and what still needs your eyes, without trying it all yourself.
          </p>
          <div class="l-acts">
            <LinkButton kind="filled" href="#proof" seed="see the proof">
              See the proof
            </LinkButton>
            <LinkButton kind="outline" href="#setup" seed="set up">
              Set up Fearlezz
            </LinkButton>
          </div>
        </div>
        <div class="l-message" data-message>
          <p>Done!</p>
          <ul aria-label="What your agent says">
            <For each={CLAIMS}>
              {(claim, n) => (
                <li>
                  <span ref={lines.part(`says ${n()}`)} data-says>
                    <Sketch seed={claim.says} draw={({ w, h }, r) => [{ strokes: [drawnIn(turnOf(n()), { d: ln(r, 0, h + 1, w, h + 1, 1.2), width: 2.4, color: "var(--pen)" })] }]} />
                    {claim.says}
                  </span>
                </li>
              )}
            </For>
          </ul>
        </div>
        <div class="l-shown l-blue" data-evidence>
          <p class="l-small">An example: what the proof shows</p>
          <ul>
            <For each={CLAIMS}>
              {(claim, n) => (
                <li>
                  {/* A phone has no arrows, so what was said stands above what shows it. */}
                  <p class="l-quote">“{claim.says}”</p>
                  <div ref={lines.part(`shows ${n()}`)} class="l-thumb" data-shows>
                    <Sketch
                      seed={claim.title}
                      draw={(size, r) => [{ strokes: [{ d: box(r, 1, 1, size.w - 2, size.h - 2, 6), width: 1.6, color: "var(--soft)" }] }, ...claim.picture(size, r, turnOf(n()) + 0.9)]}
                    />
                  </div>
                  <div>
                    <Drawn at={turnOf(n()) + 1.1}>{claim.mark()}</Drawn>
                    <b>{claim.title}</b>
                    <p>{claim.shows}</p>
                  </div>
                </li>
              )}
            </For>
          </ul>
        </div>
        <Sketch
          seed="claims"
          draw={(size, r) =>
            CLAIMS.flatMap((_, n) => {
              const says = lines.at(`says ${n}`);
              const shows = lines.at(`shows ${n}`);
              // Only where the two stand beside each other.
              return says && shows && shows.left > says.right ? across(size, r, says, shows, turnOf(n) + 0.3) : [];
            })
          }
        />
      </div>
    </div>
  );
}

/** The arrow from what was said to what shows it: in the paper's pen as far as the middle, where
 * the blueprint starts, and in the blueprint's from there. */
function across({ w, h }: Size, r: Rng, says: Box, shows: Box, at: number): Layer[] {
  const x = says.right + 10;
  const end = shows.left - 16;
  const bend = Math.max(60, (end - x) / 2);
  const d = `M${x.toFixed(1)} ${says.middle.toFixed(1)} C${(x + bend).toFixed(1)} ${says.middle.toFixed(1)} ${(end - bend * 0.9).toFixed(1)} ${shows.middle.toFixed(1)} ${end.toFixed(1)} ${shows.middle.toFixed(1)}`;
  const line = (color: string) => drawnIn(at, { d, width: 2.6, color });
  return [
    { cls: "l-across", clip: { x: 0, y: 0, w: w / 2, h }, strokes: [line("var(--paper-pen)")] },
    { cls: "l-across", clip: { x: w / 2, y: 0, w: w / 2, h }, strokes: [line("var(--blue-pen)")] },
    { strokes: head(r, [end, shows.middle], 0, at + 0.32, "var(--blue-pen)") },
  ];
}

/** Two fields, still filled in. */
function kept({ w, h }: Size, r: Rng, at: number): Layer[] {
  return [0.2, 0.58].map((share, k) => {
    const top = h * share;
    return {
      strokes: [
        drawnIn(at + k * 0.15, { d: box(r, 14, top, w - 28, h * 0.25, 4), width: 2, color: "var(--ok)" }),
        { d: ln(r, 24, top + h * 0.125, w * (k === 0 ? 0.66 : 0.5), top + h * 0.125, 2), width: 2.6, color: "var(--ink)" },
      ],
    };
  });
}

/** A page with an error across its top. */
function looked({ w, h }: Size, r: Rng, at: number): Layer[] {
  return [
    { opacity: 0.5, strokes: hatch(r, 14, 13, w - 28, h * 0.2, 6).map((d) => ({ d, width: 1.2, color: "var(--pen)" })) },
    { strokes: [drawnIn(at, { d: box(r, 14, 13, w - 28, h * 0.2, 3), width: 2, color: "var(--pen)" })] },
    {
      strokes: [
        ...[0.45, 0.58].map((share) => ({ d: ln(r, 14, h * share, w * 0.62, h * share, 0.8), width: 1.6, color: "var(--soft)" })),
        { d: box(r, 14, h * 0.7, w * 0.42, h * 0.18, 3), width: 1.6, color: "var(--soft)" },
      ],
    },
  ];
}

/** A list of tests, one of which did not run. */
function skipped({ w, h }: Size, r: Rng, at: number): Layer[] {
  return [0, 1, 2, 3].map((k) => {
    const y = h * (0.17 + k * 0.215);
    const ran = k !== 2;
    return {
      strokes: [
        ran ? drawnIn(at + k * 0.07, { d: ticked(14, y - 8, 16), width: 2.6, color: "var(--ok)" }) : drawnIn(at + 0.3, { d: ln(r, 16, y, 30, y, 0.4), width: 3.4, color: "var(--pen)" }),
        { d: ln(r, 42, y, w - (ran ? 20 + k * 9 : 52), y, 0.8), width: 2, color: ran ? "var(--soft)" : "var(--pen)" },
      ],
    };
  });
}
