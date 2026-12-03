// A sidebar: the one region of a shell page that scrolls. It holds a list with a current item,
// which j, k and the arrows move (Home and End to its ends) and Enter opens, and it scrolls
// itself only as far as keeps that item in view, so the page around it never moves.

import { type JSX, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";
import { kept, moveOf, stepped } from "./keys";
import { paletteOpen, typing } from "./Palette";

/** Room kept around the current item when the sidebar scrolls to it. */
const ROOM = 24;

/** A sidebar of `length` items, called `label`. `children` draws them, each with `data-item` set
 * to its place, given which is current and a way to make one current (a click). `onOpen` opens an
 * item at Enter. */
export function Sidebar(props: {
  label: string;
  length: number;
  onOpen?: (at: number) => void;
  children: (current: () => number, select: (at: number) => void) => JSX.Element;
}) {
  let side!: HTMLDivElement;
  const [current, setCurrent] = createSignal(0);
  // Items come and go as the page updates; the current one stays within them.
  createEffect(on(() => props.length, (n) => setCurrent((at) => stepped(at, 0, n))));
  createEffect(
    on(current, (at) => {
      const item = side.querySelector<HTMLElement>(`[data-item="${at}"]`);
      if (!item) return;
      if (at === 0) {
        side.scrollTop = 0;
        return;
      }
      const top = item.getBoundingClientRect().top - side.getBoundingClientRect().top + side.scrollTop;
      side.scrollTop = kept({ top: side.scrollTop, height: side.clientHeight }, { top, height: item.offsetHeight }, ROOM);
    }),
  );
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      const by = moveOf(e.key);
      if (by !== undefined) setCurrent((at) => stepped(at, by, props.length));
      else if (e.key === "Home") setCurrent(stepped(0, 0, props.length));
      else if (e.key === "End") setCurrent(stepped(props.length - 1, 0, props.length));
      // A focused link or button opens on its own Enter.
      else if (e.key === "Enter" && props.onOpen && !(e.target instanceof Element && e.target.closest("a, button"))) {
        if (current() >= 0) props.onOpen(current());
      } else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  return (
    <div ref={side} class="bp-side" data-sidebar role="region" aria-label={props.label}>
      {props.children(current, (at) => setCurrent(stepped(at, 0, props.length)))}
    </div>
  );
}
