// Which save of what pushes is newer, so the host never puts an earlier one over a later. Each load
// of the page has a name of its own and numbers its saves. One it left behind unanswered may still
// be on its way when the next page of the same tab saves, so a page that is gone leaves its name in
// the tab's own storage, and the first save after it says that nothing under that name counts any
// more. Only names made up at random are left there, never a choice. A page writes its name only as
// it goes: a tab copied from an open one finds nothing, so it never ends the saves of a page that
// lives on.

/** Which save this is: number `n` of the page that calls itself `page`, and the pages before it in
 * this tab whose saves come too late from here on. */
export type Turn = { page: string; n: number; after: string[] };

/** Where a tab keeps the names, and the most of them, as the host takes in one save. */
export const LEFT = "fearlezz.left-saves";
const MOST = 16;

const random = () => [...crypto.getRandomValues(new Uint8Array(16))].map((b) => b.toString(16).padStart(2, "0")).join("");

/** The names in `tab`, which then has none. Storage may be refused, and then there are none. */
function taken(tab: () => Storage): string[] {
  try {
    const kept: unknown = JSON.parse(tab().getItem(LEFT) ?? "[]");
    tab().removeItem(LEFT);
    return Array.isArray(kept) ? kept.filter((name) => typeof name === "string" && /^[0-9a-f]{32}$/.test(name)).slice(-MOST) : [];
  } catch {
    return [];
  }
}

/** The turns of one page's saves, in the tab whose storage is `tab`. */
export function turnsIn(tab: () => Storage) {
  let page = "";
  let n = 0;
  // The last save the host is known to have taken: those before it no longer count there.
  let kept = 0;
  let after: string[] = [];
  /** Starts under a name of its own, also when the browser shows a page again that it had put away:
   * a page after it may have ended the old name. */
  const start = () => {
    page = random();
    n = 0;
    kept = 0;
    after = taken(tab);
  };
  start();
  return {
    start,
    next: (): Turn => ({ page, n: ++n, after }),
    /** The host took the save of `turn`. */
    took: (turn: Turn) => {
      if (turn.page !== page) return;
      kept = Math.max(kept, turn.n);
      after = after.filter((name) => !turn.after.includes(name));
    },
    /** Leaves to the next page of this tab the names whose saves may still arrive: this page's too
     * when a save has no answer, or `more` may go out as the page ends. */
    leave: (more: boolean) => {
      const names = [...after, ...(more || n > kept ? [page] : [])].slice(-MOST);
      if (!names.length) return;
      try {
        tab().setItem(LEFT, JSON.stringify(names));
      } catch {
        // Without storage a late save counts as it comes.
      }
    },
  };
}
