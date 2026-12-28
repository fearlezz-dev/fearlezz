// The review never scrolls, but for a film with words on it on a short phone: the room above the verdict holds the sheets of the drawing, each as
// big as its picture, centred with paper around them. A picture gets the height the room leaves
// once its sheet's title strip and its own controls (the scale bar, a film's timeline, the
// legend) and what stacks beside its sheet are laid out, so stepping through pictures always
// shows the whole of each with its review.

/** The least a picture is given, so a window crowded with notes still shows one. */
const LEAST = 120;

const px = (v: string) => Number.parseFloat(v) || 0;
const shown = (e: Element) => e.getClientRects().length > 0 && getComputedStyle(e).position !== "absolute";
/** The height an element is laid out at. A sheet slides in slightly turned, and what the browser
 * says of its place on the screen (`getBoundingClientRect`) is then of the turned one. */
const tall = (e: Element) => {
  const s = getComputedStyle(e);
  const edges = s.boxSizing === "border-box" ? 0 : px(s.paddingTop) + px(s.paddingBottom) + px(s.borderTopWidth) + px(s.borderBottomWidth);
  return px(s.height) + edges;
};
/** Where an element is laid out in `hold`, an offset parent around it, whatever slides. */
function laid(e: HTMLElement, hold: Element | null): { top: number; bottom: number; right: number } {
  let [top, left] = [e.offsetTop, e.offsetLeft];
  for (let p = e.offsetParent as HTMLElement | null; p && p !== hold; p = p.offsetParent as HTMLElement | null) {
    top += p.offsetTop + p.clientTop;
    left += p.offsetLeft + p.clientLeft;
  }
  return { top, bottom: top + e.offsetHeight, right: left + e.offsetWidth };
}
/** Whether two boxes with one parent share no height, so one stacks above the other. */
const stacked = (a: Element, b: Element) => {
  if (!(a instanceof HTMLElement && b instanceof HTMLElement)) return false;
  const above = (x: HTMLElement, y: HTMLElement) => x.offsetTop + x.offsetHeight <= y.offsetTop + 1;
  return above(a, b) || above(b, a);
};

/** What `box` spends of its height on itself and on what stacks beside `child`: its padding,
 * borders, and each shown child above or below it with the gap before it. */
function spent(box: Element, child: Element): number {
  const style = getComputedStyle(box);
  const others = [...box.children].filter((c) => c !== child && shown(c) && stacked(c, child));
  const edges = px(style.paddingTop) + px(style.paddingBottom) + px(style.borderTopWidth) + px(style.borderBottomWidth);
  return edges + others.reduce((n, c) => n + tall(c) + px(style.rowGap), 0);
}

/** The height each picture in the review `table` may take: the least any shown sheet leaves its
 * picture. It is read from the room the sheets sit in, which the window and the controls size and
 * the pictures never do, so setting it changes nothing it is read from. None when it shows no
 * picture. */
export function fitOf(table: HTMLElement): number | undefined {
  const plates = [...table.querySelectorAll<HTMLElement>("figure.plate")].filter((p) => p.getClientRects().length > 0);
  const rooms = plates.flatMap((plate) => {
    const room = plate.closest<HTMLElement>(".plates");
    const frame = [...plate.children].find((c) => c.classList.contains("frame"));
    if (!room || !frame) return [];
    let left = room.clientHeight;
    for (let child: Element = frame, box = plate; ; child = box, box = box.parentElement!) {
      left -= spent(box, child);
      if (box === room) break;
    }
    const edge = getComputedStyle(frame);
    left -= px(edge.marginTop) + px(edge.marginBottom) + px(edge.borderTopWidth) + px(edge.borderBottomWidth) + px(edge.paddingTop) + px(edge.paddingBottom);
    return [left];
  });
  if (!rooms.length) return undefined;
  return Math.max(LEAST, Math.floor(Math.min(...rooms)));
}

/** Sets each sheet's `--hug`: the width its picture takes at height `fit`, with the picture
 * frame's side margins and borders, so a sheet is as wide as its picture and no wider (the CSS
 * keeps it within the room). Then puts the grow button at the top right corner of the first row
 * of sheets, on their title strips. Neither feeds back into `fitOf`: a sheet's width moves no
 * height it reads, since a title strip keeps its name on one line. */
function hug(table: HTMLElement, fit: number) {
  const plates = [...table.querySelectorAll<HTMLElement>("figure.plate")].filter((p) => p.getClientRects().length > 0);
  for (const plate of plates) {
    const frame = [...plate.children].find((c) => c.classList.contains("frame"));
    const edge = frame && getComputedStyle(frame);
    const [w, h] = [px(edge?.getPropertyValue("--w") ?? ""), px(edge?.getPropertyValue("--h") ?? "")];
    const set = (v: string) => plate.style.getPropertyValue("--hug") !== v && (v ? plate.style.setProperty("--hug", v) : plate.style.removeProperty("--hug"));
    if (!edge || !w || !h) {
      set("");
      continue;
    }
    const sides = px(edge.marginLeft) + px(edge.marginRight) + px(edge.borderLeftWidth) + px(edge.borderRightWidth);
    set(`${Math.ceil((fit * w) / h + sides)}px`);
  }
  const grow = table.querySelector<HTMLElement>("[data-full-screen]");
  const hold = grow?.offsetParent;
  if (!grow || !hold || !plates.length) return;
  const at = plates.map((p) => laid(p, hold));
  const row = at.filter((r) => Math.abs(r.top - at[0]!.top) < 2);
  const top = `${at[0]!.top}px`;
  const right = `${hold.clientWidth - Math.max(...row.map((r) => r.right))}px`;
  if (grow.style.top !== top) grow.style.top = top;
  if (grow.style.right !== right) grow.style.right = right;
}

/** Says on the room of `table`'s sheets, as `--shot-top` and `--shot-right`, where the stamp of
 * looks right goes: near the top right corner of the picture, or of a text, whatever controls stand
 * above or under it. It moves nothing that `fitOf` or `hug` read. */
function stampAt(table: HTMLElement) {
  const room = table.querySelector<HTMLElement>(".stage-hold");
  const shot = [...table.querySelectorAll<HTMLElement>("figure.plate > .frame, .plates > .diff-lines")].filter((e) => e.getClientRects().length > 0).at(-1);
  if (!room) return;
  const at = shot && laid(shot, room);
  const set = (name: string, v: number | undefined) => (v === undefined ? room.style.removeProperty(name) : room.style.setProperty(name, `${Math.round(v)}px`));
  set("--shot-top", at && at.top + shot.offsetHeight * 0.12);
  set("--shot-right", at && room.clientWidth - at.right + shot.offsetWidth * 0.06);
}

/** Keeps `--fit` on full screen `table` as its pictures' height while it is laid out anew: a
 * picture or note arriving, the window resized. Stops when the returned function is called. */
export function fitting(table: HTMLElement): () => void {
  let frame = 0;
  const fit = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      const h = fitOf(table);
      if (h !== undefined) {
        const was = Number.parseFloat(table.style.getPropertyValue("--fit"));
        // The room does not depend on the pictures' height, so this settles at once.
        if (!(Math.abs(was - h) < 1)) table.style.setProperty("--fit", `${h}px`);
        hug(table, h);
      }
      stampAt(table);
    });
  };
  const sizes = new ResizeObserver(fit);
  // Only what is new is observed, and what left no longer. Observing an element again starts it
  // over at no size, and the pencil layers redraw inside resize callbacks: starting the table
  // over then, shallower than what is being delivered, is a resize loop.
  let watched = new Set<Element>();
  const watch = () => {
    const now = new Set<Element>([table, ...table.children, ...table.querySelectorAll(".stage > *, .verdict > *, .plates, .plates > *, .plates > * > *, figure.plate, figure.plate > *")]);
    for (const e of watched) if (!now.has(e)) sizes.unobserve(e);
    for (const e of now) if (!watched.has(e)) sizes.observe(e);
    watched = now;
  };
  const changes = new MutationObserver(() => {
    watch();
    fit();
  });
  changes.observe(table, { childList: true, subtree: true });
  watch();
  fit();
  return () => {
    cancelAnimationFrame(frame);
    sizes.disconnect();
    changes.disconnect();
    table.style.removeProperty("--fit");
  };
}
