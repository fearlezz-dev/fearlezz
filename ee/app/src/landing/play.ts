// The page's own motion: a drawing whose strokes draw in, in the order they are read, once, when
// a person reaches it. Only strokes and the recording wait (landing.css); words never do. An
// element without `data-drawn` is whole, which is how it stands without motion.

import { onCleanup, onMount } from "solid-js";

/** Whether this person's browser wants motion. */
export const moves = () => !matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Plays what is drawn in `drawing()` once it stands in the window's upper two thirds. `began`
 * runs when it does, and never without motion. */
export function createPlay(drawing: () => HTMLElement, began?: () => void) {
  let watch: IntersectionObserver | undefined;
  let gone = false;
  onMount(() => {
    if (!moves()) return;
    const e = drawing();
    e.dataset.drawn = "wait";
    watch = new IntersectionObserver(
      (seen) => {
        if (!seen.some((s) => s.isIntersecting)) return;
        watch?.disconnect();
        e.dataset.drawn = "run";
        began?.();
      },
      { rootMargin: "0px 0px -35% 0px" },
    );
    // A font that comes in moves the words, and a stroke drawn again for that does not draw in.
    void document.fonts.ready.then(() => {
      if (!gone) watch?.observe(e);
    });
  });
  onCleanup(() => {
    gone = true;
    watch?.disconnect();
  });
  return {
    /** Plays it from its start again. */
    again: () => {
      if (!moves()) return;
      watch?.disconnect();
      const e = drawing();
      e.dataset.drawn = "wait";
      // Once it is seen at its start; then it plays when it is reached, as the first time.
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          if (!gone) watch?.observe(e);
        }),
      );
    },
  };
}
