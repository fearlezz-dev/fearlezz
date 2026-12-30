// The keys the shell answers on every page, decided apart from the DOM: `/` opens the palette,
// Esc returns to the overview, and a list scrolls so its current item stays in view.

import type { Place } from "../place";

/** What a key press says, as a KeyboardEvent has it. */
export type Pressed = Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey" | "defaultPrevented" | "repeat">;

/** What the page is in: a person `typing` in a field, or something `covered` over the page (the
 * palette or a dialog) that Esc closes first. */
export type Around = { typing: boolean; covered: boolean };

const plain = (e: Pressed) => !e.metaKey && !e.ctrlKey && !e.altKey && !e.defaultPrevented;

/** Whether `e` opens the palette: a plain `/` while nobody types, on any page but a share link,
 * which leads nowhere else. */
export function opensPalette(e: Pressed, place: Place, around: Pick<Around, "typing">): boolean {
  return e.key === "/" && plain(e) && !around.typing && place.kind !== "share";
}

/** Whether `e` returns to the overview: a plain Esc of its own press (a held one may just have
 * closed something on the page) that nothing on the page took, nothing covers
 * the page and nobody types, on any page but the overview itself or a share link, which only lets
 * a person look and may be all they can see. */
export function leadsHome(e: Pressed, place: Place, around: Around): boolean {
  return e.key === "Escape" && plain(e) && !e.repeat && !around.typing && !around.covered && place.kind !== "home" && place.kind !== "share";
}

type Span = { top: number; height: number };

/** How far a list showing `view` (its scroll offset and height) scrolls so `item` (its offset
 * and height within the list) is in view with `margin` of room where there is some: no further
 * than needed, and an item taller than the view shows its top. */
export function kept(view: Span, item: Span, margin = 0): number {
  const top = item.top - margin;
  const bottom = item.top + item.height + margin;
  if (item.height + 2 * margin >= view.height) return Math.max(0, Math.min(item.top, top));
  if (top < view.top) return Math.max(0, top);
  if (bottom > view.top + view.height) return bottom - view.height;
  return view.top;
}
