// Where the parts of a drawing stand, for a pencil line that runs from one element to another:
// measured against the element the line is drawn over, and again whenever any of them changes
// size or a font comes in, so the line follows as words wrap and the page narrows.

import { createSignal, onCleanup, onMount } from "solid-js";

/** An element's edges and middle, from the top left of what it is drawn over. */
export type Box = { left: number; right: number; top: number; bottom: number; middle: number };

export function createBoxes<Name extends string>() {
  let over: HTMLElement | undefined;
  const parts = new Map<Name, HTMLElement>();
  const [boxes, setBoxes] = createSignal<ReadonlyMap<Name, Box>>(new Map(), { equals: same });
  const measure = () => {
    if (!over) return;
    const from = over.getBoundingClientRect();
    const next = new Map<Name, Box>();
    for (const [name, part] of parts) {
      const r = part.getBoundingClientRect();
      if (!part.isConnected || r.width === 0) continue;
      const top = r.top - from.top;
      const bottom = r.bottom - from.top;
      next.set(name, { left: r.left - from.left, right: r.right - from.left, top, bottom, middle: (top + bottom) / 2 });
    }
    setBoxes(next);
  };
  const watch = new ResizeObserver(measure);
  onMount(() => {
    if (over) watch.observe(over);
    for (const part of parts.values()) watch.observe(sized(part));
    // Words in another font are wider or narrower, while the block they stand in stays the same.
    document.fonts.addEventListener("loadingdone", measure);
    measure();
  });
  onCleanup(() => {
    watch.disconnect();
    document.fonts.removeEventListener("loadingdone", measure);
  });
  return {
    /** The element the lines are drawn over. */
    host: (e: HTMLElement) => {
      over = e;
    },
    /** Names a part, as its `ref`. */
    part: (name: Name) => (e: HTMLElement) => {
      parts.set(name, e);
    },
    /** Where a part stands; none before it is measured or while it does not show. */
    at: (name: Name) => boxes().get(name),
  };
}

/** What changes size with a part: words that run on in a line never say so themselves, only the
 * block they wrap in does. */
const sized = (part: HTMLElement) => (getComputedStyle(part).display === "inline" ? (part.parentElement ?? part) : part);

function same<Name>(a: ReadonlyMap<Name, Box>, b: ReadonlyMap<Name, Box>): boolean {
  if (a.size !== b.size) return false;
  for (const [name, x] of a) {
    const y = b.get(name);
    if (!y || x.left !== y.left || x.right !== y.right || x.top !== y.top || x.bottom !== y.bottom) return false;
  }
  return true;
}
