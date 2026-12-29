// A run's pictures under review, as a draftsman checks revisions of a drawing. The work page
// shows how many wait and opens the review over it (its button, R, or a link ending `#review`);
// Esc goes back. The review fills the window and never scrolls, only its sheet index does. It
// goes in two passes: first the changes many pictures share, where one look answers for all (the
// biggest first, every picture's changed spot side by side under the stage, so an odd one stands
// out and x splits it off), then the rest alone in the tool's order, a screen per row of the
// index and a cell per theme and viewport. Tab switches pass, j and k step, y stamps looks right
// (on all of a change the one shown answers for, or as far as the last reach), Shift+Y picks the
// reach, 1 to 5 pick the way to compare, F grows the drawing and drops the bands, P opens the
// rest of the proof. A phone has its own layout: one plate, a tap flips A and B, a hold shows the redline, a swipe moves
// between sheets, and the index pulls up from the bottom.

import { checksAgainOnR } from "./StuckSheet";
import { For, Match, Show, Switch, batch, createEffect, createMemo, createResource, createSignal, on, onCleanup, onMount, untrack, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import { fitting } from "./fit";
import { type Menu, Reach } from "./Reach";
import { Thumb } from "./Thumb";
import { fileUrl, grantOf, granted } from "./grant";
import { type Shown, WORDS, hundredths, isFilm, isText, picturesOf, type Screen, screensOf, title } from "./pictures";
import { type Change, type Pass, alikeOf, changesOf, restOf, spotOf } from "./changes";
import { type Draft, type Elsewhere, type Shown as Noted, type Shows as Showing, type Unsaid, WHOLE, copyAsk, editNote, elsewhere, fitted, fromWhere, keptRows, linkedWith, makeNote, notesOn, pending, resolveNote, sidesOf, yesFor } from "./notes";
import type { Note, PictureVerdict, Run, Snapshot } from "./proof";
import {
  type Looker,
  type Scope,
  canSay,
  carried,
  changedSince,
  covered,
  keyOf,
  localBy,
  lookAgain,
  mayTakeBack,
  maySignIn,
  signIn,
  signedIn,
  standingOf,
  toLookAt,
  looksRight,
  takeBack,
  takeBackMine,
  takeBackOwn,
  unstableOf,
  verdictOf,
} from "./review";
import { variesByItself } from "./varies";
import { type Shows, type Against, type Gestures, MODES, type Mode, type Noting, Stage, comparable, stepSpeed } from "./Stage";
import { opensOn, stripOf, worthShowing } from "./runs";
import { Strip, dotName } from "./Strip";
import { compared } from "./compare";
import { FIT, type View } from "./zoom";
import { ago } from "./ago";
import { prefetch, preload } from "./preload";
import { Icon } from "./icons";
import { short } from "./short";
import { commands } from "./shell/commands";
import { narrow } from "./phone";
import { paletteOpen } from "./shell/Palette";
import { kept } from "./shell/keys";
import { ProofSheet } from "./ProofSheet";
import { type Everything, EverythingElse, hear, keepUnheard } from "./EverythingElse";
import { leftOf } from "./left";
import { Button } from "./parts/Button";
import { CheckBox } from "./parts/CheckBox";
import { Mark } from "./parts/Mark";
import { Stamp } from "./parts/Stamp";
import { BreakLine } from "./parts/BreakLine";
import "./parts/drawing.css";
import "./review.css";

// The way to compare and the last reach of a looks right stay as a person moves between
// pictures and runs.
const [mode, setMode] = createSignal<Mode>("side");
const [lastReach, setLastReach] = createSignal<Scope>("this");
// So do the words of notes not sent yet, each by its work and picture: a new run draws the review anew.
const [unsaid, setUnsaid] = createSignal<Readonly<Record<string, Unsaid>>>({});

/** Grows a textarea with its words from three lines to six, then it scrolls inside; CSS does
 * it where the browser knows `field-sizing`, this elsewhere. */
function grows(el: HTMLTextAreaElement, words: () => string) {
  if (CSS.supports("field-sizing", "content")) return;
  createEffect(
    on(words, () => {
      el.style.height = "auto";
      el.style.height = `${el.scrollHeight + el.offsetHeight - el.clientHeight}px`;
    }),
  );
}

/** Whether the page may move: a stamped sheet then leaves over the next one. */
const moves = () => matchMedia("(prefers-reduced-motion: no-preference)").matches;

/** Lets the sheet in `hold`, stamped, slide off over the one that takes its place. It is a copy
 * laid over the review, which takes no press, so the next sheet is there at once. */
function leave(hold: HTMLElement, table: HTMLElement) {
  const root = table.closest<HTMLElement>("[data-review]");
  if (!root || !moves()) return;
  for (const old of root.querySelectorAll(".rv-leaving")) old.remove();
  const at = hold.getBoundingClientRect();
  const sheet = hold.cloneNode(true) as HTMLElement;
  // A copied film starts empty: it leaves on the frame it showed.
  const films = hold.querySelectorAll("video");
  sheet.querySelectorAll("video").forEach((film, k) => {
    const still = document.createElement("canvas");
    [still.width, still.height] = [films[k]!.videoWidth, films[k]!.videoHeight];
    still.getContext("2d")?.drawImage(films[k]!, 0, 0);
    still.style.cssText = `display: block; width: ${films[k]!.clientWidth}px; height: ${films[k]!.clientHeight}px; object-fit: ${getComputedStyle(films[k]!).objectFit}`;
    film.replaceWith(still);
  });
  // Nothing on the page may take the copy for the picture shown.
  for (const e of sheet.querySelectorAll<HTMLElement>("[data-stage], [data-stamp], [data-full-screen]")) for (const name of ["data-stage", "data-stamp", "data-full-screen"]) e.removeAttribute(name);
  const over = document.createElement("div");
  over.className = "table rv-leaving";
  over.dataset.full = "";
  over.inert = true;
  over.setAttribute("aria-hidden", "true");
  over.style.cssText = `${table.style.cssText}; left: ${at.left}px; top: ${at.top}px; width: ${at.width}px; height: ${at.height}px`;
  over.append(sheet);
  root.append(over);
  const slide = over.animate([{}, { opacity: 0.9, offset: 0.45 }, { opacity: 0, transform: "translateX(-36%) rotate(-2deg)" }], { duration: 340, easing: "cubic-bezier(0.4, 0, 0.7, 0.4)" });
  slide.onfinish = () => over.remove();
}

/** How long the last picture's stamp shows before the review goes back to the work. */
const SEEN_MS = 1000;

/** How many pictures after the one shown are fetched ahead. */
const AHEAD = 3;

/** What the focus stops on as Tab moves it. */
const STOPS = 'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/** The address of a work page with its review open. */
const REVIEW = "#review";

/** The way in and out of the review over the work page. */
export interface Door {
  open: () => boolean;
  /** Opens the review, on a picture (its key) when a person opened it from one, or closes it. */
  show: (on: boolean, picture?: string) => void;
  /** The picture it was opened from, whose plate gets the focus back. */
  from: () => string | undefined;
  /** The picture to open on, given once: a review drawn again for a new run opens on what waits. */
  first: () => string | undefined;
  /** What says whether words not sent yet hold the review open. */
  hold: (unsent: () => boolean) => void;
}

/** The review's door is a step of the browser's history, kept in the address as `#review`: a
 * link opens it, and Back closes it. As with Esc, words not sent yet hold it open. */
export function reviewDoor(): Door {
  const [open, setOpen] = createSignal(location.hash === REVIEW);
  let picture: string | undefined;
  let first: string | undefined;
  let unsent = () => false;
  // Going back over the step takes the browser a moment, and a step made meanwhile would be the
  // one it goes back over. Opening again waits for it.
  let leaving = false;
  let again = false;
  const step = () => history.pushState({ review: true }, "", `${location.pathname}${location.search}${REVIEW}`);
  const enter = () => {
    step();
    setOpen(true);
  };
  const show = (on: boolean, from?: string) => {
    if (on === (open() || again)) return;
    if (on) picture = first = from;
    if (leaving) again = on;
    else if (on) enter();
    else {
      setOpen(false);
      // Closing goes back over a step made here rather than leaving it behind.
      if ((history.state as { review?: boolean } | null)?.review === true) {
        leaving = true;
        history.back();
      } else history.replaceState(history.state, "", `${location.pathname}${location.search}`);
    }
  };
  // Back, Forward or a link: the address says where the browser went.
  const moved = () => {
    leaving = false;
    if (again) {
      again = false;
      return enter();
    }
    const on = location.hash === REVIEW;
    if (on === open()) return;
    if (!on && unsent()) return step();
    if (on) picture = first = undefined;
    setOpen(on);
  };
  onMount(() => {
    window.addEventListener("popstate", moved);
    // A page kept while the browser was elsewhere comes back without the event it left before.
    window.addEventListener("pageshow", moved);
    onCleanup(() => {
      window.removeEventListener("popstate", moved);
      window.removeEventListener("pageshow", moved);
    });
  });
  return {
    open,
    show,
    from: () => picture,
    first: () => {
      const once = first;
      first = undefined;
      return once;
    },
    hold: (held) => (unsent = held),
  };
}

/** The review of a run's pictures over the work page, and the ways into it besides its button
 * (`data-open-review`, which the focus returns to): R, the palette, and a link ending `#review`. */
export function PictureReview(props: { run: Run; state: Snapshot; viewer: Looker | undefined; door: Door }) {
  onMount(() => {
    const away = commands.add({ id: "review", kind: "command", title: "Review pictures", detail: `${picturesOf(props.run).length} pictures`, run: () => props.door.show(true) });
    // R opens the review over the work page, as its button does.
    const key = (e: KeyboardEvent) => {
      // While the work is stuck and the person may check it again, R checks again instead
      // (`StuckSheet`); the review stays on its button and in the palette.
      if (props.door.open() || paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || e.key !== "r" || checksAgainOnR()) return;
      if ((e.target as HTMLElement | null)?.closest("input, textarea, select, [contenteditable]")) return;
      e.preventDefault();
      props.door.show(true);
    };
    document.addEventListener("keydown", key);
    onCleanup(() => {
      away();
      document.removeEventListener("keydown", key);
    });
  });
  return (
    <Show when={props.door.open()}>
      <Portal>
        <Review run={props.run} state={props.state} viewer={props.viewer} door={props.door} />
      </Portal>
    </Show>
  );
}

/** The work a page's words are of, by its repository and branch. */
const workOf = (state: Snapshot) => `${state.work.repository} ${state.work.branch}`;

/** The last looks right given: what it was said of, and where Undo goes back to. */
interface Gave {
  list: Shown[];
  pass: Pass;
  key: string;
  /** Said of everything else, so only one's own on what it showed is taken back. */
  rest?: boolean;
}

/** What an Undo takes back: `list`, of the last looks right given when `last`, else of what the picture shows. */
interface Undoing {
  gave: Gave | undefined;
  list: Shown[];
  last: boolean;
}

/** The review: the passes, the sidebar of the pass shown, the stage with its strip of runs and
 * the bar under it, and the rest of the proof on P. It opens on the picture it was opened
 * from, in its change when it is one of many that show it (its button gives the page's large
 * one while that waits), else on the first to look at again, else the first that waits. */
function Review(props: { run: Run; state: Snapshot; viewer: Looker | undefined; door: Door }) {
  const close = () => props.door.show(false);
  const first = props.door.first();
  // A wide reach picked in an earlier review never says looks right unseen in this one.
  setLastReach("this");
  const files = grantOf(() => props.run.id);
  const pictures = createMemo(() => picturesOf(props.run));
  // Pictures a person split off a change, which then wait in the rest.
  const [apart, setApart] = createSignal<ReadonlySet<string>>(new Set());
  const changes = createMemo(() => changesOf(props.run, pictures(), apart()));
  const rest = createMemo(() => restOf(props.run, pictures(), changes()));
  // The rest's pictures to look at first, those with nothing to look at after them, folded.
  // A film that varies by itself asks nobody, but what a person asked for on it stays.
  const asks = (p: Shown) => toLookAt(p) || (variesByItself(p) && standingOf(props.state, props.run, p) === "needs_change");
  const restToLook = createMemo(() => rest().filter(asks));
  const restQuiet = createMemo(() => rest().filter((p) => !asks(p)));
  const at = pictures().find((p) => p.key === first)?.key;
  const atRest = rest().some((p) => p.key === at);
  const [quietOpen, setQuietOpen] = createSignal(restQuiet().some((p) => p.key === at));
  const [pass, setPass] = createSignal<Pass>(changes().length && !atRest ? "changes" : "rest");
  // The picture picked in each pass, so Tab comes back to where a person was.
  const [picked, setPicked] = createSignal<Record<Pass, string | undefined>>({ changes: atRest ? undefined : at, rest: atRest ? at : undefined });
  // The order j and k step through: the changes' pictures change by change, or the rest.
  const order = createMemo(() =>
    pass() === "changes" ? changes().flatMap((c) => c.members) : [...restToLook(), ...(quietOpen() || !restToLook().length ? restQuiet() : [])],
  );
  const changeOf = (key: string | undefined) => changes().find((c) => c.members.some((m) => m.key === key));
  const waits = (p: Shown) => toLookAt(p) && (standingOf(props.state, props.run, p) === "none" || !!changedSince(props.state, props.run, p)?.notes.length);
  // What a pass opens on: the first picture to look at again, then the first that waits.
  const opening = () => {
    const list = order().filter(toLookAt);
    const again = list.find((p) => changedSince(props.state, props.run, p));
    return again ?? list.find((p) => standingOf(props.state, props.run, p) === "none") ?? order()[0];
  };
  const current = createMemo<Shown | undefined>(() => {
    const key = picked()[pass()];
    return order().find((p) => p.key === key) ?? opening();
  });
  createEffect(() => {
    const shown = current();
    const p = untrack(pass);
    if (shown && untrack(picked)[p] !== shown.key) setPicked((was) => ({ ...was, [p]: shown.key }));
  });
  const currentKey = createMemo(() => current()?.key);
  const change = createMemo(() => (pass() === "changes" ? changeOf(currentKey()) : undefined));
  // The pictures of the change a yes on the one shown answers for: less than all of them where
  // more changed on another than on this one, or where one has a note that is not on this one.
  const answered = createMemo<Shown[] | undefined>((were) => {
    const p = current();
    const c = change();
    if (!p || !c) return undefined;
    const now = yesFor(props.state, props.run, p, c);
    // The same pictures stay the same list, so an event that changes none of them draws nothing.
    return were?.length === now.length && now.every((m, i) => m === were[i]) ? were : now;
  });
  // A phone: the index is a sheet pulled up from the bottom, one plate shows revision B or,
  // flipped by a tap, A, and a hold shows the redline until the pointer lifts.
  const phone = narrow();
  const [indexOpen, setIndexOpen] = createSignal(false);
  const [flipped, setFlipped] = createSignal(false);
  const [holding, setHolding] = createSignal(false);
  createEffect(on(currentKey, () => setFlipped(false)));
  const shownMode = () => (holding() ? "diff" : mode());
  const gestures: Gestures = {
    onTap: () => setFlipped((v) => !v),
    onHold: () => {
      setHolding(true);
      const up = () => {
        setHolding(false);
        document.removeEventListener("pointerup", up);
        document.removeEventListener("pointercancel", up);
      };
      document.addEventListener("pointerup", up);
      document.addEventListener("pointercancel", up);
    },
    onSwipe: (by) => (pass() === "changes" && change() ? stepMember(by) : step(by)),
  };

  // The strip of runs above the picture, and the run its left side shows.
  const dots = createMemo(() => {
    const p = current();
    return p && !isText(p.picture) && p.picture.after ? stripOf(props.state, props.run, p) : [];
  });
  const [pickedDots, setPickedDots] = createSignal<Record<string, string>>({});
  const dotKey = createMemo(() => {
    const p = current();
    if (!p) return "now";
    const was = pickedDots()[p.key];
    return dots().some((d) => d.key === was) ? was! : opensOn(props.state, props.run, p, dots());
  });
  const dot = () => dots().find((d) => d.key === dotKey());
  const pickDot = (key: string) => {
    const p = current();
    if (p) setPickedDots((was) => ({ ...was, [p.key]: key }));
  };
  /** Steps the strip's pick `by` dots, older below zero, newer above, never onto now. */
  const stepDot = (by: number) => {
    const list = dots().filter((d) => d.kind !== "now");
    const at = list.findIndex((d) => d.key === dotKey());
    const to = list[Math.max(0, Math.min(list.length - 1, (at < 0 ? list.length : at) + by))];
    if (to && worthShowing(dots())) pickDot(to.key);
  };
  // An earlier run's files come under that run's own grant.
  const leftFiles = grantOf(() => {
    const d = dot();
    return d?.kind === "run" ? d.runs[0]!.id : props.run.id;
  });
  const pairUrls = createMemo(
    () => {
      const d = dot();
      const p = current();
      const left = leftFiles();
      const right = files();
      if (d?.kind !== "run" || !d.path || !p?.picture.after || !left || !right) return undefined;
      return {
        before: fileUrl(left, d.path),
        after: fileUrl(right, p.picture.after),
        film: isFilm(p.picture),
        marks: [d.marks, p.picture.marks ?? null] as const,
      };
      // The same files are the same pair, so a live event that redraws the run compares nothing again.
    },
    undefined,
    { equals: (a, b) => a?.before === b?.before && a?.after === b?.after && a?.film === b?.film },
  );
  const [pair] = createResource(pairUrls, (u) => compared({ url: u.before, marks: u.marks[0] }, { url: u.after, marks: u.marks[1] }, u.film));
  const against = createMemo<Against | undefined>(() => {
    const d = dot();
    if (d?.kind !== "run") return undefined;
    const urls = pairUrls();
    const error = pair.state === "errored" ? (pair.error instanceof Error ? pair.error.message : String(pair.error)) : undefined;
    return {
      url: urls?.before ?? "",
      word: dotName(d),
      label: `${dotName(d)}, ${short(d.head)}`,
      look: d.look,
      marks: d.marks,
      said: (() => {
        const p = current();
        const v = d.look && p ? changedSince(props.state, props.run, p)?.verdict : undefined;
        return v ? `${v.by}'s look at ${short(v.head)}` : undefined;
      })(),
      comparison: urls && pair.state === "ready" ? pair() : undefined,
      error,
    };
  });
  // The note being drawn, and where a film's clock is, for the picture on the stage.
  const [draft, setDraft] = createSignal<Draft>();
  const [composing, setComposing] = createSignal(false);
  const [time, setTime] = createSignal<number>();
  // Words not sent yet stay with their picture, and are there again when it shows again.
  const slot = (key: string) => [props.state.work.repository, props.state.work.branch, key].join(" ");
  // What a side shows: now's by its content, the base's by the commit it was taken at.
  const showing = (p: Shown): Showing => ({
    before: p.picture.before == null ? undefined : p.look.base_commit,
    after: p.picture.after == null ? undefined : (keyOf(props.run, p) ?? props.run.id),
  });
  const unsaidOn = (key: string | undefined) => {
    const kept = key ? unsaid()[slot(key)] : undefined;
    const p = kept && pictures().find((q) => q.key === key);
    return p && fitted(kept, showing(p));
  };
  const keep = (key: string, words: Unsaid | undefined) =>
    setUnsaid(({ [slot(key)]: _, ...others }) => (words ? { ...others, [slot(key)]: words } : others));
  // Whether leaving was held back over words not sent yet, which the bar then says.
  const [held, setHeld] = createSignal(false);
  /** Shows the note being written on the picture shown as it is kept, or none. */
  const restore = () =>
    batch(() => {
      const kept = unsaidOn(currentKey());
      setDraft(kept?.draft);
      setComposing(!!kept);
    });
  createEffect(
    on(currentKey, () => {
      setHeld(false);
      restore();
    }),
  );
  // A note refused after the review was drawn anew comes back to this one through the kept words
  // alone, so what is marked follows them.
  createEffect(() => {
    if (unsaidOn(currentKey())) restore();
  });
  /** Keeps the words of the note on picture `key`; without any it is only open. */
  const write = (key: string, note: Unsaid) =>
    batch(() => {
      const p = pictures().find((q) => q.key === key);
      keep(key, note.words.trim() ? { ...note, on: note.on ?? (p && showing(p)) } : undefined);
      if (key !== currentKey()) return;
      setHeld(false);
      setDraft(note.draft);
      setComposing(true);
    });
  /** Gives a refused note back to its picture, above any words written there since. */
  const giveBack = (key: string, note: Unsaid) => {
    const since = unsaid()[slot(key)];
    write(key, since ? { ...since, words: `${note.words}\n\n${since.words}`, from: since.from ?? note.from } : note);
  };
  /** Marks where the note being written is, its words as they are. */
  const place = (next: Draft) => {
    const key = currentKey();
    if (key) write(key, { words: "", ...unsaidOn(key), draft: next, letGo: false });
  };
  /** Drops the note being written, its words too; the review has the focus its box had. */
  const drop = () => {
    const key = currentKey();
    if (key) keep(key, undefined);
    setHeld(false);
    restore();
    root.focus({ preventScroll: true });
  };
  // The zoom stays on the next picture of the same size, so the same place can be compared.
  const [view, setView] = createSignal<View>(FIT);
  const sizeOf = createMemo(() => current()?.picture.comparison?.size_after.join("x"));
  createEffect(on(sizeOf, () => setView(FIT), { defer: true }));
  const [panning, setPanning] = createSignal(false);
  // F: the sidebar goes and the picture grows as big as the window allows.
  const [grown, setGrown] = createSignal(false);
  const [proof, setProof] = createSignal(false);
  let table: HTMLDivElement | undefined;
  // The pictures take what the window leaves, so the review never scrolls.
  onMount(() => onCleanup(fitting(table!)));
  const notes = createMemo<Noted[]>((were) => {
    const p = current();
    return keptRows(were, p ? notesOn(props.state, p.check, p.picture.name, props.run) : []);
  }, []);
  // The screen of the picture shown, with every variant of it: the same objects while the
  // pictures stay, so the board of how far looks right reaches keeps its tiles as a person moves.
  const screens = createMemo(() => screensOf(pictures()));
  const screenOf = createMemo(() => {
    const key = currentKey();
    return screens().find((s) => s.variants.some((v) => v.key === key));
  });
  // The open notes on the other variants of the screen on the stage, to make here too.
  const fromVariants = createMemo<Elsewhere[]>((were) => {
    const p = current();
    return keptRows(were, p && pass() === "rest" ? elsewhere(props.state, p, screenOf()?.variants ?? []) : []);
  }, []);
  // Notes may be made on any run, a local one too: that is how they reach the agent early.
  const canNote = () => canSay(props.viewer);
  const noting: Noting = {
    get notes() {
      return notes();
    },
    get picture() {
      return current()?.picture.name;
    },
    get draft() {
      return draft();
    },
    get can() {
      return canNote() && mode() === "side";
    },
    // Notes are on the base's before and now's after; an earlier run's picture takes none.
    get only() {
      return against() ? "after" : undefined;
    },
    get gestures() {
      return phone() ? gestures : undefined;
    },
    onDraft: (next, done) => {
      // A tap or a drag that marks nothing leaves a note with words as it was.
      if (!next) return restore();
      const marked = draft()?.both ? { ...next, both: true } : next;
      if (done) place(marked);
      else setDraft(marked);
      if (done) queueMicrotask(() => document.querySelector<HTMLElement>("textarea[data-words]")?.focus());
    },
  };
  const checks = createMemo(() => new Set(pictures().map((p) => p.check)).size);

  const pick = (key: string) => {
    setIndexOpen(false);
    // A picture with nothing to look at, picked, unfolds the rest of them to step through.
    if (restQuiet().some((p) => p.key === key)) setQuietOpen(true);
    setPicked((was) => ({ ...was, [pass()]: key }));
  };
  /** Shows the tile the board's cursor is on behind it, when the stage steps through it here:
   * a picture of the change on the stage in the first pass, of the pass's own in the second.
   * Any other the board only marks, so the stage never jumps away under it. */
  const behind = (key: string) => {
    const here = pass() === "changes" ? (change()?.members ?? []) : order();
    if (here.some((p) => p.key === key)) pick(key);
  };
  /** Steps `by` items of the sidebar: changes in the first pass, pictures in the second. */
  const step = (by: number) => {
    if (pass() === "changes") {
      const list = changes();
      const at = list.findIndex((c) => c === change());
      const next = list[Math.max(0, Math.min(list.length - 1, at + by))];
      if (next) pick(next.members[0]!.key);
      return;
    }
    const list = order();
    const at = list.findIndex((p) => p.key === currentKey());
    const next = list[Math.max(0, Math.min(list.length - 1, at + by))];
    if (next) pick(next.key);
  };
  /** Steps `by` pictures within the change shown. */
  const stepMember = (by: number) => {
    const members = change()?.members ?? [];
    const at = members.findIndex((m) => m.key === currentKey());
    const next = members[Math.max(0, Math.min(members.length - 1, at + by))];
    if (next) pick(next.key);
  };
  /** Splits the picture shown off its change: it waits in the rest, and the change shows its next. */
  const split = () => {
    const c = change();
    const p = current();
    if (!c || !p) return;
    const at = c.members.indexOf(p);
    setApart((was) => new Set([...was, p.key]));
    // The next picture of it, else the one before. Those left may be no change any more, when only
    // the one split off showed all that changed on them: they join the rest, and the next change shows.
    const left = [...c.members.slice(at + 1), ...c.members.slice(0, at).reverse()].find((m) => changeOf(m.key));
    if (left) pick(left.key);
    else if (!changes().length) setPass("rest");
  };
  // Whether it switched: with one pass only, Tab moves the focus as anywhere else.
  const switchPass = () => {
    const to: Pass = pass() === "changes" ? "rest" : "changes";
    if (to === "changes" && !changes().length) return false;
    if (to === "rest" && !rest().length) return false;
    setPass(to);
    return true;
  };
  // The same screen in its other theme or viewport, keeping the other part where it can.
  const swap = (part: "theme" | "viewport") => {
    const now = current();
    if (!now || pass() !== "rest") return;
    const other = part === "theme" ? "viewport" : "theme";
    const others = (screenOf()?.variants ?? []).filter((p) => p.parts[part] !== now.parts[part] && order().some((o) => o.key === p.key));
    const next = others.find((p) => p.parts[other] === now.parts[other]) ?? others[0];
    if (next) pick(next.key);
  };
  // Looks right moves on at once, so the next one a person says is always on the picture they see.
  // Its stamped sheet slides off over the next; with none after it, the stamp thumps down here.
  const [fresh, setFresh] = createSignal<string>();
  // What the stage shows of its picture, which gets no looks right before it is on the screen.
  const [shows, setShows] = createSignal<Shows>("loading");
  let hold: HTMLElement | undefined;
  // The last looks right given in this visit: what it was said on, and where, to take it back.
  const [gave, setGave] = createSignal<Gave>();
  // The picture it was said on, as long as the review stays there since, with none to go on to.
  const [stayed, setStayed] = createSignal<string>();
  const said = (list: Shown[], taken: Promise<boolean>) => {
    asking.add(taken);
    void taken.then(() => asking.delete(taken));
    const key = currentKey();
    if (!key) return;
    doneAll();
    setGave({ list, pass: pass(), key });
    const next = upNext();
    setFresh(next ? undefined : key);
    setStayed(next ? undefined : key);
    if (!next) return void ending();
    if (hold && table) leave(hold, table);
    show(...next);
  };
  // After the last picture the review goes back to the work, once its stamp was seen and the host
  // took every looks right: a refusal is said here, so it keeps the review open. So does anything
  // a person does meanwhile, words not sent yet, and a picture that came to wait.
  const asking = new Set<Promise<boolean>>();
  let turn = 0;
  const stay = () => {
    turn += 1;
  };
  const ending = async () => {
    stay();
    const mine = turn;
    const taken = await Promise.all([...asking, new Promise<true>((done) => setTimeout(() => done(true), SEEN_MS))]);
    if (mine === turn && taken.every(Boolean) && !upNext() && !holds()) close();
  };
  onMount(() => {
    // Seen before the control or key does its work, so the looks right that ends the review is
    // not what keeps it open. Y again says nothing new.
    const acts = (e: Event) => {
      if (e instanceof KeyboardEvent && e.key === "y") return;
      stay();
    };
    const ACTS = ["pointerdown", "click", "keydown", "input", "wheel"];
    for (const kind of ACTS) document.addEventListener(kind, acts, { capture: true, passive: true });
    onCleanup(() => {
      stay();
      for (const kind of ACTS) document.removeEventListener(kind, acts, { capture: true });
    });
  });
  const right = (p: Shown) => standingOf(props.state, props.run, p) === "looks_right" && !!verdictOf(props.state, props.run, p);
  /** Whether this person may take back what was said of it: on a film that varies by itself, their own. */
  const mine = (p: Shown) => (variesByItself(p) ? mayTakeBack(props.state, props.run, p, props.viewer) : right(p));
  /** Whether the looks right that stands on `p` is the viewer's own, given on this run. */
  const own = (p: Shown) => {
    const v = verdictOf(props.state, props.run, p);
    return !!v && v.by === me() && v.run === props.run.id;
  };
  const me = () => signedIn(props.viewer)?.login ?? "";
  /** Whether another person said the looks right that stands on `p`: that is not one's own to undo. */
  const theirs = (p: Shown) => right(p) && verdictOf(props.state, props.run, p)?.by !== me();
  /** Those of the last looks right given that Undo can take back. */
  const standing = (g: NonNullable<ReturnType<typeof gave>>) => g.list.filter((p) => mine(p) && !theirs(p) && (!g.rest || own(p)));
  /** The last looks right given, when it was not on the picture shown: Undo then goes back to it. */
  const gaveElsewhere = () => {
    const g = gave();
    const p = current();
    return g && p && !mine(p) && standing(g).length ? g : undefined;
  };
  /** What Undo takes back: the last looks right, all of it, on any picture it was said of; elsewhere
   * the one on the picture shown (on all of its change it answers for, once those look right), else the last.
   * Right after the last looks right it is of that, though the picture shown was another person's and not in it. */
  const toUndo = createMemo((): { list: Shown[]; last: boolean } => {
    const p = current();
    const g = gave();
    if (!p) return { list: [], last: false };
    const members = answered() ?? [p];
    // Where everything else was said, Undo is of that: what stands here may be another person's word.
    const all = !!g?.rest && g.key === p.key && standing(g).length > 0;
    const here = all ? [] : members.every(mine) ? members : [p].filter(mine);
    const last = g ? standing(g) : [];
    return last.length && (!here.length || stayed() === p.key || last.some((q) => q.key === p.key)) ? { list: last, last: true } : { list: here, last: false };
  });
  /** Whether Undo is of everything else alone, and not of the picture shown, which its button then says. */
  const undoesRest = () => {
    const { list, last } = toUndo();
    return last && !!gave()?.rest && !list.some((q) => q.key === currentKey());
  };
  createEffect(on(currentKey, () => setStayed(undefined), { defer: true }));
  const undoing = (): Undoing => ({ ...toUndo(), gave: gave() });
  /** Undo; the last looks right goes back to its picture. What the host said if it refused. */
  const undo = async ({ gave: g, list, last } = undoing()) => {
    doneAll();
    if (g && last) {
      // Not to one that is another person's by now.
      const to = g.rest ? undefined : list.find((p) => p.key === g.key) ?? list[0];
      if (to) show(changeOf(to.key) ? "changes" : "rest", to.key);
      else show(g.pass, g.key);
      setGave((now) => (now === g ? undefined : now));
    }
    // The last looks right is only one's own to undo, on all it was said of: on one that is another
    // person's by now an older one of one's own may stand. Else Undo is of what the picture shows.
    const take = () => {
      if (!g || !last) return takeBack(props.state, props.run, list, me());
      return g.rest ? takeBackOwn(props.run, list, me()) : takeBackMine(props.run, g.list, me());
    };
    const all = await take();
    const refused = all[0]?.error;
    if (refused && gone && last && g?.rest) keepUnheard({ ...origin, now: { step: "undone", refused: all } });
    // Refused, it stands again, so the next Undo is of all of it too.
    if (refused && last) setGave((now) => now ?? g);
    return refused;
  };
  // Everything that is left, said to look right in one go: a step of its own, never part of Y.
  /** The pictures a note not sent yet would be on: the one it is written on, also with only its place
   * drawn, and those of its change that show the same. */
  const drafted = createMemo(() => {
    const on = new Set<string>();
    for (const p of pictures()) {
      if (!unsaidOn(p.key) && !(composing() && draft() && p.key === currentKey())) continue;
      const of = changes().find((c) => c.members.some((m) => m.key === p.key));
      for (const q of of ? alikeOf(p, of) : [p]) on.add(q.key);
    }
    return on;
  });
  const left = createMemo(() => leftOf(props.state, props.run, pictures(), (key) => drafted().has(key)));
  /** Whether the run is of the newest head: the host takes it of everything else of no other. */
  const newest = () => !props.state.review || props.state.review.head === props.run.head;
  const mayAll = () => canSay(props.viewer) && !localBy(props.run) && newest() && left().list.length > 0;
  const [everything, setEverything] = createSignal<Everything>();
  /** The work and the run this review is of, for what the host refuses once the review is gone. */
  const origin = untrack(() => ({ work: workOf(props.state), of: props.run.id }));
  let gone = false;
  onCleanup(() => {
    gone = true;
    const now = everything();
    if (now && now.step !== "ask" && now.refused.length) keepUnheard({ work: origin.work, of: now.run ?? origin.of, now });
  });
  const askAll = () => {
    if (!mayAll()) return;
    setMenu(false);
    setIndexOpen(false);
    setKeysShown(false);
    setEverything({ step: "ask", kept: left().list });
  };
  const closeAll = () => {
    setEverything(undefined);
    root.focus({ preventScroll: true });
  };
  /** Closes what the panel says of how it went: something else was said or taken back since. */
  const doneAll = () => {
    if (everything() && everything()?.step !== "ask") closeAll();
  };
  // A refusal is said whatever became of its panel: here once nothing else is open, or by the work's
  // next review when this one is gone before the host answers.
  createEffect(() => {
    if (everything()) return;
    const now = hear(origin.work, origin.of);
    if (now) setEverything(now);
  });
  const sayAll = async (list: Shown[]) => {
    const key = currentKey();
    const mine = { step: "said" as const, list, refused: [] };
    const taken = looksRight(props.state, props.run, list, me(), true);
    batch(() => {
      setEverything(mine);
      if (key) setGave({ list, pass: pass(), key, rest: true });
    });
    // What the host refused is not right on the page, so neither counted nor taken back; one whose
    // answer was lost still is both, once the page hears that the host took it.
    const refused = await taken;
    if (!refused.length) return;
    const now = { ...mine, refused };
    if (!gone && everything() === mine) setEverything(now);
    else keepUnheard({ ...origin, now });
  };
  /** Those the panel is of that one's own looks right stands on, which Undo takes back. */
  const ownAll = createMemo(() => {
    const now = everything();
    if (!now || now.step === "ask" || now.run) return [];
    return (now.step === "said" ? now.list : now.refused.map((r) => r.shown)).filter(own);
  });
  /** Takes back what saying it of everything else gave, and nothing another person said. */
  const undoAll = async () => {
    const list = ownAll();
    if (!list.length) return;
    const g = gave();
    closeAll();
    if (g?.rest) setGave(undefined);
    const refused = await takeBackOwn(props.run, list, me());
    if (!refused.length) return;
    // It stands again, so another Undo is of it too.
    batch(() => {
      setGave((now) => now ?? g);
      keepUnheard({ ...origin, now: { step: "undone", refused } });
    });
  };
  const [keysShown, setKeysShown] = createSignal(false);
  // A phone's layout has no button to close the keys with, and a desk's no index to pull up.
  createEffect(on(phone, (is) => (is ? setKeysShown(false) : setIndexOpen(false)), { defer: true }));
  // The choice of how far a looks right reaches (Shift+Y), floating over the stage.
  const [menu, setMenu] = createSignal<Menu>(false);
  /** The items of `list` after the one at `at`, then those before it. */
  const after = <T,>(list: T[], at: number) => [...list.slice(at + 1), ...list.slice(0, Math.max(0, at))];
  // First what still waits of the change shown, which the one shown did not answer for.
  const nextChange = () => {
    const list = changes();
    const here = change();
    const own = here?.members.filter((m) => m.key !== currentKey()) ?? [];
    return [...own, ...after(list, list.findIndex((c) => c === here)).flatMap((c) => c.members)].find(waits);
  };
  const nextRest = () => {
    const list = restToLook();
    return after(list, list.findIndex((p) => p.key === currentKey())).find((p) => p.key !== currentKey() && waits(p));
  };
  // After a verdict, on to the next that waits: the next change or picture of this pass, then the
  // other pass, so saying it again and again gets through everything.
  const upNext = (): [Pass, string] | undefined => {
    const here = pass();
    const other: Pass = here === "changes" ? "rest" : "changes";
    const nextOf = (p: Pass) => (p === "changes" ? nextChange() : nextRest());
    const [to, next] = nextOf(here) ? [here, nextOf(here)] : [other, nextOf(other)];
    return to && next ? [to, next.key] : undefined;
  };
  const show = (to: Pass, key: string) =>
    batch(() => {
      setPass(to);
      pick(key);
    });
  // The pictures a person most likely shows next, fetched ahead, films too.
  createEffect(() => {
    const list = order();
    const at = list.findIndex((p) => p.key === currentKey());
    // The next few, the one before, and where a looks right goes on to. Never all of a change: it
    // may be of hundreds, far more than are kept decoded, so each step would decode them again.
    const up = upNext()?.[1];
    const near = new Set([...list.slice(at + 1, at + 1 + AHEAD), list[at - 1], pictures().find((p) => p.key === up)]);
    const next = [...near].filter((p): p is Shown => !!p && p.key !== currentKey() && !isText(p.picture));
    const grant = files();
    if (!grant) return;
    const urls = (p: Shown) => [p.picture.before, p.picture.after].filter((path): path is string => !!path).map((path) => fileUrl(grant, path));
    preload(next.filter((p) => !isFilm(p.picture)).flatMap(urls));
    prefetch(next.filter((p) => isFilm(p.picture)).flatMap(urls));
    // And what each opens compared with when that is an earlier run, such as your look.
    const state = props.state;
    const run = props.run;
    let stale = false;
    onCleanup(() => {
      stale = true;
    });
    for (const p of next) {
      const after = p.picture.after;
      const strip = after ? stripOf(state, run, p) : [];
      const d = strip.find((x) => x.key === opensOn(state, run, p, strip));
      if (!after || d?.kind !== "run" || !d.path) continue;
      const path = d.path;
      void granted(d.runs[0]!.id).then(
        (g) => {
          if (stale) return;
          const before = fileUrl(g.files, path);
          (isFilm(p.picture) ? prefetch : preload)([before]);
          compared({ url: before, marks: d.marks }, { url: fileUrl(grant, after), marks: p.picture.marks ?? null }, isFilm(p.picture), true).catch(() => {});
        },
        () => {},
      );
    }
  });

  let root!: HTMLDivElement;
  const written = () => [...root.querySelectorAll("textarea")].find((t) => t.value.trim() !== "");
  /** Whether words not sent yet hold the review open. It then goes to them and says so. */
  const holds = () => {
    if (!written()) {
      const p = pictures().find((q) => unsaidOn(q.key));
      if (!p) return false;
      show(changeOf(p.key) ? "changes" : "rest", p.key);
    }
    // These may lie over the words.
    setKeysShown(false);
    setProof(false);
    setIndexOpen(false);
    setHeld(true);
    queueMicrotask(() => written()?.focus());
    return true;
  };
  onMount(() => {
    // A dialog over the work page: the page under it takes no focus nor clicks while it is
    // open, it has the focus, and closing it gives the focus back to the way in: what had the focus,
    // else the plate it was opened from (Safari gives a clicked button no focus, and a new run
    // draws the plates anew), else the Review button.
    const had = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : undefined;
    const under = [...(document.getElementById("app")?.children ?? [])].filter((e) => !e.contains(root) && !e.hasAttribute("inert"));
    for (const e of under) e.setAttribute("inert", "");
    root.focus({ preventScroll: true });
    // The focus goes round its controls: back from the review itself or its first control to
    // its last, on from its last to its first. Tab on the review itself switches pass (keys).
    const round = (e: KeyboardEvent) => {
      if (e.key !== "Tab" || e.metaKey || e.ctrlKey || e.altKey) return;
      const stops = [...root.querySelectorAll<HTMLElement>(STOPS)].filter((s) => s.checkVisibility() && !s.closest("[inert]"));
      const [first, last] = [stops[0], stops.at(-1)];
      const at = document.activeElement;
      const to = e.shiftKey ? (at === root || at === first ? last : undefined) : at === last ? first : undefined;
      if (!to) return;
      e.preventDefault();
      to.focus();
    };
    root.addEventListener("keydown", round);
    onCleanup(() => {
      root.removeEventListener("keydown", round);
      for (const e of under) e.removeAttribute("inert");
      const plate = props.door.from();
      const back = (had?.isConnected && had) || (plate && document.querySelector<HTMLElement>(`[data-glance="${CSS.escape(plate)}"]`)) || document.querySelector<HTMLElement>("[data-open-review]");
      if (back) back.focus({ preventScroll: true });
    });
  });

  onMount(() => {
    // Keys press what a person could press, so they do only what the page offers them.
    const press = (selector: string) => document.querySelector<HTMLButtonElement>(selector)?.click();
    props.door.hold(holds);
    onCleanup(() => props.door.hold(() => false));
    const keys = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
      if (target?.closest("input, textarea, select, [contenteditable]")) return;
      // The board, while open, takes its own keys first (see Reach).
      if (e.key === "Tab") {
        // A control a person reached by the keyboard keeps Tab to move on through the controls.
        const tabbing = target !== root && !!target && root.contains(target) && target.matches(":focus-visible");
        if (e.shiftKey || tabbing || !switchPass()) return;
      } else if (e.key === "Y") {
        if (!e.repeat) setMenu(menu() ? false : "float");
      } else if (e.key === "y") {
        // Held down it says it once: each looks right is a press of its own. On a picture that
        // looks right already it goes on to the next that waits.
        const button = e.repeat ? null : document.querySelector<HTMLButtonElement>('[data-say="looks_right"]:not(:disabled)');
        const next = upNext();
        if (button?.getAttribute("aria-pressed") === "false") button.click();
        else if (button && next) show(...next);
      } else if (e.key === "j") step(1);
      else if (e.key === "k") step(-1);
      else if (e.key === "l" && change()) stepMember(1);
      else if (e.key === "h" && change()) stepMember(-1);
      else if (e.key === "x" && change()) split();
      else if (/^[1-5]$/.test(e.key)) setMode(MODES[Number(e.key) - 1]![0]);
      // The slider moves by keys too, wherever the focus is.
      else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && mode() === "slider" && !target?.closest('[role="slider"]')) {
        document.querySelector<HTMLElement>('[data-stage] .handle[role="slider"]')?.dispatchEvent(new KeyboardEvent("keydown", { key: e.key, shiftKey: e.shiftKey, bubbles: true }));
      } else if (e.key === "[") stepDot(-1);
      else if (e.key === "]") stepDot(1);
      else if (e.key === "b") {
        const base = dots().find((d) => d.kind === "base");
        if (base && worthShowing(dots())) pickDot(base.key);
      } else if (e.key === "u") !e.repeat && press("[data-withdraw]:not(:disabled)");
      else if (e.key === "n") {
        const words = root.querySelector<HTMLElement>("textarea[data-words]");
        if (words) words.focus();
        else press("[data-whole]");
      }
      // The first note offered from another variant, added here; pressed again, the next.
      else if (e.key === "a") press("[data-copy-note]");
      else if (e.key === "E") askAll();
      else if (e.key === "t") swap("theme");
      else if (e.key === "v") swap("viewport");
      else if (e.key === "?") setKeysShown((v) => !v);
      else if (e.key === "f") setGrown((v) => !v);
      else if (e.key === "p") setProof((v) => !v);
      else if (e.key === "<") stepSpeed(-1);
      else if (e.key === ">") stepSpeed(1);
      else if (e.key === "+" || e.key === "=") press("[data-zoom=in]");
      else if (e.key === "-") press("[data-zoom=out]:not(:disabled)");
      else if (e.key === "0") press("[data-zoom=fit]");
      else if (e.key === " " && view().s > 1) setPanning(true);
      // Not zoomed, Space plays or pauses a film, as a player's does.
      else if (e.key === " " && document.querySelector("[data-stage] [data-play]")) {
        if (!e.repeat) press("[data-stage] [data-play]");
      }
      // Esc closes what is open first, then leaves the review for the work page.
      else if (e.key === "Escape" && indexOpen()) setIndexOpen(false);
      else if (e.key === "Escape" && keysShown()) setKeysShown(false);
      else if (e.key === "Escape" && proof()) setProof(false);
      else if (e.key === "Escape" && grown()) setGrown(false);
      else if (e.key === "Escape" && draft() && !written()) drop();
      // Words a person wrote in the review and has not sent keep it open.
      else if (e.key === "Escape") holds() || close();
      else return;
      e.preventDefault();
    };
    const released = (e: KeyboardEvent) => {
      if (e.key === " ") setPanning(false);
    };
    document.addEventListener("keydown", keys);
    document.addEventListener("keyup", released);
    onCleanup(() => {
      document.removeEventListener("keydown", keys);
      document.removeEventListener("keyup", released);
    });
  });

  // The sidebar scrolls itself, only as far as keeps the current item in view, in the same
  // turn as the key that moved it: the list has its new current item once effects run.
  let side: HTMLElement | undefined;
  createEffect(
    on([currentKey, pass], () => {
      const item = side?.querySelector<HTMLElement>("[data-item][aria-current=true]");
      if (!side || !item) return;
      const top = item.getBoundingClientRect().top - side.getBoundingClientRect().top + side.scrollTop;
      side.scrollTop = kept({ top: side.scrollTop, height: side.clientHeight }, { top, height: item.offsetHeight }, 24);
    }),
  );

  // The approval stamp on the picture shown once it looks right, on every sheet of its change in
  // the first pass. Fresh from the last y, it thumps down.
  const stamp = createMemo(() => {
    const p = current();
    if (!p) return undefined;
    const list = answered() ?? [p];
    if (!list.every((q) => standingOf(props.state, props.run, q) === "looks_right")) return undefined;
    return { n: list.length, by: verdictOf(props.state, props.run, p)?.by };
  });
  // Those a note on the picture shown is on too, also one with a note of its own.
  const alike = createMemo(() => {
    const p = current();
    const c = change();
    return p && c ? alikeOf(p, c).filter((m) => m.key !== p.key) : [];
  });
  const changeWaits = (c: Change) => c.members.filter(waits).length;
  const position = () => (pass() === "changes" ? changes().findIndex((c) => c === change()) + 1 : order().findIndex((o) => o.key === currentKey()) + 1);
  const of = () => (pass() === "changes" ? changes().length : order().length);

  const passes = () => (
    <nav class="rv-passes" aria-label="Passes">
      <button type="button" class="rv-pass" data-pass="changes" aria-pressed={pass() === "changes"} disabled={!changes().length} onClick={() => setPass("changes")}>
        Changes <b class="num">{changes().length}</b>
      </button>
      <button type="button" class="rv-pass" data-pass="rest" aria-pressed={pass() === "rest"} disabled={!rest().length} onClick={() => setPass("rest")}>
        Rest <b class="num">{restToLook().length}</b>
      </button>
      <kbd class="rv-key" title="Switch pass">Tab</kbd>
    </nav>
  );
  // The ways to compare, as words with their keys, where the picture has two revisions.
  const modes = () => (
    <Show when={current() && comparable(current()!, against())}>
      <nav class="rv-modes" aria-label="How to compare">
        <For each={MODES}>
          {([key, label], k) => (
            <button type="button" data-mode={key} aria-pressed={mode() === key} title={`${label} (${k() + 1})`} onClick={() => setMode(key)}>
              {label}
            </button>
          )}
        </For>
      </nav>
    </Show>
  );
  const sheetOf = () => `${position()} of ${of()}`;
  const steps = (): Stepping => ({ position: position(), of: of(), unit: pass() === "changes" ? "change" : "picture", onStep: step });

  return (
    <div
      ref={root}
      class="bp-drawing rv"
      data-review
      tabIndex={-1}
      data-pass={pass()}
      data-grown={grown() ? "" : undefined}
      data-phone={phone() ? "" : undefined}
      role="dialog"
      aria-modal="true"
      aria-label="Review the pictures"
    >
      <header class="rv-head" data-band>
        <Show
          when={!phone()}
          fallback={
            <p class="rv-sheet-name">
              <b>{current() ? [current()!.parts.screen, current()!.parts.state].filter(Boolean).join(" · ") || current()!.picture.name : ""}</b>
              <span data-variant>{current() ? variantOf(current()!) : ""}</span>
            </p>
          }
        >
          <span class="rv-work">
            {props.state.work.pull ? `pull ${props.state.work.pull.number}` : props.state.work.branch}
          </span>
          {passes()}
        </Show>
        <Show when={localBy(props.run)}>
          {(who) => (
            <p class="rv-unproven" data-unproven title="A local run is the agent's word: notes reach the agent now, verdicts wait for CI">
              {who()}'s local run, notes only
            </p>
          )}
        </Show>
        <Show when={!phone()}>{modes()}</Show>
        <div class="rv-tools">
          <button type="button" class="rv-text" data-open-proof aria-pressed={proof()} title="The rest of the proof (p)" onClick={() => setProof((v) => !v)}>
            Proof <kbd>P</kbd>
          </button>
          {/* A phone has no keys to list. */}
          <Show when={!phone()}>
            <button type="button" class="rv-icon" aria-label="Show the keys" title="Keys (?)" onClick={() => setKeysShown((v) => !v)}>
              <kbd>?</kbd>
            </button>
          </Show>
          <button type="button" class="rv-icon" data-close-review aria-label="Close the review" title="Back to the work (Esc)" onClick={close}>
            <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
              <path d="M6 6l12 12M18 6L6 18" />
            </svg>
          </button>
        </div>
      </header>
      <div class="rv-body">
        <aside
          class="rv-side"
          data-sidebar
          data-open={indexOpen() ? "" : undefined}
          ref={(el) => (side = el)}
          aria-label={pass() === "changes" ? "Sheet index: changes" : "Sheet index: the rest"}
        >
          <h2 class="rv-index-title">
            <span>Sheet index</span>
            <Show when={phone()}>
              <button type="button" class="rv-icon" aria-label="Close the sheet index" onClick={() => setIndexOpen(false)}>
                <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
                  <path d="M6 6l12 12M18 6L6 18" />
                </svg>
              </button>
            </Show>
          </h2>
          <Show when={phone()}>
            <div class="rv-index-tools">
              {passes()}
              {modes()}
            </div>
          </Show>
          <Show when={mayAll()}>
            <button type="button" class="rv-all" data-everything-else aria-haspopup="dialog" title="Say it of all that is left, once you saw what that is (Shift+E)" onClick={askAll}>
              Everything else looks right <b class="num">{left().list.length}</b>
              <kbd class="rv-key">⇧E</kbd>
            </button>
          </Show>
          <Show
            when={pass() === "changes"}
            fallback={
              <RestList
                screens={screensOf(restToLook())}
                quiet={screensOf(restQuiet())}
                quietOpen={quietOpen() || !restToLook().length}
                onQuiet={setQuietOpen}
                run={props.run}
                state={props.state}
                current={currentKey()}
                checks={checks()}
                files={files() ?? ""}
                onPick={pick}
              />
            }
          >
            <ol class="rv-list">
              <For each={changes()}>
                {(c, k) => (
                  <li>
                    <button
                      type="button"
                      class="rv-item rv-change"
                      data-item={k()}
                      data-change-key={c.key}
                      data-size={c.members.length}
                      data-waits={changeWaits(c)}
                      aria-current={change() === c ? "true" : undefined}
                      onClick={() => pick(c.members[0]!.key)}
                    >
                      <b class="rv-count num">{c.members.length}</b>
                      <span class="rv-item-words">
                        <b>{[...new Set(c.members.map((m) => m.parts.screen || m.check))].join(", ")}</b>
                        <span class="rv-item-detail">
                          One look for {c.members.length} pictures
                        </span>
                        <span class="rv-cells" aria-hidden="true">
                          <For each={c.members}>{(m) => <i class={`rv-cell ${cellOf(props.state, props.run, m)}`} />}</For>
                        </span>
                      </span>
                      <Standing state={props.state} run={props.run} members={c.members} />
                    </button>
                  </li>
                )}
              </For>
            </ol>
          </Show>
        </aside>
        <div class="rv-main table" data-table data-full="" ref={(el) => (table = el)}>
          <div class="stage-hold" ref={(el) => (hold = el)}>
            <Show when={currentKey()} keyed>
              {(_key) => (
                <Stage
                  shown={current()!}
                  files={files()}
                  head={props.run.head}
                  repository={props.state.work.repository}
                  mode={shownMode()}
                  onMode={setMode}
                  checks={checks()}
                  noting={noting}
                  onTime={setTime}
                  onShows={setShows}
                  view={view()}
                  onView={setView}
                  panning={panning()}
                  full={grown()}
                  onFull={() => setGrown((v) => !v)}
                  against={against()}
                  sheet={sheetOf()}
                  flipped={flipped()}
                  strip={
                    <Show when={worthShowing(dots())}>
                      <Strip dots={dots()} picked={dotKey()} onPick={pickDot} />
                    </Show>
                  }
                />
              )}
            </Show>
            <Show when={stamp()}>
              {(s) => (
                <div class="rv-stamp" data-stamp data-fresh={fresh() === currentKey() ? "" : undefined} aria-label={`Looks right, ${s().n} ${s().n === 1 ? "sheet" : "sheets"}`}>
                  <Stamp seed={`stamp ${currentKey()}`}>
                    LOOKS RIGHT
                    <small>
                      {s().n} {s().n === 1 ? "SHEET" : "SHEETS"}
                      <Show when={s().by}>{(by) => <> · BY {by().toUpperCase()}</>}</Show>
                    </small>
                  </Stamp>
                </div>
              )}
            </Show>
          </div>
          <Show when={change()}>
            {(c) => (
              <ol class="rv-spots" data-spots aria-label="Where each picture of this change changed">
                <For each={c().members}>
                  {(m) => (
                    <li>
                      <button
                        type="button"
                        class="rv-spot"
                        {...pictureData(props.state, props.run, m)}
                        aria-current={m.key === currentKey() ? "true" : undefined}
                        title={title(m.parts)}
                        onClick={() => pick(m.key)}
                      >
                        <Spot shown={m} files={files()} phone={phone()} />
                        <span class="rv-spot-name">{[m.parts.screen, m.parts.state, m.parts.viewport, m.parts.theme].filter(Boolean).join(" ") || m.picture.name}</span>
                      </button>
                    </li>
                  )}
                </For>
              </ol>
            )}
          </Show>
          <Show when={phone() && current() && !isText(current()!.picture) && !isFilm(current()!.picture)}>
            <p class="rv-gestures" aria-hidden="true">
              <span>swipe: next</span>
              <span>tap: before ↔ after · hold: only changes</span>
            </p>
          </Show>
          <Show when={current()}>
            {(p) => (
              <ReviewBar
                shown={p()}
                run={props.run}
                state={props.state}
                viewer={props.viewer}
                repository={props.state.work.repository}
                notes={notes()}
                canNote={canNote()}
                sideBySide={mode() === "side"}
                onlyNow={!!against()}
                draft={composing() ? draft() : undefined}
                time={isFilm(p().picture) ? time() : undefined}
                steps={!phone() && steps()}
                onSaid={said}
                shows={shows()}
                onUndo={undo}
                undoing={undoing}
                undoes={gaveElsewhere() && toUndo().list}
                undoCount={toUndo().list.length}
                undoesRest={undoesRest()}
                onKeys={() => setKeysShown((v) => !v)}
                elsewhere={fromVariants()}
                onYourLook={!!against()?.said}
                onLook={(() => {
                  const look = dots().find((d) => d.look);
                  return look && look.key !== dotKey() ? () => pickDot(look.key) : undefined;
                })()}
                change={answered()}
                alike={alike()}
                onSplit={change() ? split : undefined}
                variants={screenOf()?.variants ?? []}
                viewports={screenOf()?.viewports ?? []}
                files={files()}
                menu={menu()}
                onMenu={setMenu}
                onFocus={behind}
                words={unsaidOn(p().key)}
                held={held()}
                onPlace={place}
                onWrite={write}
                onRefused={giveBack}
                onEdit={() => setHeld(false)}
                onDrop={drop}
              />
            )}
          </Show>
          <p class="rv-keys" data-keys-line aria-label="Keys">
            <For each={FOOT}>
              {([key, does]) => (
                <span>
                  <kbd>{key}</kbd> {does}
                </span>
              )}
            </For>
          </p>
          <Show when={proof()}>
            <ProofSheet run={props.run} runs={props.state.runs} now={Date.now() / 1000} onClose={() => setProof(false)} />
          </Show>
          <Show when={everything()}>
            {(now) => (
              <EverythingElse
                now={now()}
                left={left()}
                own={ownAll()}
                where={`${props.state.work.pull ? `pull ${props.state.work.pull.number}` : props.state.work.branch} at ${short(props.run.head)}`}
                onSay={(list) => void sayAll(list)}
                onAgain={askAll}
                onUndo={() => void undoAll()}
                onClose={closeAll}
              />
            )}
          </Show>
          <Show when={keysShown()}>
            <dl class="keys" data-keys aria-label="Keys">
              <For each={KEYS}>
                {([keys, what]) => (
                  <div>
                    <dt>
                      <For each={keys}>{(k) => <kbd>{k}</kbd>}</For>
                    </dt>
                    <dd>{what}</dd>
                  </div>
                )}
              </For>
            </dl>
          </Show>
        </div>
        {/* A phone steps along its foot, one place whatever the verdict's row holds. */}
        <Show when={phone()}>
          <nav class="rv-foot" aria-label="Sheets">
            <Steps
              {...steps()}
              between={(place) => (
                <button type="button" class="rv-index-handle" data-open-index aria-expanded={indexOpen()} onClick={() => setIndexOpen((v) => !v)}>
                  <span class="grab" aria-hidden="true" />
                  Sheet index
                  {place}
                </button>
              )}
            />
          </nav>
        </Show>
      </div>
    </div>
  );
}

/** Which of a picture's variants it is, as the phone's band says it under its name. */
const variantOf = (p: Shown) => [p.parts.viewport, p.parts.theme, isFilm(p.picture) ? "film" : ""].filter(Boolean).join(", ");

/** Where the review is among its pictures or changes, and what steps through them. */
interface Stepping {
  position: number;
  of: number;
  /** What `position` counts: changes in the first pass, pictures in the second. */
  unit: "change" | "picture";
  onStep: (by: number) => void;
}

/** A step back, the place, a step on; `between` draws what holds the place. */
function Steps(props: Stepping & { between?: ((place: JSX.Element) => JSX.Element) | undefined }) {
  const place = (
    <span class="num" data-position>
      {props.unit === "change" ? "Change " : ""}
      {props.position} of {props.of}
    </span>
  );
  return (
    <>
      <Button kind="text" class="rv-step" aria-label={`Previous ${props.unit}`} title="Previous (k)" data-step onClick={() => props.onStep(-1)} disabled={props.position <= 1}>
        ‹
      </Button>
      {props.between ? props.between(place) : place}
      <Button kind="text" class="rv-step" aria-label={`Next ${props.unit}`} title="Next (j)" data-step onClick={() => props.onStep(1)} disabled={props.position >= props.of}>
        ›
      </Button>
    </>
  );
}

/** The keys along the foot. */
const FOOT: [string, string][] = [
  ["Y", "looks right"],
  ["J", "next"],
  ["N", "note"],
  ["Esc", "back"],
  ["?", "all keys"],
];

/** Every key of the review, as the list `?` shows says them. */
const KEYS: [string[], string][] = [
  [["Tab"], "The other pass: the changes many pictures show, or the rest one by one (from a control you tabbed to, the next control)"],
  [["J", "K"], "Next and previous change, or picture in the rest"],
  [["H", "L"], "Previous and next picture of the change"],
  [["X"], "Split the picture off its change: it waits in the rest"],
  [["Y"], "Looks right: on each picture of the change this one answers for, or as far as the last reach"],
  [["⇧", "Y"], "How far looks right reaches: 1 to 4 pick a shape, arrows or H J K L and Space a tile, Y says it"],
  [["⇧", "E"], "Everything else looks right: first says what is left, then asks"],
  [["U"], "Take back looks right, here or the last one you gave"],
  [["N"], "Note the whole picture, also on those on which exactly the same changed; drag on it to mark a region"],
  [["A"], "Add a note of another variant here, in its place"],
  [["T"], "The other theme of this screen"],
  [["V"], "The other viewport of this screen"],
  [["1", "5"], "Side by side, slider, see through, only changes, switch"],
  [["←", "→"], "Move the slider"],
  [["[", "]"], "Compare now with the older or newer run on the strip"],
  [["B"], "Compare now with the base"],
  [["F"], "Grow the drawing, the bands gone, and back"],
  [["P"], "The rest of the proof: what ran where and how long, checks, tests, red before green"],
  [["<", ">"], "Play films slower and faster"],
  [["+", "−", "0"], "Zoom in, out, and the whole picture; pinch zooms where the pointer is"],
  [["Space"], "Play or pause a film; zoomed in, hold and drag to move the picture"],
  [["⌘", "Enter"], "Add the note"],
  [["Esc"], "Close what is open, then back to the work"],
  [["?"], "Show or hide these keys"],
];

/** Where pictures stand, as a mark: all look right (the strongest, in the ok tone), open notes, or how many wait. */
function Standing(props: { state: Snapshot; run: Run; members: Shown[] }) {
  const standings = () => props.members.map((m) => standingOf(props.state, props.run, m));
  const noted = () => new Set(props.members.flatMap((m) => notesOn(props.state, m.check, m.picture.name, props.run).map((n) => n.note.id))).size;
  const waiting = () => standings().filter((s) => s === "none").length;
  return (
    <Show
      when={standings().every((s) => s === "looks_right")}
      fallback={
        <Show when={noted()} fallback={<Mark level="quiet">{waiting()} wait</Mark>}>
          {(n) => (
            <Mark level="normal">
              {n()} {n() === 1 ? "note" : "notes"}
            </Mark>
          )}
        </Show>
      }
    >
      <Mark level="strong" tone="ok">
        Looks right
      </Mark>
    </Show>
  );
}

/** How a picture stands, as its cell in the sheet index draws it. */
function cellOf(state: Snapshot, run: Run, p: Shown): string {
  const standing = standingOf(state, run, p);
  const kind = standing === "looks_right" ? "ok" : standing === "needs_change" ? "noted" : toLookAt(p) ? "waits" : "quiet";
  return `${kind}${isFilm(p.picture) ? " film" : ""}${lookAgain(state, run, p) ? " again" : ""}`;
}

/** What a picture's own attributes say, for a button that picks it. */
function pictureData(state: Snapshot, run: Run, p: Shown) {
  return {
    "data-picture": p.key,
    "data-change": p.picture.change,
    "data-flaky": String(!!p.picture.flaky),
    "data-verdict": standingOf(state, run, p),
    "data-again": lookAgain(state, run, p) ? "" : undefined,
  };
}

/** What the fold of screens nobody has to look at says: how many are unchanged, and how many hold
 * a film that varies by itself, which did change. */
function quietWords(quiet: Screen[]): string {
  const varying = quiet.filter((s) => s.variants.some((p) => variesByItself(p))).length;
  const still = quiet.length - varying;
  const count = (n: number) => `${n} ${n === 1 ? "screen" : "screens"}`;
  if (!varying) return `${count(still)} unchanged`;
  const vary = varying === 1 ? "varies by itself" : "vary by themselves";
  return still ? `${count(still)} unchanged, ${varying} ${vary}` : `${count(varying)} ${vary}`;
}

/** The parts that place a variant in the sheet index: its viewport and theme. */
const partsOf = (p: Shown) => [p.parts.viewport, p.parts.theme].filter(Boolean).join(" ");

/** The sheet index's columns, a theme and viewport each, stills and films alike: those every
 * variant names in full, then each part no full one has. */
function columnsOf(variants: Shown[]): string[] {
  const full = variants.filter((p) => p.parts.viewport && p.parts.theme).map(partsOf);
  const rest = variants.map(partsOf).filter((c) => !c || !full.some((f) => agrees(f, c)));
  const columns = [...new Set([...full, ...rest])];
  return columns.length ? columns.map((c) => c || "file") : ["file"];
}

/** Whether a column agrees with every part a variant names. */
const agrees = (column: string, parts: string) => parts.split(" ").filter(Boolean).every((w) => column.split(" ").includes(w));

/** The column a variant takes: the first that agrees with every part it names. */
const columnOf = (columns: string[], p: Shown) => {
  const parts = partsOf(p);
  const at = columns.findIndex((c) => (parts ? agrees(c, parts) : c === "file"));
  return at < 0 ? 0 : at;
};

/** How many lines the cells of `variants` take: as many as the most that share a column. */
const linesOf = (columns: string[], variants: Shown[]) => {
  const taken = columns.map(() => 0);
  for (const p of variants) taken[columnOf(columns, p)]!++;
  return Math.max(...taken);
};

/** A column's head in a few letters: the viewport over the theme. */
const SHORT: Record<string, string> = { desktop: "desk", mobile: "phone", tablet: "tab", light: "light", dark: "dark" };
const shortOf = (word: string) => SHORT[word] ?? word.slice(0, 5);

/** The second pass's sheet index: a row per screen of the rest as the tool took it, a cell per
 * variant in a column per theme and viewport, its films on lines of their own under its stills
 * in the same columns, so hundreds of pictures stay a short list that never scrolls sideways;
 * what has nothing to look at folds behind a break line after them. */
function RestList(props: {
  screens: Screen[];
  quiet: Screen[];
  quietOpen: boolean;
  onQuiet: (open: boolean) => void;
  run: Run;
  state: Snapshot;
  current: string | undefined;
  checks: number;
  files: string;
  onPick: (key: string) => void;
}) {
  // Each picture's place in the list, as the sidebar keeps it in view.
  const places = createMemo(() => new Map([...props.screens, ...props.quiet].flatMap((s) => s.variants).map((p, k) => [p.key, k])));
  const columns = createMemo(() => columnsOf([...props.screens, ...props.quiet].flatMap((s) => s.variants)));
  const grid = () => ({ "grid-template-columns": `repeat(${columns().length}, var(--cell))` });
  const Line = (line: { variants: Shown[] }) => (
    <span class="rv-row" style={grid()}>
      <For each={line.variants}>
      {(p) => (
        <button
          type="button"
          class={`rv-cell ${cellOf(props.state, props.run, p)}`}
          style={{ "grid-column": String(columnOf(columns(), p) + 1) }}
          data-item={places().get(p.key)}
          {...pictureData(props.state, props.run, p)}
          aria-current={props.current === p.key ? "true" : undefined}
          aria-label={`${title(p.parts)}: ${WORDS[p.picture.change].toLowerCase()}${isFilm(p.picture) ? ", film" : ""}`}
          title={`${title(p.parts)}: ${WORDS[p.picture.change].toLowerCase()}${isFilm(p.picture) ? ", film" : ""}${props.checks > 1 ? `, ${p.check}` : ""}`}
          onClick={() => props.onPick(p.key)}
        >
          <Thumb shown={p} files={props.files} />
        </button>
      )}
      </For>
    </span>
  );
  // A screen's stills, or its films when it has only those.
  const stillsOr = (s: Screen) => {
    const stills = s.variants.filter((p) => !isFilm(p.picture));
    return stills.length ? stills : s.variants;
  };
  // Its films on lines of their own, when it has stills too.
  const filmsUnder = (s: Screen) => (stillsOr(s) === s.variants ? [] : s.variants.filter((p) => isFilm(p.picture)));
  const lines = (s: Screen) => linesOf(columns(), stillsOr(s)) + linesOf(columns(), filmsUnder(s));
  const screen = (s: Screen) => (
    <li class="rv-screen" data-screen={s.key} style={{ "--lines": lines(s) }}>
      <span class="rv-screen-name" title={s.label}>
        {s.label}
      </span>
      <Show when={s.variants.some((p) => lookAgain(props.state, props.run, p))}>
        <span class="rv-again" data-again-mark title="It changed since a person said it looks right, or since its note">
          <Mark level="normal">Look again</Mark>
        </span>
      </Show>
      <Line variants={stillsOr(s)} />
      <Show when={filmsUnder(s).length}>
        <span class="rv-line-name">film</span>
        <Line variants={filmsUnder(s)} />
      </Show>
    </li>
  );
  return (
    <>
      <div class="rv-screen rv-columns" aria-hidden="true">
        <span class="rv-screen-name" />
        <span class="rv-row" style={grid()}>
          <For each={columns()}>
            {(c) => (
              <span class="rv-column" title={c}>
                <For each={c.split(" ")}>{(w) => <span>{shortOf(w)}</span>}</For>
              </span>
            )}
          </For>
        </span>
      </div>
      <ol class="rv-list rv-sheets">
        <For each={props.screens}>{screen}</For>
      </ol>
      <Show when={props.quiet.length}>
        <button type="button" class="rv-fold" data-fold-quiet aria-expanded={props.quietOpen} onClick={() => props.onQuiet(!props.quietOpen)}>
          <BreakLine seed="quiet">
            {quietWords(props.quiet)}
          </BreakLine>
        </button>
        <ol class="rv-list rv-sheets" hidden={!props.quietOpen}>
          <For each={props.quiet}>{screen}</For>
        </ol>
      </Show>
    </>
  );
}

/** Size of a changed spot's box, in CSS pixels, smaller on a phone. */
const spotSize = (phone: boolean): [number, number] => (phone ? [104, 64] : [148, 92]);

/** A picture's changed spot, cut from its after: the box around its parts, as big as fits. */
function Spot(props: { shown: Shown; files: string; phone: boolean }) {
  const box = () => spotOf(props.shown);
  const size = () => props.shown.picture.comparison?.size_after ?? [1, 1];
  const spot = () => spotSize(props.phone);
  const style = () => {
    const b = box();
    if (!b) return undefined;
    const [w, h] = size();
    const [sw, sh] = spot();
    const [bw, bh] = [b[2] - b[0], b[3] - b[1]];
    const s = Math.min(sw / bw, sh / bh);
    return {
      width: `${w * s}px`,
      height: `${h * s}px`,
      left: `${-b[0] * s + (sw - bw * s) / 2}px`,
      top: `${-b[1] * s + (sh - bh * s) / 2}px`,
    };
  };
  return (
    <span class="rv-spot-cut" style={{ width: `${spot()[0]}px`, height: `${spot()[1]}px` }}>
      <Show when={props.files && props.shown.picture.after && style()} fallback={<Thumb shown={props.shown} files={props.files} />}>
        {(s) => <img src={fileUrl(props.files, props.shown.picture.after!)} alt="" loading="lazy" decoding="async" style={s()} />}
      </Show>
    </span>
  );
}

/** Under the picture on the stage: what this person can say about it and where it stands, the
 * way to the next picture (a phone has that in its foot), the notes on it, and the note being
 * written. */
function ReviewBar(props: {
  shown: Shown;
  run: Run;
  state: Snapshot;
  viewer: Looker | undefined;
  repository: string;
  notes: Noted[];
  canNote: boolean;
  sideBySide: boolean;
  /** An earlier run is on the left, so notes go on now's side only. */
  onlyNow: boolean;
  draft: Draft | undefined;
  time: number | undefined;
  /** The steps through the pictures, unless they are elsewhere, as on a phone. */
  steps: Stepping | false;
  /** Looks right was said on these, and whether the host took all of it: on to the next picture
   * that waits. */
  onSaid: (list: Shown[], taken: Promise<boolean>) => void;
  /** Whether the picture is on the screen: before that it gets no looks right. */
  shows: Shows;
  /** Takes back looks right here, or the last one given; what the host said if it refused. */
  onUndo: (what?: Undoing) => Promise<string | undefined>;
  /** What Undo would take back now. */
  undoing: () => Undoing;
  /** What the last looks right was said on, when Undo would go back to it. */
  undoes: Shown[] | undefined;
  /** How many pictures Undo takes looks right back from. */
  undoCount: number;
  /** Whether those are everything else, said in one go, without the one shown. */
  undoesRest: boolean;
  onKeys: () => void;
  /** Open notes on the screen's other variants. */
  elsewhere: Elsewhere[];
  /** The words of the note being written, once it has any. */
  words: Unsaid | undefined;
  /** Whether leaving was held back over words not sent yet. */
  held: boolean;
  /** Marks where the note being written is. */
  onPlace: (draft: Draft) => void;
  /** Writes the note on the picture of this key. */
  onWrite: (key: string, note: Unsaid) => void;
  /** Gives a refused note back to the picture of this key. */
  onRefused: (key: string, note: Unsaid) => void;
  /** The edit of a note moved on: it began, has other words, or ended. */
  onEdit: () => void;
  /** Drops the note being written, its words too. */
  onDrop: () => void;
  /** Every variant of the screen, for a looks right that reaches more than this picture. */
  variants: Shown[];
  /** The same variants per viewport, as the board of how far looks right reaches shows them. */
  viewports: Screen["viewports"];
  files: string;
  /** Compares now with the run of the last looks right, when the strip has it and it is not
   * shown already. */
  onLook: (() => void) | undefined;
  /** Whether the stage compares with your look, whose line above the picture says who said it
   * looks right, so it is not said again here. */
  onYourLook: boolean;
  /** Where the choice of how far a looks right reaches is open: beside its arrow, or floating
   * on the screen for a held Y. */
  menu: Menu;
  onMenu: (open: Menu) => void;
  /** A tile focused on the board: its picture is shown behind it. */
  onFocus: (key: string) => void;
  /** The pictures of the change shown, in the first pass, that looks right answers for. */
  change: Shown[] | undefined;
  /** The other pictures of the change on which exactly the same changed: a note is on them too. */
  alike: Shown[];
  /** Splits the picture shown off its change. */
  onSplit: (() => void) | undefined;
}) {
  const [error, setError] = createSignal("");
  const words = () => props.words?.words ?? "";
  // The note being edited, and its words so far.
  const [editing, setEditing] = createSignal<{ id: string; words: string }>();
  createEffect(on(editing, () => props.onEdit(), { defer: true }));
  // Whether an edit takes the linked notes along: almost always, so it starts checked.
  const [alsoLinked, setAlsoLinked] = createSignal(true);
  const verdict = createMemo(() => verdictOf(props.state, props.run, props.shown));
  const unstable = createMemo(() => unstableOf(props.state, props.run, props.shown));
  // Why this picture gets no verdict, in a few words; the reason in full is its title.
  const never = (): [string, string] | undefined => {
    if (localBy(props.run)) return ["Verdicts on CI", "A local run is unproven, so its pictures get a verdict on CI."];
    if (props.shown.picture.flaky) return ["Flaky", "Flaky pictures change from run to run, so they never wait for a verdict."];
    if (variesByItself(props.shown)) return ["Varies by itself", "The base commit differs there from run to run too, so this film asks for no look."];
    if (!toLookAt(props.shown)) return ["Unchanged", "Unchanged pictures need no verdict."];
    return undefined;
  };
  const standing = createMemo(() => standingOf(props.state, props.run, props.shown));
  const state = () => (never() ? "never" : standing());
  const since = createMemo(() => changedSince(props.state, props.run, props.shown));
  const again = createMemo(() => lookAgain(props.state, props.run, props.shown));
  // The numbers of the notes made before it changed, as the list numbers them.
  const sinceNotes = () => props.notes.filter((n) => since()?.notes.includes(n.note.id)).map((n) => n.n);
  // With an earlier run on the left, a note goes on now's side only: the before it would also
  // mark is not shown.
  const both = () => !props.onlyNow && props.shown.picture.before != null && props.shown.picture.after != null;
  /** Where a note goes, in words: its mark may not be on the screen in every way to compare. */
  const onSides = (d: Draft) => {
    if (!props.onlyNow && (props.shown.picture.before == null || props.shown.picture.after == null)) return "";
    const [before, after] = props.onlyNow ? ["the base", "Now"] : ["Before", "After"];
    return ` on ${d.both ? `${before} and ${after}` : d.side === "after" ? after : before}`;
  };
  /** The moment a note is at, rounded as the film's clock shows it and the host keeps it. */
  const momentOf = (d: Draft) => {
    const at = d.time ?? props.time;
    return at == null ? undefined : hundredths(at);
  };
  // Who says it: the page shows what they say at once, and the host settles it behind.
  const by = () => signedIn(props.viewer)?.login ?? "";
  // What a plain looks right says looks right: every picture of the change it answers for, or as
  // far as the last reach went (this picture and a film's still at first), but what looks right already.
  const reach = () => {
    const list = props.change ? [props.shown, ...props.change.filter((q) => q.key !== props.shown.key)] : covered(props.shown, props.variants, lastReach());
    return list.filter((q) => standingOf(props.state, props.run, q) !== "looks_right");
  };
  // Pressed once what it would say holds: on a change, once every picture it answers for looks right,
  // so one that looked right before never keeps the rest waiting.
  const pressed = () => (props.change ? props.change.every((q) => standingOf(props.state, props.run, q) === "looks_right") : !!verdict());
  // Looks right was pressed before the picture was on the screen, which may come a moment later:
  // said until it is pressed again, another picture shows, or something else is said of this one.
  const [early, setEarly] = createSignal(false);
  const about = createMemo(() => [props.shown.key, standing(), pressed(), !!props.draft].join());
  createEffect(on(about, () => setEarly(false), { defer: true }));
  // On to the next picture at once; a refusal is said on whichever picture shows then.
  const send = async (list: Shown[] = reach()) => {
    if (props.shows !== "shown") {
      setEarly(true);
      return;
    }
    setEarly(false);
    setError("");
    props.onMenu(false);
    // Shown as one step, however many pictures it is on.
    const answer = looksRight(props.state, props.run, list, by());
    props.onSaid(list, answer.then((refused) => !refused.length));
    const refused = await answer;
    if (refused.length) setError(list.length > 1 ? `Looks right on ${refused.length} of ${list.length}: ${refused[0]!.error}` : `Looks right on ${title(refused[0]!.shown.parts)}: ${refused[0]!.error}`);
  };
  // A press outside the choice closes it.
  onMount(() => {
    // Moving to another picture keeps it open, its picks kept, for marking quickly.
    const away = (e: PointerEvent) =>
      props.menu && !(e.target as HTMLElement | null)?.closest("[data-say-more], [data-say-menu], [data-picture], [data-step], [data-sidebar]") && props.onMenu(false);
    document.addEventListener("pointerdown", away);
    onCleanup(() => document.removeEventListener("pointerdown", away));
  });
  /** The way out when the earlier run on the left is what does not load. */
  const orBase = () => (props.onlyNow && props.shown.picture.before ? ", or compare with the base (B)" : "");
  const all = (): Draft => ({ side: props.shown.picture.after ? "after" : "before", region: WHOLE });
  const whole = () => {
    props.onWrite(props.shown.key, { draft: all(), words: "" });
    queueMicrotask(() => document.querySelector<HTMLElement>("textarea[data-words]")?.focus());
  };
  const add = async (e: Event) => {
    e.preventDefault();
    const d = props.draft;
    const text = words().trim();
    if (!d || !text) return;
    const time = momentOf(d);
    const on = props.shown;
    const kept = props.words;
    const link = kept?.from;
    const said = makeNote(
      props.run,
      {
        check: props.shown.check,
        picture: props.shown.picture.name,
        side: sidesOf(d, !!d.both),
        region: d.region,
        ...(time != null ? { time } : {}),
        words: text,
        ...(link ? { link } : {}),
        // On a change, the one note is on each picture on which exactly the same changed.
        ...(props.change ? { also: props.alike.map((q) => q.picture.name) } : {}),
      },
      by(),
    );
    setError("");
    props.onDrop();
    const refused = await said;
    // Refused, the note comes back to write again, as it was, on the picture it was on.
    if (refused) {
      setError(on.key === props.shown.key ? refused : `Your note on ${title(on.parts)}: ${refused}`);
      props.onRefused(on.key, { ...kept, draft: d, words: text });
    }
  };
  // Saves the words being edited, on that note alone or with `linked` on its linked notes too.
  const save = async (linked: boolean) => {
    const e = editing();
    const text = e?.words.trim();
    const note = props.notes.find((n) => n.note.id === e?.id)?.note;
    if (!e || !text || !note) return;
    setError("");
    setEditing(undefined);
    const refused = await editNote(props.state, note, text, linked);
    if (refused) {
      setError(refused);
      setEditing(e);
    }
  };
  // A press of the mouse or a finger does what its button said as it began: what another person says
  // before it is let go never turns it into taking back theirs. A press by key is of what stands as it clicks.
  let began: { undoing: Undoing; undone: Map<string, PictureVerdict | undefined>; pressed: boolean; run: string; on: { shown: Shown } & Stood; reach: ({ shown: Shown } & Stood)[]; twice?: boolean } | undefined;
  /** The looks right that stands on a picture, and the words of its open notes by id: copies, since a live
   * update changes a note in place. */
  type Stood = { verdict: string; notes: Map<string, string> };
  const verdictOn = (q: Shown) => {
    const v = verdictOf(props.state, props.run, q);
    return `${v?.by} ${v?.at}`;
  };
  const stood = (q: Shown): Stood => ({
    verdict: verdictOn(q),
    notes: new Map(notesOn(props.state, q.check, q.picture.name, props.run).map(({ note }): [string, string] => [note.id, note.words])),
  });
  onMount(() => {
    const begin = () => {
      const undoing = props.undoing();
      const undone = new Map(undoing.list.map((q) => [q.key, verdictOf(props.state, props.run, q)] as const));
      began = { undoing, undone, pressed: pressed(), run: props.run.id, on: { shown: props.shown, ...stood(props.shown) }, reach: reach().map((q) => ({ shown: q, ...stood(q) })) };
    };
    document.addEventListener("pointerdown", begin, { capture: true });
    onCleanup(() => document.removeEventListener("pointerdown", begin, { capture: true }));
  });
  /** What stood as the press that ends in `click` began; a click by key has no count. */
  const start = (click: MouseEvent) => {
    if (!(click.detail > 0)) return undefined;
    const at = began;
    began = undefined;
    return at && { ...at, twice: click.detail > 1 };
  };
  const undo = async (at?: typeof began) => {
    // The second click of a double click would be of what stands once the first was taken back.
    if (at?.twice) return;
    // Undo of everyone's is of the answers there as its press began: it takes nothing back once
    // another came in on one of them, but for one's own that the host settles. The last looks right is
    // one's own alone anyway, and so is one on a film that varies by itself.
    const cameIn = (q: Shown) => {
      const [was, is] = [at?.undone.get(q.key), verdictOf(props.state, props.run, q)];
      return !!is && !variesByItself(q) && (is.by !== was?.by || (is.at !== was.at && is.by !== by()));
    };
    if (at && !at.undoing.last && at.undoing.list.some(cameIn)) return;
    setError("");
    setError((await props.onUndo(at?.undoing)) ?? "");
  };
  const press = (click: MouseEvent) => {
    const at = start(click);
    if (at?.pressed ?? pressed()) return void undo(at);
    if (!at) return void send();
    // Looks right is of what the press began on: on another picture by now it says nothing, nor over
    // words on this one that are new: another person's note, or any note edited, which anyone may do.
    // One another person answered or made a note on since is left out.
    const noted = (q: typeof at.on) =>
      notesOn(props.state, q.shown.check, q.shown.picture.name, props.run).some(({ note }) => {
        const was = q.notes.get(note.id);
        return was === undefined ? note.by !== by() : was !== note.words;
      });
    if (at.on.shown.key !== props.shown.key || at.run !== props.run.id || noted(at.on)) return;
    const list = at.reach.filter((q) => stood(q.shown).verdict === q.verdict && !noted(q)).map((q) => q.shown);
    if (list.length) void send(list);
  };
  /** Enter held down presses a button again and again; only a press of its own counts. */
  const once = (e: KeyboardEvent) => e.repeat && e.key === "Enter" && e.preventDefault();
  const REST = "Take back that everything else looks right";
  // A note of another variant, made here in its place and words.
  const copy = async (from: Elsewhere) => {
    setError("");
    const refused = await makeNote(props.run, copyAsk(props.shown, from), by());
    setError(refused ?? "");
  };
  // Its words in the note being written; with none, a note of the whole picture to drag on.
  const useWords = (from: Elsewhere) => {
    props.onWrite(props.shown.key, { draft: props.draft ?? all(), words: from.note.words, from: from.note.id });
    queueMicrotask(() => document.querySelector<HTMLElement>("textarea[data-words]")?.focus());
  };
  const resolve = async (note: Note) => {
    setError("");
    setError((await resolveNote(props.state, note, by())) ?? "");
  };
  const noteHint = () =>
    isText(props.shown.picture)
      ? "Note what should change in this text"
      : props.sideBySide
      ? `Drag on ${both() ? "either picture" : "the picture"} to mark what should change, or note the whole picture`
      : "Side by side, drag on a picture to mark what should change; or note the whole picture";
  return (
    <div class="verdict" data-said={state()} aria-live="polite">
      <div class="decide">
        <Switch>
          <Match when={never()}>{(why) => <p class="hint" title={why()[1]}>{why()[0]}</p>}</Match>
          <Match when={canSay(props.viewer)}>
            <span class="rv-split">
            <Button
              kind="filled"
              class="rv-say"
              keyHint="Y"
              data-say="looks_right"
              aria-pressed={pressed()}
              title={
                pressed()
                  ? props.undoesRest ? REST : "Take back looks right"
                  : props.notes.length
                    ? "Looks right resolves its notes, and holds as long as it stays the same"
                    : "Looks right holds as long as it stays the same"
              }
              // Pressed again, it takes the verdict back, as Undo does.
              onClick={press}
              onKeyDown={once}
            >
              Looks right
              <Show when={(props.change?.length ?? 0) > 1}><span class="rv-long">, all {props.change?.length}</span></Show>
            </Button>
            <span class="say-more">
              <Button
                kind="filled"
                class="rv-more"
                data-say-more
                aria-haspopup="dialog"
                aria-expanded={!!props.menu}
                aria-label="How far looks right reaches"
                title="How far looks right reaches (Shift+Y)"
                onClick={() => props.onMenu(props.menu ? false : "here")}
              >
                <Icon name="chevron" size={14} />
              </Button>
              <Reach
                shown={props.shown}
                variants={props.variants}
                viewports={props.viewports}
                state={props.state}
                run={props.run}
                files={props.files}
                menu={props.menu}
                onMenu={props.onMenu}
                onFocus={props.onFocus}
                onSay={(list: Shown[], scope: Scope | undefined) => {
                  if (scope) setLastReach(scope);
                  void send(list);
                }}
              />
            </span>
            </span>
          </Match>
          <Match when={signedIn(props.viewer)}>
            <p class="hint" data-cannot title={`Giving a verdict needs write access to ${props.repository}`}>
              Needs write access
            </p>
          </Match>
          <Match when={maySignIn(props.viewer)}>
            <a class="bp-link" href={signIn()} data-sign-in title="Sign in to say whether it looks right">
              Sign in to review
            </a>
          </Match>
        </Switch>
        <Show when={props.canNote && !props.draft}>
          <Button kind="outline" keyHint="N" data-whole title={noteHint()} onClick={whole}>
            Note<Show when={props.alike.length}><span class="rv-long"> the change</span></Show>
          </Button>
        </Show>
        <Show when={props.onSplit}>
          {(split) => (
            <Button kind="outline" keyHint="X" data-split title="Look at this picture on its own: it waits in the rest (x)" onClick={() => split()()}>
              Split off
            </Button>
          )}
        </Show>
        <Show when={early()}>
          <p class="said" data-early role="status">
            {props.shows === "shown"
              ? "Not said yet: the picture was not here when you pressed. Press again."
              : props.shows === "failed"
                ? `This picture did not load, so it cannot look right yet. Reload the page${orBase()}.`
                : `Not said yet: this picture is still loading. Press again once you see it${orBase()}.`}
          </p>
        </Show>
        <Show when={standing() === "needs_change"}>
          <p class="said bad" title={`${props.notes.length} open ${props.notes.length === 1 ? "note" : "notes"}`}>
            <Mark level="strong">Needs change</Mark>
          </p>
        </Show>
        <Show when={standing() === "looks_right" && verdict()}>
          {(v) => (
            <p class="said ok" title={[ago(Date.now() / 1000 - v().at), carried(v(), props.run)].filter(Boolean).join(", ")}>
              <span>
                by <b>{v().by}</b>
              </span>
              <Show when={canSay(props.viewer) && !never()}>
                <Button kind="text" keyHint="U" data-withdraw onKeyDown={once} title={props.undoesRest ? `${REST} (u)` : props.undoCount > 1 ? `Take back looks right on all ${props.undoCount} pictures it was said of (u)` : "Take back looks right (u)"} onClick={(e: MouseEvent) => void undo(start(e))}>
                  {props.undoesRest ? "Undo everything else" : "Undo"}
                </Button>
              </Show>
            </p>
          )}
        </Show>
        <Show when={variesByItself(props.shown) && !localBy(props.run) && mayTakeBack(props.state, props.run, props.shown, props.viewer)}>
          <Button kind="text" keyHint="U" data-withdraw onKeyDown={once} title={props.undoesRest ? `${REST} (u)` : "Take back your own looks right on this film (u)"} onClick={(e: MouseEvent) => void undo(start(e))}>
            {props.undoesRest ? "Undo everything else" : "Undo your looks right"}
          </Button>
        </Show>
        <Show when={canSay(props.viewer) && props.undoes}>
          {(list) => (
            <Button
              kind="text"
              keyHint="U"
              data-withdraw
              onKeyDown={once}
              title={`Take back looks right on ${title(list()[0]!.parts)}${list().length > 1 ? ` and ${list().length - 1} more` : ""} (u)`}
              onClick={(e: MouseEvent) => void undo(start(e))}
            >
              {props.undoesRest ? "Undo everything else" : "Undo"}
            </Button>
          )}
        </Show>
        <Show when={standing() === "looks_right" && unstable()}>
          <p
            class="flaky-note"
            data-unstable-note
            title="Nothing this check reads changed since it looked right, yet this run recorded it differently, so the looks right holds"
          >
            Unstable: same code, recorded differently
          </p>
        </Show>
        <Show when={since() && (sinceNotes().length || !props.onYourLook) ? since() : undefined}>
          {(s) => (
            <p class="said again" data-again title={again() ? "The verdict and the notes stay as they were: say looks right again, or resolve the notes" : "The verdict stays as it was; this film asks for no look"}>
              <Show
                when={sinceNotes().length}
                fallback={
                  <span>
                    Changed since <b>{s().verdict?.by}</b> said it looks right at {short(s().verdict?.head ?? "")}
                    {again() ? ": look again" : ""}
                    <Show when={props.onLook}>
                      {(go) => (
                        <>
                          {", "}
                          <Button kind="text" data-compare-look title="Compare now with what it showed when it looked right" onClick={() => go()()}>
                            compare with that look
                          </Button>
                        </>
                      )}
                    </Show>
                  </span>
                }
              >
                <span>
                  Changed since {sinceNotes().length === 1 ? "note" : "notes"} <b>{sinceNotes().join(", ")}</b>: check {sinceNotes().length === 1 ? "it" : "them"}, then resolve or keep
                </span>
              </Show>
            </p>
          )}
        </Show>
        <Show when={props.steps}>
          {(steps) => (
            <span class="step">
              <Steps {...steps()} />
            </span>
          )}
        </Show>
      </div>
      <Show when={props.notes.length}>
        <ol class="note-list" data-notes aria-label="Notes on this picture">
          <For each={props.notes}>
            {(n) => (
              <li data-note={n.note.id} data-n={n.n} data-old={String(n.old)} class={n.old ? "old" : ""}>
                <span class="n" aria-hidden="true">
                  {n.n}
                </span>
                <Show
                  when={editing()?.id === n.note.id}
                  fallback={
                <p class="words">
                  {n.note.words}
                  <span class="who" title={ago(Date.now() / 1000 - n.note.at)}>
                    {n.note.by}, {n.note.side === "both" ? "both sides" : n.note.side}
                    <Show when={n.note.time != null}>, at {n.note.time!.toFixed(2)} s</Show>
                    <Show when={fromWhere(n.note, props.run)}>{(where) => <>, {where()}</>}</Show>
                    <Show when={n.note.also?.length}>
                      {(more) => (
                        <span data-on-change>
                          , on the change with {more()} more {more() === 1 ? "picture" : "pictures"}
                        </span>
                      )}
                    </Show>
                  </span>
                  <Show when={since()?.notes.includes(n.note.id)}>
                    <span class="changed" data-changed-since>
                      changed since
                    </span>
                  </Show>
                </p>
                  }
                >
                  {/* Its words, to change; linked notes take them too when the person says so. */}
                  <form class="edit-note" data-edit-note onSubmit={(e) => (e.preventDefault(), void save(alsoLinked() && linkedWith(props.state, n.note).length > 0))}>
                    <textarea
                      data-edit-words
                      rows="3"
                      ref={(el) => grows(el, () => editing()?.words ?? "")}
                      value={editing()?.words ?? ""}
                      aria-label="The note's words"
                      onInput={(e) => setEditing({ id: n.note.id, words: e.currentTarget.value })}
                      onKeyDown={(e) => {
                        if (e.key === "Escape") setEditing(undefined);
                        if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) e.currentTarget.form?.requestSubmit();
                      }}
                    />
                    <span class="act">
                      <Button kind="filled" type="submit" data-save-note>
                        Save
                      </Button>
                      <Show when={linkedWith(props.state, n.note).length}>
                        {(others) => (
                          <CheckBox data-save-linked title="The same words on the linked notes of the screen's other variants" checked={alsoLinked()} onChange={setAlsoLinked}>
                            Also on {others() === 1 ? "the linked note" : `the ${others()} linked notes`}
                          </CheckBox>
                        )}
                      </Show>
                      <Button kind="text" onClick={() => setEditing(undefined)}>
                        Cancel
                      </Button>
                    </span>
                  </form>
                </Show>
                <Show when={props.canNote && editing()?.id !== n.note.id}>
                  <span class="note-acts">
                    <Button
                      kind="text"
                      data-edit
                      disabled={pending(n.note)}
                      onClick={() => {
                        setEditing({ id: n.note.id, words: n.note.words });
                        setAlsoLinked(true);
                        queueMicrotask(() => document.querySelector<HTMLElement>("textarea[data-edit-words]")?.focus());
                      }}
                    >
                      Edit
                    </Button>
                    <Button kind="text" class="resolve" data-resolve disabled={pending(n.note)} onClick={() => void resolve(n.note)}>
                      Resolve
                    </Button>
                  </span>
                </Show>
              </li>
            )}
          </For>
        </ol>
      </Show>
      <Show when={props.canNote && props.elsewhere.length}>
        <div class="elsewhere" data-elsewhere>
          <p class="label">On other variants</p>
          <ul>
            <For each={props.elsewhere}>
              {(from, k) => (
                <li data-from={from.note.id}>
                  <p class="words">
                    {from.note.words}
                    <span class="who">{from.where}</span>
                  </p>
                  <span class="act">
                    <Show when={from.place}>
                      <Button
                        kind="outline"
                        keyHint={k() === props.elsewhere.findIndex((o) => o.place) ? "A" : undefined}
                        data-copy-note
                        disabled={pending(from.note)}
                        title="The same words on the same place of this picture (a)"
                        onClick={() => void copy(from)}
                      >
                        Add here
                      </Button>
                    </Show>
                    <Button
                      kind="text"
                      data-use-words
                      disabled={pending(from.note)}
                      title="These words in a note on this picture; drag to mark where"
                      onClick={() => useWords(from)}
                    >
                      Use words
                    </Button>
                  </span>
                </li>
              )}
            </For>
          </ul>
        </div>
      </Show>
      <Show when={props.canNote && props.draft}>
        {(d) => (
          <form class="compose" data-compose onSubmit={(e) => void add(e)}>
            <label class="words-field">
              <span class="label">
                Note {props.notes.length + 1}
                {onSides(d())}
                <Show when={momentOf(d()) != null}> at {momentOf(d())!.toFixed(2)} s</Show>
              </span>
              <textarea
                data-words
                rows="3"
                ref={(el) => grows(el, words)}
                maxLength={2000}
                placeholder="What should change? Drag on the picture to point at it."
                value={words()}
                onInput={(e) => props.onWrite(props.shown.key, { ...props.words, draft: d(), words: e.currentTarget.value })}
                onKeyDown={(e) => {
                  // Esc leaves words where they are, and drops a note without any.
                  if (e.key === "Escape") words().trim() ? e.currentTarget.closest<HTMLElement>("[data-review]")?.focus({ preventScroll: true }) : props.onDrop();
                  else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void add(e);
                }}
              />
            </label>
            <Show when={props.words?.letGo}>
              <p class="hint" role="status" data-let-go>
                The picture changed, so this note is now on all of it. Drag to mark a spot again.
              </p>
            </Show>
            <div class="act">
              <Button kind="filled" type="submit" data-add-note disabled={!words().trim()}>
                Add note
              </Button>
              <Show when={both()}>
                <CheckBox data-both checked={!!d().both} onChange={(both) => props.onPlace({ ...d(), both })}>
                  Both sides
                </CheckBox>
              </Show>
              <Button kind="text" data-cancel-note onClick={() => props.onDrop()}>
                Cancel
              </Button>
            </div>
          </form>
        )}
      </Show>
      <Show when={props.held}>
        <p class="error" role="status" data-held>
          {props.notes.some((n) => n.note.id === editing()?.id) ? "Not saved yet. Save it or cancel it first." : "Not sent yet. Add the note or cancel it first."}
        </p>
      </Show>
      <Show when={error()}>
        <p class="error" role="alert">
          {error()}
        </p>
      </Show>
    </div>
  );
}
