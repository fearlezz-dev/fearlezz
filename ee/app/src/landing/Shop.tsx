// The made up shop the landing page takes its examples from, in the shop's own style, not
// Fearlezz's: its checkout after a payment failed, and its payment page on a phone. Every detail
// in it is made up.

import { For, type JSX, Show, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";
import { Sketch } from "../draw/Sketch";
import { box, seeded } from "../draw/pencil";
import { heap } from "./heap";
import { drawnIn } from "./lines";
import { moves } from "./play";

const DETAILS = [
  ["Name", "Robin Vale"],
  ["Street", "Canal 12"],
  ["City", "Utrecht"],
  ["Postcode", "3511 AB"],
] as const;

/** The checkout after a failed payment. Its details are kept, or they fall out of it, onto the
 * floor of the figure it stands in. A customer can pay again, which fails again: where motion is
 * wanted the button works, and calls `onPay`. */
export function Checkout(props: { details: "kept" | "gone"; fallen?: boolean; onPay?: () => void }) {
  const kept = () => props.details === "kept";
  let shop!: HTMLDivElement;
  let error!: HTMLDivElement;
  let form!: HTMLDivElement;
  const [tries, setTries] = createSignal(0);
  // Empty for a moment on each try, so a reader hears the same words again.
  const [said, setSaid] = createSignal("");
  let saying: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(saying));
  if (!kept()) spill(() => form, () => shop.parentElement!, () => props.fallen ?? true, tries);
  const pay = () => {
    setTries((n) => n + 1);
    props.onPay?.();
    setSaid("");
    clearTimeout(saying);
    saying = setTimeout(() => setSaid(`The payment failed again. The details are ${kept() ? "still there" : "gone again"}.`), kept() ? 200 : 1200);
    if (moves()) error.animate([0, -7, 6, -4, 3, 0].map((x) => ({ transform: `translateX(${x}px)` })), { duration: 420, delay: kept() ? 0 : 1000 });
  };
  return (
    <div ref={shop} class="l-shop" data-details={props.details}>
      <p class="visually-hidden">The payment failed, and the customer’s name, street, city and postcode are {kept() ? "still filled in" : "gone"}.</p>
      <div class="l-shop-title" aria-hidden="true">
        Checkout
      </div>
      <div ref={error} class="l-shop-error" aria-hidden="true">
        Payment failed. Please try again.
      </div>
      <div ref={form} class="l-fields" aria-hidden="true">
        <Sketch
          seed={`details ${props.details}`}
          draw={({ w, h }, r) => [{ strokes: [drawnIn(kept() ? 2.6 : 1.9, { d: box(r, -10, -9, w + 20, h + 20, 7, 1.3), width: 3, color: kept() ? "var(--ok)" : "var(--pen)" })] }]}
        />
        <For each={DETAILS}>
          {([label, value]) => (
            <div>
              <span>{label}</span>
              <i>
                <Show when={!kept()} fallback={value}>
                  <For each={[...value]}>{(letter) => (letter === " " ? <>&nbsp;</> : <s class="l-letter">{letter}</s>)}</For>
                </Show>
              </i>
            </div>
          )}
        </For>
      </div>
      <Show when={moves()} fallback={<Go>Pay again</Go>}>
        <button type="button" class="l-shop-go" onClick={pay} aria-label={`Pay again on the ${kept() ? "new" : "old"} page`}>
          Pay again
        </button>
      </Show>
      <p role="status" class="visually-hidden">
        {said()}
      </p>
    </div>
  );
}

const Go = (props: { children: JSX.Element }) => (
  <div class="l-shop-go" aria-hidden="true">
    {props.children}
  </div>
);

/** Lets the letters of a form fall onto the floor of `room()` while `fallen()`, and puts them back
 * in their fields when not. Each fall makes another heap. */
function spill(form: () => HTMLElement, room: () => HTMLElement, fallen: () => boolean, tries: () => number) {
  const letters = () => [...form().querySelectorAll<HTMLElement>(".l-letter")];
  /** What takes each letter from its place in its field to where it lies. */
  const lie = () => {
    const all = letters();
    const over = room().getBoundingClientRect();
    const size = over.width < 420 ? 25 : 28;
    const at = heap(seeded(`letters ${tries()}`), all.length, size, over.width * 0.14, over.width * 0.8);
    return all.map((letter, n) => {
      const field = letter.parentElement!.getBoundingClientRect();
      const { x, up, turn } = at[n]!;
      const left = field.left - over.left + letter.offsetLeft + letter.offsetWidth / 2;
      const top = field.top - over.top + letter.offsetTop + letter.offsetHeight / 2;
      return { letter, x: x - left, y: over.height - up - top, turn, order: n };
    });
  };
  const put = (to: { x: number; y: number; turn: number }, up = 0, turned = 0) => `translate(${to.x.toFixed(1)}px, ${(to.y - up).toFixed(1)}px) rotate(${(to.turn + turned).toFixed(1)}deg) scale(1.7)`;
  const settle = () => {
    for (const to of lie()) to.letter.style.transform = fallen() ? put(to) : "";
  };
  /** Where each letter is seen now, also halfway through a motion, which ends here. */
  const stop = () => {
    const from = letters().map((letter) => getComputedStyle(letter).transform);
    for (const letter of letters()) for (const motion of letter.getAnimations()) motion.cancel();
    return from;
  };
  const fall = () => {
    if (!moves()) return settle();
    const r = seeded(`fall ${tries()}`);
    const from = stop();
    for (const to of lie()) {
      const rests = put(to);
      to.letter.style.transform = rests;
      to.letter.animate(
        [
          { transform: from[to.order]!, easing: "cubic-bezier(0.55, 0, 0.9, 0.55)" },
          { transform: put(to, 0, -20), offset: 0.7, easing: "cubic-bezier(0.2, 0.6, 0.5, 1)" },
          { transform: put(to, 20, -8), offset: 0.84, easing: "cubic-bezier(0.5, 0, 0.8, 0.5)" },
          { transform: rests },
        ],
        { duration: 850 + r(0, 250), delay: to.order * 22 + r(0, 160), fill: "backwards" },
      );
    }
  };
  /** Back in the fields one by one, as a customer types them in again. */
  const typeIn = () => {
    if (!moves()) return settle();
    const from = stop();
    for (const { letter, order } of lie()) {
      letter.style.transform = "";
      letter.animate([{ transform: from[order]! }, { transform: "none" }], { duration: 380, delay: order * 14, easing: "cubic-bezier(0.3, 0.9, 0.3, 1)", fill: "backwards" });
    }
  };
  onMount(() => {
    const watch = new ResizeObserver(settle);
    watch.observe(room());
    void document.fonts.ready.then(settle);
    onCleanup(() => watch.disconnect());
    // A letter hops when a pointer comes by.
    const hop = (e: PointerEvent) => {
      const letter = e.target as HTMLElement;
      if (!moves() || !fallen() || !letter.classList.contains("l-letter") || letter.getAnimations().length) return;
      const lies = letter.style.transform;
      letter.animate([{ transform: lies }, { transform: `translateY(-26px) ${lies} rotate(50deg)`, easing: "ease-in" }, { transform: lies }], { duration: 420, easing: "ease-out" });
    };
    form().addEventListener("pointerover", hop);
  });
  createEffect(on(fallen, (now) => (now ? fall() : typeIn()), { defer: true }));
}

/** The payment page on a phone with its keyboard open, which covers the Pay button or not. */
export function Phone(props: { button: "covered" | "clear"; phoneRef?: (e: HTMLElement) => void; payRef?: (e: HTMLElement) => void }) {
  const clear = () => props.button === "clear";
  return (
    <div
      ref={(e) => props.phoneRef?.(e)}
      class="l-phone"
      role="img"
      aria-label={
        clear()
          ? "The new recording at the same moment. The Pay button stands above the keyboard."
          : "A recording of a payment page on a phone, stopped at 3 seconds. The keyboard covers the Pay button."
      }
    >
      <div class="l-form">
        <b>Payment</b>
        <span>Card number</span>
        <i>4242 42</i>
      </div>
      <div ref={(e) => props.payRef?.(e)} class="l-pay" data-pay>
        <Sketch
          seed="the button, clear"
          draw={({ w, h }, r) => (clear() ? [{ strokes: [drawnIn(4.9, { d: box(r, -6, -6, w + 12, h + 12, 5, 1.3), width: 3.4, color: "var(--paper-ok)" })] }] : [])}
        />
        <span class="over">Pay € 42.00</span>
      </div>
      <div class="l-keys" data-keys>
        <For each={["1", "2", "3", "4", "5", "6", "7", "8", "9", "", "0", ""]}>{(key) => <b>{key}</b>}</For>
      </div>
    </div>
  );
}
