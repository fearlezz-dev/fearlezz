// The review never scrolls: each plate is a sheet as tall as the room its controls leave, and
// its picture gets the height the plate has once its title strip and its own controls (the scale
// bar, a film's timeline, the legend) are laid out, so stepping through pictures always shows the
// whole of each with its review.

/** The least a picture is given, so a window crowded with notes still shows one. */
const LEAST = 120;

/** The air kept above and below a picture, between its plate's title strip and its controls. */
const AIR = 8;

const px = (v: string) => Number.parseFloat(v) || 0;

/** The height each picture in the review `table` may take: the least any shown plate leaves its
 * picture. It is read from the plates' own heights, which the window and the controls set and the
 * pictures never do, so setting it changes nothing it is read from. None when it shows no
 * picture. */
export function fitOf(table: HTMLElement): number | undefined {
  const plates = [...table.querySelectorAll<HTMLElement>("figure.plate")].filter((p) => p.getClientRects().length > 0);
  const rooms = plates.flatMap((plate) => {
    const parts = [...plate.children].filter((c) => c.getClientRects().length > 0 && getComputedStyle(c).position !== "absolute");
    const frame = parts.find((c) => c.classList.contains("frame"));
    if (!frame) return [];
    const style = getComputedStyle(plate);
    const rest = parts.filter((c) => c !== frame).reduce((n, c) => n + c.getBoundingClientRect().height, 0);
    const gaps = px(style.rowGap) * (parts.length - 1);
    const edge = getComputedStyle(frame);
    const frameEdges = px(edge.borderTopWidth) + px(edge.borderBottomWidth) + px(edge.paddingTop) + px(edge.paddingBottom);
    return [plate.clientHeight - px(style.paddingTop) - px(style.paddingBottom) - rest - gaps - frameEdges - 2 * AIR];
  });
  if (!rooms.length) return undefined;
  return Math.max(LEAST, Math.floor(Math.min(...rooms)));
}

/** Keeps `--fit` on full screen `table` as its pictures' height while it is laid out anew: a
 * picture or note arriving, the window resized. Stops when the returned function is called. */
export function fitting(table: HTMLElement): () => void {
  let frame = 0;
  const fit = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      const h = fitOf(table);
      if (h === undefined) return;
      const was = Number.parseFloat(table.style.getPropertyValue("--fit"));
      // The plates' room does not depend on the pictures' height, so this settles at once.
      if (!(Math.abs(was - h) < 1)) table.style.setProperty("--fit", `${h}px`);
    });
  };
  const sizes = new ResizeObserver(fit);
  // Only what is new is observed, and what left no longer. Observing an element again starts it
  // over at no size, and the pencil layers redraw inside resize callbacks: starting the table
  // over then, shallower than what is being delivered, is a resize loop.
  let watched = new Set<Element>();
  const watch = () => {
    const now = new Set<Element>([table, ...table.children, ...table.querySelectorAll(".stage > *, .verdict > *, figure.plate, figure.plate > *")]);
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
