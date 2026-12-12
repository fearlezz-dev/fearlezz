// Full screen never scrolls: the pictures get the height the window has left once everything
// else on it (the stage's head, the strip, a film's timeline, the review below) is laid out, so
// stepping through pictures always shows the whole of each with its review.

/** The least a picture is given, so a window crowded with notes still shows one. */
const LEAST = 120;

/** The height each picture in full screen `table` may take: the window's height less what the
 * rest takes, shared by the rows of pictures (side by side is one row, stacked on a phone two).
 * None when it shows no picture. */
export function fitOf(table: HTMLElement): number | undefined {
  const frames = [...table.querySelectorAll<HTMLElement>(".layers .frame")];
  if (!frames.length) return undefined;
  // Frames that overlap from top to bottom share a row, as layered ones and those side by side
  // do, wherever between pixels they sit.
  const rows: { top: number; bottom: number }[] = [];
  for (const box of frames.map((f) => f.getBoundingClientRect()).sort((a, b) => a.top - b.top)) {
    const last = rows.at(-1);
    if (last && box.top < last.bottom - 1) last.bottom = Math.max(last.bottom, box.bottom);
    else rows.push({ top: box.top, bottom: box.bottom });
  }
  const pictures = rows.reduce((n, r) => n + r.bottom - r.top, 0);
  const style = getComputedStyle(table);
  const top = table.getBoundingClientRect().top - table.scrollTop;
  const bottom = Math.max(...[...table.children].map((c) => c.getBoundingClientRect().bottom));
  const used = bottom - top + Number.parseFloat(style.paddingBottom);
  // The space the pictures are centred in is theirs to take, not the rest's.
  const rest = used - room(table, style) - pictures;
  return Math.max(LEAST, Math.floor((table.clientHeight - rest) / rows.length));
}

/** The free space the pictures are centred in. On the work page the stage grows and centres its
 * pictures by their margins. In the review the drawing keeps its size and the table's free space
 * lies above and below it, read from where it and its neighbours sit: an auto margin can read as
 * none while the layout is being redone, and fitting on that never settles. */
function room(table: HTMLElement, style: CSSStyleDeclaration): number {
  const hold = table.querySelector<HTMLElement>(".stage-hold");
  if (hold && getComputedStyle(hold).flexGrow === "0") {
    const shown = [...table.children].filter((c) => c.getClientRects().length > 0);
    const at = shown.indexOf(hold);
    const box = hold.getBoundingClientRect();
    const gap = Number.parseFloat(style.rowGap) || 0;
    const above = at > 0 ? shown[at - 1]!.getBoundingClientRect().bottom + gap : table.getBoundingClientRect().top + table.clientTop + Number.parseFloat(style.paddingTop) - table.scrollTop;
    const below = at < shown.length - 1 ? shown[at + 1]!.getBoundingClientRect().top - gap : box.bottom;
    return Math.max(0, box.top - above) + Math.max(0, below - box.bottom);
  }
  const centred = table.querySelector<HTMLElement>(".stage > :last-child");
  return centred ? Number.parseFloat(getComputedStyle(centred).marginTop) + Number.parseFloat(getComputedStyle(centred).marginBottom) : 0;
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
      // What the rest takes does not depend on the pictures' height, so this settles at once.
      if (!(Math.abs(was - h) < 1)) table.style.setProperty("--fit", `${h}px`);
    });
  };
  const sizes = new ResizeObserver(fit);
  // Only what is new is observed, and what left no longer. Observing an element again starts it
  // over at no size, and the pencil layers redraw inside resize callbacks: starting the table
  // over then, shallower than what is being delivered, is a resize loop.
  let watched = new Set<Element>();
  const watch = () => {
    const now = new Set<Element>([table, ...table.children, ...table.querySelectorAll(".stage > *, .verdict > *")]);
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
