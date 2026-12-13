// A sidebar: the one region of a shell page that scrolls. It holds a list with a current item,
// which j, k and the arrows move (Home and End to its ends) and Enter opens, and it scrolls
// itself only as far as keeps that item in view, so the page around it never moves. When its
// list runs on past its foot, a fold drawn by hand ends it there, saying how many items it hides,
// so no item is ever left cut in half at the edge.

import { type JSX, Show, createEffect, createMemo, createSignal, on, onCleanup, onMount } from "solid-js";
import { BreakLine } from "../parts/BreakLine";
import { kept, moveOf, stepped } from "./keys";
import { paletteOpen, typing } from "./Palette";

/** Room kept around the current item when the sidebar scrolls to it. */
const ROOM = 24;
/** The least height of the fold at the sidebar's foot. */
const FOLD = 32;

/** A sidebar of items named by `keys` in their order, called `label`. The current item is kept
 * by its key, so it stays the same item as items come, go or move while the page updates.
 * `children` draws the items, each with `data-item` set to its place, given which place is
 * current and a way to make a place current (a click). `onOpen` opens an item at Enter. */
export function Sidebar(props: {
  label: string;
  keys: string[];
  onOpen?: (at: number) => void;
  children: (current: () => number, select: (at: number) => void) => JSX.Element;
}) {
  let side!: HTMLDivElement;
  const [key, setKey] = createSignal<string>();
  // The place it was at, so an item that leaves hands the current place to its neighbour.
  let last = 0;
  const current = createMemo(() => {
    const at = props.keys.indexOf(key() ?? "");
    return at >= 0 ? at : stepped(last, 0, props.keys.length);
  });
  createEffect(() => (last = Math.max(0, current())));
  const select = (at: number) => {
    if (at >= 0 && at < props.keys.length) setKey(props.keys[at]);
  };
  // Moved by a key: the item takes the focus, so a screen reader says it.
  let byKey = false;
  // Whenever the current item moves, by a key or because the list changed, it stays in view.
  createEffect(
    on([current, () => props.keys], ([at]) => {
      const item = side.querySelector<HTMLElement>(`[data-item="${at}"]`);
      if (!item) return;
      if (byKey) item.focus({ preventScroll: true });
      byKey = false;
      if (at === 0) {
        side.scrollTop = 0;
        return;
      }
      const top = item.getBoundingClientRect().top - side.getBoundingClientRect().top + side.scrollTop;
      side.scrollTop = kept({ top: side.scrollTop, height: side.clientHeight - FOLD }, { top, height: item.offsetHeight }, ROOM);
    }),
  );
  // The fold, when items run on past the foot: its top is the first item that does not fit
  // whole above it, so the list ends on that item's edge, and it counts that item and those
  // after it. It stands after the list, so at the list's end every item fits and it goes.
  const [fold, setFold] = createSignal<{ hides: number; height: number }>();
  const measure = () => {
    const foot = side.getBoundingClientRect().bottom;
    const items = [...side.querySelectorAll<HTMLElement>("[data-item]")].map((item) => item.getBoundingClientRect());
    if (!items.some((box) => box.bottom > foot + 1)) return setFold(undefined);
    const cut = items.findIndex((box) => box.bottom > foot - FOLD + 1);
    const top = Math.min(items[cut]!.top, foot - FOLD);
    setFold({ hides: items.length - cut, height: Math.ceil(foot - top) });
  };
  onMount(() => {
    const seen = new ResizeObserver(measure);
    seen.observe(side);
    const grown = new MutationObserver(() => requestAnimationFrame(measure));
    grown.observe(side, { childList: true, subtree: true });
    side.addEventListener("scroll", measure, { passive: true });
    onCleanup(() => {
      seen.disconnect();
      grown.disconnect();
      side.removeEventListener("scroll", measure);
    });
  });
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      const n = props.keys.length;
      const by = moveOf(e.key);
      byKey = true;
      if (by !== undefined) select(stepped(current(), by, n));
      else if (e.key === "Home") select(stepped(0, 0, n));
      else if (e.key === "End") select(stepped(n - 1, 0, n));
      // A focused link or button opens on its own Enter.
      else if (e.key === "Enter" && props.onOpen && !(e.target instanceof Element && e.target.closest("a, button"))) {
        if (current() >= 0) props.onOpen(current());
      } else {
        byKey = false;
        return;
      }
      e.preventDefault();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  return (
    <div ref={side} class="bp-side" data-sidebar role="region" aria-label={props.label}>
      {props.children(current, select)}
      <Show when={fold()}>
        {(f) => (
          <div class="bp-side-fold" aria-hidden="true" style={{ height: `${f().height}px` }}>
            <BreakLine seed={`${props.label} fold`}>{f().hides === 1 ? "1 more below" : `${f().hides} more below`}</BreakLine>
          </div>
        )}
      </Show>
    </div>
  );
}
