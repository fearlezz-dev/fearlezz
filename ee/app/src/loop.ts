// A loop of numbered steps that plays only while its element is on the screen: a landing
// page's demonstration starts when a person scrolls to it and rests when they scroll past.
// Without motion it holds its last step, which shows where the demonstration ends.

import { type Accessor, createSignal, onCleanup } from "solid-js";

/** Whether the person asked for less motion. */
export function still(): boolean {
  return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}

/** Steps `0` to `count - 1`, one every `every` milliseconds, then `hold` more steps' time on
 * the last before it starts over; `watch` is the element whose sight starts and rests it. */
export function loop(count: number, every: number, hold = 2): { step: Accessor<number>; watch: (el: HTMLElement) => void } {
  const calm = still();
  const [step, setStep] = createSignal(calm ? count - 1 : 0);
  let timer: ReturnType<typeof setInterval> | undefined;
  let tick = 0;
  const play = () => {
    if (timer) return;
    timer = setInterval(() => {
      tick = (tick + 1) % (count + hold);
      setStep(Math.min(tick, count - 1));
    }, every);
  };
  const rest = () => {
    clearInterval(timer);
    timer = undefined;
  };
  let seen: IntersectionObserver | undefined;
  const watch = (el: HTMLElement) => {
    if (calm || typeof IntersectionObserver !== "function") {
      if (!calm) play();
      return;
    }
    seen = new IntersectionObserver(([entry]) => (entry?.isIntersecting ? play() : rest()), { threshold: 0.35 });
    seen.observe(el);
  };
  onCleanup(() => {
    rest();
    seen?.disconnect();
  });
  return { step, watch };
}

/** Whether `watch`'s element has come into sight once: a reveal that plays a single time. Without
 * motion it is in sight from the start. */
export function seen(): { shown: Accessor<boolean>; watch: (el: HTMLElement) => void } {
  const calm = still();
  const [shown, setShown] = createSignal(calm);
  let seer: IntersectionObserver | undefined;
  const watch = (el: HTMLElement) => {
    if (calm) return;
    if (typeof IntersectionObserver !== "function") {
      setShown(true);
      return;
    }
    seer = new IntersectionObserver(
      ([entry]) => {
        if (!entry?.isIntersecting) return;
        setShown(true);
        seer?.disconnect();
      },
      { threshold: 0.3 },
    );
    seer.observe(el);
  };
  onCleanup(() => seer?.disconnect());
  return { shown, watch };
}
