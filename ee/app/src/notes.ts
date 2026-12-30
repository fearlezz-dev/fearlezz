// Notes on the page: what a person marks should change on a picture, a region of its before,
// its after or both, with their words. The open notes of the work show on every run beside the
// picture they are on, numbered in the order they were made, the ones from an earlier run
// marked as old, until a person resolves them.

import type { Note, NoteSeen, NoteSide, Region, Run, Snapshot } from "./proof";
import { type Shown as Picture, title } from "./pictures";
import { post, send } from "./api";
import { type Change, answeredBy } from "./changes";
import { answered, hoping, pendingId, resolvedBy } from "./hopes";
import { inLine, pictureOf } from "./line";
import { short } from "./short";

/** One side of a pair of pictures. */
export type Side = "before" | "after";

/** A region a person is drawing or has drawn, before they wrote what should change: the side
 * drawn on, whether it is meant for both, and the moment of the film it was drawn at; a note on
 * the whole of a film has none and follows the film's clock. */
export type Draft = { side: Side; region: Region; both?: boolean; time?: number | undefined };

/** What each side of a picture shows, none where it has no such side: the same while it does. */
export type Shows = Record<Side, string | undefined>;

/** A note being written that has words: where it is, its words, the note they were taken from,
 * which it stays linked with, what the picture it was marked on showed, and whether the mark was
 * let go of since (`fitted`). */
export type Unsaid = { draft: Draft; words: string; from?: string | undefined; on?: Shows | undefined; letGo?: boolean };

/** The whole of a picture, as a region. */
export const WHOLE: Region = { x: 0, y: 0, w: 1, h: 1 };

/** The kept `note` on a picture that shows `now`, which a new run may have changed. A mark counts
 * only on what it was drawn on: once that differs or is gone, the note is on the whole picture,
 * on its side if there still is one, for the person to mark again. */
export function fitted(note: Unsaid, now: Shows): Unsaid {
  const { side, region, both } = note.draft;
  const whole = region.w === 1 && region.h === 1;
  const holds = (s: Side) => now[s] !== undefined && (whole || note.on?.[s] === now[s]);
  if (both ? holds("before") && holds("after") : holds(side)) return { ...note, on: now };
  const other = side === "after" ? "before" : "after";
  const draft: Draft = { side: now[side] === undefined ? other : side, region: WHOLE };
  if (both && now.before !== undefined && now.after !== undefined) draft.both = true;
  return { ...note, draft, on: now, letGo: true };
}

/** A note as the page shows it beside a picture: its number there, and whether it was made on
 * another run than the one shown. */
export type Shown = { note: Note; n: number; old: boolean };

/** Whether note `note` is on picture `picture` of check `check`: the picture it was made on, or
 * another of the change it was made on (`also`). */
export const isOn = (note: Note, check: string, picture: string) =>
  note.check === check && (note.picture === picture || (note.also ?? []).includes(picture));

/** `rows`, each one that says the same as one of `were` kept as that one. The page derives its
 * rows of notes afresh whenever the work changes (a live event, a note a person made settling,
 * which swaps the note as the page showed it for the same note as the host sent it), and a list
 * keyed by its rows would then make each row's buttons again, so a press under way on one never
 * became a click. */
export function keptRows<T extends object>(were: readonly T[], rows: T[]): T[] {
  return rows.map((row) => were.find((was) => same(was, row)) ?? row);
}

/** Whether two values say the same: equal, or objects whose every field says the same. */
export function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  const keys = Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every((k) => same((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}

/** The open notes on picture `picture` of check `check`, a note on a change it shows too, oldest
 * first and numbered, as run `run` shows them. */
export function notesOn(state: Snapshot, check: string, picture: string, run: Run): Shown[] {
  return (state.notes ?? [])
    .filter((n) => n.state === "open" && isOn(n, check, picture))
    .sort((a, b) => a.at - b.at)
    .map((note, k) => ({ note, n: k + 1, old: note.run !== run.id }));
}

/** Of the pictures of `change`, those a yes on `seen` answers for, as notes stand: never one with
 * an open note that is not on `seen` too, since a yes resolves the notes of its picture. */
export function yesFor(state: Snapshot, run: Run, seen: Picture, change: Change): Picture[] {
  const notesOf = (p: Picture) => notesOn(state, p.check, p.picture.name, run).map((n) => n.note.id);
  const on = new Set(notesOf(seen));
  return answeredBy(seen, change).filter((p) => p.key === seen.key || notesOf(p).every((id) => on.has(id)));
}

/** What names the words of a note, so the page can say which it showed without sending them: 64 bit
 * FNV-1a over their UTF-8, in hex, as the host works it out (`words_key` in the proof model). */
export function wordsKey(words: string): string {
  let key = 0xcbf29ce484222325n;
  for (const byte of new TextEncoder().encode(words)) key = ((key ^ BigInt(byte)) * 0x100000001b3n) & 0xffffffffffffffffn;
  return key.toString(16).padStart(16, "0");
}

/** Which open notes the page shows on a picture of `run` now, as a looks right says them, with those
 * the person read and just answered (`answered`). One's own that the host has not named yet goes by
 * its words alone. */
export function notesSeen(state: Snapshot, run: Run): (p: Picture) => NoteSeen[] {
  // A note on a change is on many of its pictures: its words are gone through once.
  const known = new Map<Note, NoteSeen>();
  const seen = (note: Note): NoteSeen => {
    const was = known.get(note);
    if (was) return was;
    const now = { ...(pending(note) ? {} : { id: note.id }), words: wordsKey(note.words) };
    known.set(note, now);
    return now;
  };
  const gone = answered();
  return (p) => [...notesOn(state, p.check, p.picture.name, run).map((n) => n.note), ...gone.filter((n) => isOn(n, p.check, p.picture.name))].map(seen);
}

/** Whether a note's region shows on `side`. */
export const onSide = (note: Note, side: Side) => note.side === side || note.side === "both";

/** Where an old note was made, beside who made it: an earlier push, or an earlier run. */
export function fromWhere(note: Note, run: Run): string {
  if (note.run === run.id) return "";
  if (note.head !== run.head) return `from an earlier push (${short(note.head)})`;
  return "from an earlier run";
}

const unit = (v: number) => Math.min(1, Math.max(0, v));

/** The region between two points of a picture, in fractions, in either order, kept on it. */
export function regionBetween(a: [number, number], b: [number, number]): Region {
  const [x0, x1] = [unit(Math.min(a[0], b[0])), unit(Math.max(a[0], b[0]))];
  const [y0, y1] = [unit(Math.min(a[1], b[1])), unit(Math.max(a[1], b[1]))];
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

/** Whether a drawn region is large enough to be meant, not a click. */
export const meant = (r: Region) => r.w > 0.01 && r.h > 0.01;

/** The side a note of `draft` is on: both when the person ticked it, else the side drawn on. */
export const sidesOf = (draft: Draft, both: boolean): NoteSide => (both ? "both" : draft.side);

/** What a note says when it is made: where, when, the words, the note it was made from, and the
 * other pictures of the change it is made on. */
export type Ask = { check: string; picture: string; side: NoteSide; region: Region; time?: number; words: string; link?: string; also?: string[] };

/** Makes a note on run `run` as `by`, shown at once under an id of the page's own until the host
 * names it. The error the host gave, if it refused. */
export function makeNote(run: Run, ask: Ask, by: string): Promise<string | undefined> {
  const note: Note = { ...ask, id: pendingId(), run: run.id, head: run.head, by, at: Date.now() / 1000, state: "open" };
  const on = [ask.picture, ...(ask.also ?? [])].map((picture) => pictureOf(run.id, ask.check, picture));
  return hoping(
    { kind: "note", note },
    () => inLine((after) => post<{ note?: Note }>(`/api/v2/runs/${encodeURIComponent(run.id)}/notes`, after.length ? { ...ask, after } : ask), { on, body: ask }),
    (answer) => (answer.note ? { kind: "note", note: answer.note } : undefined),
  );
}

/** Whether a note is still on its way to the host, so it cannot be edited, resolved or
 * linked with yet. */
export const pending = (note: Note) => note.id.startsWith("pending-");

/** Gives note `note` new words, with `linked` on every open note linked with it too, shown at
 * once. The error the host gave, if it refused. */
export function editNote(state: Snapshot, note: Note, words: string, linked: boolean): Promise<string | undefined> {
  const notes = [note, ...(linked ? linkedWith(state, note) : [])].map((n) => ({ ...n, words }));
  return hoping({ kind: "edited", notes }, () => inLine(() => send("PATCH", `/api/v2/notes/${encodeURIComponent(note.id)}`, { words, linked }), { body: { words } }));
}

/** The other open notes linked with `note`: made from it, from the note it was made from, or
 * from the same first note. An edit asks whether they take the new words too. */
export function linkedWith(state: Snapshot, note: Note): Note[] {
  const group = note.link ?? note.id;
  return (state.notes ?? []).filter((n) => n.id !== note.id && n.state === "open" && (n.id === group || n.link === group));
}

/** Resolves note `note` as `by`, with every open note linked with it (the same note made again
 * on other variants), shown at once. The error the host gave, if it refused. */
export const resolveNote = (state: Snapshot, note: Note, by: string) =>
  hoping({ kind: "resolved", notes: [note, ...linkedWith(state, note)].map((n) => resolvedBy(n, by)) }, () =>
    inLine(() => post(`/api/v2/notes/${encodeURIComponent(note.id)}/resolve`, { linked: true })),
  );

/** An open note on another variant of a screen, as a person may make it here too: where it is,
 * whether its region means the same place here (`place`: the pictures are the same size), and
 * the side it would be on, which this picture must have. */
export type Elsewhere = { note: Note; where: string; place: boolean; side: NoteSide };

/** The note `from` made on picture `here` in its place and words, linked with the first note of
 * its group (the one it was made from, or itself), so one edit reaches them all. */
export function copyAsk(here: Picture, from: Elsewhere): Ask {
  return {
    check: here.check,
    picture: here.picture.name,
    side: from.side,
    region: from.note.region,
    ...(from.note.time != null ? { time: from.note.time } : {}),
    words: from.note.words,
    link: from.note.link ?? from.note.id,
  };
}

const sizeOf = (p: Picture) => p.picture.comparison?.size_after ?? p.picture.comparison?.size_before;

/** The open notes on the other variants of `here`'s screen, `variants`, but those already on
 * `here` in the same words. Notes in the same words on several variants are one, naming each
 * variant, and copied from one whose region means the same place here when there is one. */
export function elsewhere(state: Snapshot, here: Picture, variants: Picture[]): Elsewhere[] {
  const open = (p: Picture) =>
    (state.notes ?? []).filter((n) => n.state === "open" && isOn(n, p.check, p.picture.name)).sort((a, b) => a.at - b.at);
  const said = new Set(open(here).map((n) => n.words));
  const size = sizeOf(here);
  const both = here.picture.before != null && here.picture.after != null;
  const byWords = new Map<string, Elsewhere>();
  for (const p of variants.filter((v) => v.key !== here.key)) {
    const other = sizeOf(p);
    const place = size && other ? size[0] === other[0] && size[1] === other[1] : p.parts.viewport === here.parts.viewport;
    const where = title({ screen: "", state: "", viewport: p.parts.viewport, theme: p.parts.theme }) || p.picture.name;
    for (const note of open(p).filter((n) => !said.has(n.words))) {
      const side: NoteSide = both ? note.side : here.picture.after != null ? "after" : "before";
      const known = byWords.get(note.words);
      if (!known) byWords.set(note.words, { note, where, place, side });
      else {
        known.where = `${known.where}, ${where}`;
        if (place && !known.place) Object.assign(known, { note, place, side });
      }
    }
  }
  return [...byWords.values()];
}
