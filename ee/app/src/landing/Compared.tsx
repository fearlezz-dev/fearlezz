// What changed, and nothing else: the checkout before and after, side by side. The old one loses
// what the customer typed, so its letters fall out of it and lie on the edge of the next sheet;
// paying again there does it again. On a phone the two lie on each other and flip in place, by
// themselves once and then by two buttons; without motion they stand one under the other, so
// nothing is only there after a flip.

import { For, createSignal, onCleanup } from "solid-js";
import { Button } from "../parts/Button";
import { Checkout } from "./Shop";
import { Tick } from "./Tick";
import { createPlay, moves } from "./play";

type Side = "before" | "after";
const SIDES = [
  ["before", "Before"],
  ["after", "After"],
] as const;

export function Compared() {
  let drawing!: HTMLDivElement;
  const flips = moves();
  const [side, setSide] = createSignal<Side>("before");
  let turn: ReturnType<typeof setTimeout> | undefined;
  /** Whether a person took over, by a choice or by being in one of the two; then nothing flips. */
  let taken = false;
  const take = () => {
    taken = true;
    clearTimeout(turn);
  };
  // The details stand in the old form until a person is there to see them go.
  const [fallen, setFallen] = createSignal(!flips);
  let spilling: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => {
    clearTimeout(turn);
    clearTimeout(spilling);
  });
  createPlay(
    () => drawing,
    () => {
      clearTimeout(spilling);
      spilling = setTimeout(() => setFallen(true), 500);
      if (!taken) turn = setTimeout(() => setSide("after"), 3400);
    },
  );
  const payAgain = () => {
    take();
    clearTimeout(spilling);
    setFallen(false);
    spilling = setTimeout(() => setFallen(true), 1150);
  };
  /** Also what has the focus is shown, so it stays there when a wide page becomes a narrow one. */
  const show = (to: Side) => {
    take();
    setSide(to);
  };
  return (
    <section id="proof" class="l-part l-compare" aria-labelledby="l-proof-title">
      <h2 id="l-proof-title">What would your customer see?</h2>
      <p class="l-say">A payment fails. See the old page and the new one, with no branch to check out and nothing to click through.</p>
      <div class="l-flips" classList={{ "is-on": flips }} role="group" aria-label="Show the page">
        <For each={SIDES}>
          {([to, word]) => (
            <Button kind={side() === to ? "filled" : "outline"} seed={`show ${to}`} aria-pressed={side() === to} onClick={() => show(to)} data-to={to}>
              {word}
            </Button>
          )}
        </For>
      </div>
      {/* On the way up, not down: a touch that scrolls the page is cancelled and never comes up. */}
      <div ref={drawing} onPointerUp={take} class="l-sides" classList={{ "l-flip": flips }} data-side={side()}>
        <figure class="l-side is-before" onFocusIn={() => show("before")}>
          <figcaption>
            <Tick sign="no" seed="before" at={0.2} />
            Before: details gone
          </figcaption>
          <Checkout details="gone" fallen={fallen()} onPay={payAgain} />
        </figure>
        <figure class="l-side is-after" onFocusIn={() => show("after")}>
          <figcaption>
            <Tick sign="yes" seed="after" at={2.4} />
            After: details kept
          </figcaption>
          <Checkout details="kept" onPay={take} />
        </figure>
      </div>
    </section>
  );
}
