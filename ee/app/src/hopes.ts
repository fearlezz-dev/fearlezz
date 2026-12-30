// What a person said that the host has not settled yet: a verdict, a note, an edit. The page
// shows each at once, as the event the host will send, applied through the same `applyWork`
// as the host's own events, so a click never waits for the host on the far side of the
// world. A refusal drops it, and the page shows the work as the host has it again.

import { createSignal } from "solid-js";
import type { Said } from "./api";
import { applyWork } from "./live";
import type { Note, PictureVerdict, Snapshot, WorkChange } from "./proof";

/** How long a settled hope shows at most when no event follows it: the host sends its event
 * before it answers, but over the live connection, which may come first or after. */
const SETTLING_MS = 3000;

/** `until`: when a settled hope stops showing, in milliseconds since the epoch. */
type Hope = { change: WorkChange; settled: boolean; until: number };
const [all, setAll] = createSignal<Hope[]>([]);

/** The work as the page shows it: as the host has it, with what a person said since. A note
 * still under the page's own id steps aside once the host's own event brought it, which
 * usually comes before the host answers, so it never shows twice. */
export function hoped(state: Snapshot, changes: readonly WorkChange[] = all().map((h) => h.change)): Snapshot {
  const arrived = (change: WorkChange) => change.kind === "note" && change.note.id.startsWith(PENDING) && (state.notes ?? []).some((n) => same(n, change.note));
  return changes.filter((c) => !arrived(c)).reduce((s, change) => ({ ...applyWork(s, s.seq + 1, change), seq: s.seq }), state);
}

/** The notes a person read and answered, resolving them or by a looks right, while the host has not
 * said that it took it: the page no longer shows them, and the host may still hold them open. One that
 * only let go of pictures is on those they said look right again. */
export const answered = (): Note[] =>
  all().flatMap(({ change, settled }) => {
    if (settled) return [];
    if (change.kind === "resolved") return change.notes;
    if (change.kind !== "said") return [];
    const said = (n: Note) => (change.verdicts ?? []).flatMap((v) => (v.check === n.check ? [v.picture] : []));
    return [...(change.resolved ?? []), ...(change.narrowed ?? []).map((n) => ({ ...n, also: [...(n.also ?? []), ...said(n)] }))];
  });

/** Whether two notes say the same: on the same picture and side, the same region and moment,
 * the same words, by the same person. */
const same = (a: Note, b: Note) =>
  a.check === b.check &&
  a.picture === b.picture &&
  a.side === b.side &&
  a.by === b.by &&
  a.words === b.words &&
  (a.time ?? null) === (b.time ?? null) &&
  (["x", "y", "w", "h"] as const).every((k) => Math.abs(a.region[k] - b.region[k]) < 1e-6);

/** The live connection brought the work as the host has it now, with the events of the hopes
 * it settled: those are done. */
export const seen = () => setAll((h) => (h.some((o) => o.settled) ? h.filter((o) => !o.settled) : h));

/** Drops every hope whose moment passed at once, those about to with them. */
const sweep = () => {
  const by = Date.now() + 100;
  setAll((h) => (h.some((o) => o.until <= by) ? h.filter((o) => o.until > by) : h));
};

/** How long refusals are gathered before the page takes them back: a press on a hundred pictures
 * may be refused a hundred times, and each would draw the page again. */
const REFUSED_MS = 50;
let refusing: Promise<void> | undefined;
const refused = () =>
  (refusing ??= new Promise((done) =>
    setTimeout(() => {
      refusing = undefined;
      sweep();
      done();
    }, REFUSED_MS),
  ));

/** Shows `change` until `ask` settles it: dropped when the host refuses (the error it gave is
 * the answer), or, once it took it, as the host's own event (`settled`, from what the
 * host answered, when it says) until the next live event or a moment passes. */
export async function hoping<T>(
  change: WorkChange,
  ask: () => Promise<Said<T>>,
  settled: (answer: T) => WorkChange | undefined = () => undefined,
): Promise<string | undefined> {
  const hope: Hope = { change, settled: false, until: Infinity };
  setAll((h) => [...h, hope]);
  const said = await ask();
  if (!said.ok) {
    hope.until = 0;
    await refused();
    return said.error;
  }
  // The page is drawn again only when the host's answer changes what it shows: one press may
  // settle a hundred hopes, each with an answer of its own.
  const now = settled(said.answer);
  hope.settled = true;
  hope.until = Date.now() + SETTLING_MS;
  if (now) {
    hope.change = now;
    setAll((h) => [...h]);
  }
  setTimeout(sweep, SETTLING_MS);
  return undefined;
}

/** Looks right on each of `verdicts`, as the host says it: of the open notes `open`, those made on
 * one of the pictures are resolved, and one made on another picture showing the same change only
 * lets go of these and stays open on the rest. */
export function saidRight(verdicts: PictureVerdict[], open: readonly Note[]): WorkChange {
  const by = new Map(verdicts.map((v) => [`${v.check}/${v.picture}`, v.by]));
  const resolved: Note[] = [];
  const narrowed: Note[] = [];
  for (const n of open) {
    const own = by.get(`${n.check}/${n.picture}`);
    const also = (n.also ?? []).filter((p) => !by.has(`${n.check}/${p}`));
    if (own !== undefined) resolved.push(resolvedBy(n, own));
    else if (also.length !== (n.also ?? []).length) narrowed.push({ ...n, also });
  }
  return { kind: "said", verdicts, resolved, narrowed };
}

/** Note `note` resolved by `by`. */
export const resolvedBy = (note: Note, by: string): Note => ({ ...note, state: "resolved", resolved_by: by });

/** A note not on the host yet, under an id of the page's own until the host names it. */
let made = 0;
const PENDING = "pending-";
export const pendingId = () => `${PENDING}${++made}`;
