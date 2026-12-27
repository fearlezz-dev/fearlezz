// One picture as a drawing under review: its before and after are revisions A and B, each a
// plate with its title strip, compared five ways (side by side, a cutting plane, tracing paper,
// a redline, a flip); a film shows both films on one clock with lanes of where they differ, and
// a text its diff. Changes are pencil boxes. Side by side, the notes on the picture show as
// numbered regions, and a person who may make notes drags on either picture to draw one. On a
// phone one plate shows: a tap flips A and B, a hold shows the redline, a swipe moves on.

import { type JSX, For, Match, Show, Switch, createContext, createEffect, createMemo, createResource, createSignal, onCleanup, splitProps, untrack, useContext } from "solid-js";
import { DiffLines } from "./DiffLines";
import { Icon } from "./icons";
import { Sketch } from "./draw/Sketch";
import { box } from "./draw/pencil";
import { ChangeMark } from "./parts/ChangeMark";
import { Mark } from "./parts/Mark";
import { Button, LinkButton } from "./parts/Button";
import { fileUrl } from "./grant";
import { type Draft, type Shown as Noted, meant, onSide, regionBetween } from "./notes";
import { type Box, type Shown, WORDS, filmAt, gaps, hundredths, isFilm, isText, lanes, marksAt, plainSummary, stepAt, stillMarks, timelineAt, timelineEnd, title, variesRun, variesWhere } from "./pictures";
import type { Comparison, Marks, Region, Section } from "./proof";
import { ready } from "./preload";
import { short } from "./short";
import { variesByItself } from "./varies";
import { FIT, type View, panned, stepped, transform, zoomedAt } from "./zoom";

/** The ways to compare: key and name. */
export const MODES = [
  ["side", "Side by side"],
  ["slider", "Slider"],
  ["onion", "See through"],
  ["diff", "Only changes"],
  ["blink", "Switch"],
] as const;

export type Mode = (typeof MODES)[number][0];

type Side = "before" | "after";

/** An earlier run's picture on the left side in place of the base: its file, what it is
 * called, whether it is the person's last look (drawn in the Look again colour), and what
 * comparing it with now in the page found, once it has (or why it could not). */
export type Against = {
  url: string;
  word: string;
  label: string;
  look: boolean;
  /** Who said it looks right and at which commit, when it is your look: `mara's look at
   * 2b7e91c`, said once, here, rather than again below the picture. */
  said?: string | undefined;
  /** What the check said happened in its film, which the timeline draws. */
  marks: Marks | null;
  comparison: Comparison | undefined;
  error: string | undefined;
};

/** What comparing an earlier run's picture with now came to, in a few words. */
export function pairSummary(c: Comparison, word: string, said?: string): string {
  const than = said ?? word.toLowerCase();
  switch (c.verdict) {
    case "same":
      return `Looks the same as ${than}.`;
    case "timing":
      return `The same pictures as ${than}, with other timing.`;
    case "changed":
      if (c.size_before[0] !== c.size_after[0] || c.size_before[1] !== c.size_after[1]) return `Another size than ${than}.`;
      if (c.still) return `Changed since ${than} in ${c.moments.length} ${c.moments.length === 1 ? "place" : "places"}.`;
      if (!c.moments.length) return `The steps it marked changed since ${than}.`;
      return `Changed since ${than} at ${c.moments.map((m) => `${m.after[0].toFixed(2)} s`).join(", ")}.`;
  }
}

/** What the stage needs to show notes and let a person draw one. */
export type Noting = {
  /** The open notes on the picture, numbered. */
  notes: Noted[];
  /** The picture shown: a note on a change draws its region only on the picture it was made
   * on, since the others show the change elsewhere. */
  picture?: string | undefined;
  /** The region being drawn, or drawn and waiting for words. */
  draft: Draft | undefined;
  /** Whether the person looking may make notes. */
  can: boolean;
  /** The one side notes show and are drawn on, when the other shows no picture of this run's
   * proof (an earlier run's). */
  only?: Side | undefined;
  /** A region was drawn (`done` once the pointer lifted), or the draft dropped. */
  onDraft: (draft: Draft | undefined, done: boolean) => void;
  /** On a phone, what a still answers that draws no note: a tap, a hold, a sideways swipe. */
  gestures?: Gestures | undefined;
};

export type Gestures = { onTap: () => void; onHold: () => void; onSwipe: (by: 1 | -1) => void };

/** How long a press without moving is held before it counts as a hold, in milliseconds. */
const HOLD = 450;

/** A pencil box drawn on a picture for a note: its number inside its corner, dashed when the
 * note is from an earlier run. */
function noteBox(seed: string, old: boolean) {
  return <Sketch pad={8} seed={seed} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 5, 1), width: 2, color: "currentColor", ...(old ? { dash: ".05 .035" } : {}) }] }]} />;
}

/** The notes on one side of a picture, and the layer a person draws a new one on. On a film
 * (`clock`), a click plays or pauses it, and a drag pauses it first, so its note marks the
 * frame it was drawn on. With `gestures` (a phone), a still answers a tap, a hold and a
 * sideways swipe, which never draws a note. */
function NoteLayer(props: { side: Side; noting: Noting; clock?: Clock | undefined }) {
  let layer: HTMLDivElement | undefined;
  let start: [number, number] | undefined;
  let from: [number, number] = [0, 0];
  let hold = 0;
  let held = false;
  // Whether the film played when the pointer went down: a click then leaves it paused.
  let played = false;
  const at = (e: PointerEvent): [number, number] => {
    const r = layer!.getBoundingClientRect();
    return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
  };
  // What a drag marked: a film's side has a time of its own, which the mark is at.
  const mark = (region: Region): Draft => ({ side: props.side, region, time: props.clock?.film(props.side) });
  const pct = (v: number) => `${v * 100}%`;
  const here = () => !props.noting.only || props.noting.only === props.side;
  const can = () => props.noting.can && here();
  const gestures = () => (props.clock ? undefined : props.noting.gestures);
  // A sideways move, far and flat, is a swipe on a phone and never a note.
  const sideways = (e: PointerEvent) => {
    const [dx, dy] = [e.clientX - from[0], e.clientY - from[1]];
    return !!gestures() && Math.abs(dx) > 24 && Math.abs(dx) > 3 * Math.abs(dy);
  };
  const regions = () => (here() ? props.noting.notes.filter((n) => onSide(n.note, props.side) && (props.noting.picture === undefined || n.note.picture === props.noting.picture)) : []);
  const draft = () => {
    const d = props.noting.draft;
    return d && here() && (d.side === props.side || d.both) ? d : undefined;
  };
  onCleanup(() => clearTimeout(hold));
  return (
    <div
      ref={layer}
      class={`notes-layer ${can() ? "can" : ""} ${props.clock ? "plays" : ""} ${gestures() ? "gestures" : ""}`}
      data-draw={props.side}
      onPointerDown={(e) => {
        if ((!can() && !props.clock && !gestures()) || e.button !== 0) return;
        e.preventDefault();
        layer!.setPointerCapture(e.pointerId);
        start = at(e);
        from = [e.clientX, e.clientY];
        played = !!props.clock?.playing();
        if (played) props.clock!.toggle();
        const g = gestures();
        held = false;
        if (g)
          hold = window.setTimeout(() => {
            held = true;
            start = undefined;
            g.onHold();
          }, HOLD);
      }}
      onPointerMove={(e) => {
        if (!start) return;
        if (Math.hypot(e.clientX - from[0], e.clientY - from[1]) > 8) clearTimeout(hold);
        if (!can()) return;
        if (sideways(e)) props.noting.onDraft(undefined, false);
        else props.noting.onDraft(mark(regionBetween(start, at(e))), false);
      }}
      onPointerUp={(e) => {
        clearTimeout(hold);
        if (!start || held) return;
        const region = regionBetween(start, at(e));
        start = undefined;
        const g = gestures();
        if (g && sideways(e) && Math.abs(e.clientX - from[0]) > layer!.getBoundingClientRect().width * 0.2) {
          if (can()) props.noting.onDraft(undefined, false);
          g.onSwipe(e.clientX < from[0] ? 1 : -1);
          return;
        }
        const drawn = can() && meant(region);
        if (can()) props.noting.onDraft(drawn ? mark(region) : undefined, drawn);
        // A click, not a drag: a paused film plays, a still on a phone flips.
        if (!drawn && props.clock && !played) props.clock.toggle();
        if (!drawn && g) g.onTap();
      }}
      onPointerCancel={() => {
        clearTimeout(hold);
        start = undefined;
        props.noting.onDraft(undefined, false);
      }}
    >
      <For each={regions()}>
        {(n) => (
          <div
            class={`region ${n.old ? "old" : ""}`}
            data-region
            data-note={n.note.id}
            data-n={n.n}
            data-old={String(n.old)}
            data-says={n.note.words}
            style={{ left: pct(n.note.region.x), top: pct(n.note.region.y), width: pct(n.note.region.w), height: pct(n.note.region.h) }}
          >
            {noteBox(n.note.id, n.old)}
            <i>{n.n}</i>
          </div>
        )}
      </For>
      <Show when={draft()}>
        {(d) => (
          <div
            class="region draft"
            data-region
            data-draft
            style={{ left: pct(d().region.x), top: pct(d().region.y), width: pct(d().region.w), height: pct(d().region.h) }}
          >
            {noteBox("draft", false)}
            <i>{props.noting.notes.length + 1}</i>
          </div>
        )}
      </Show>
    </div>
  );
}

/** How fast films play, against real time: slower to see a change happen, faster to get
 * through a long film. */
export const SPEEDS = [0.25, 0.5, 1, 2, 4] as const;

// One speed for every film of the page, so it holds while a person steps from film to film.
const [speed, setSpeed] = createSignal<number>(1);

/** The next speed slower (`by` -1) or faster (1), staying at the slowest and fastest. */
export function stepSpeed(by: -1 | 1) {
  const at = SPEEDS.indexOf(speed() as (typeof SPEEDS)[number]);
  setSpeed(SPEEDS[Math.max(0, Math.min(SPEEDS.length - 1, at + by))]!);
}

/** The films' one clock: where both are, whether they play, and the videos it moves. It runs on
 * the films' timeline, which the comparison aligned at their marks, and places each film at its
 * own time on it; a film with no footage there holds a frame. Its length grows to the longest
 * film it moves, for a film alone that no comparison measured. */
type Clock = {
  /** The moment of the timeline. */
  t: () => number;
  /** Where one film is now, in its own time. */
  film: (side: Side) => number;
  /** Whether one film has no footage now, long enough to show, and holds a frame. */
  held: (side: Side) => boolean;
  playing: () => boolean;
  total: () => number;
  /** Whether every film it moves can play through. */
  ready: () => boolean;
  add: (video: HTMLVideoElement, side: Side) => void;
  seek: (t: number) => void;
  toggle: () => void;
};

/** A clock for films at least `length` seconds long, on the films' `timeline` when the
 * comparison gave one, which plays once, on its own, as soon as every film it moves can play
 * through while `autoplay` holds, so both sides start together. */
function createClock(
  length: () => number,
  autoplay: () => boolean = () => false,
  timeline: () => Section[] | null | undefined = () => undefined,
): Clock {
  let starts = true;
  const [loaded, setLoaded] = createSignal(new Set<HTMLVideoElement>());
  const [longest, setLongest] = createSignal(0);
  const total = () => (timeline()?.length ? timelineEnd(timeline()) : Math.max(length(), longest(), 0.01));
  const [t, setT] = createSignal(0);
  const [playing, setPlaying] = createSignal(false);
  const videos = new Map<HTMLVideoElement, Side>();
  let frame = 0;
  // A film shorter than the clock rests on its last frame.
  const end = (v: HTMLVideoElement) => (Number.isFinite(v.duration) ? v.duration : total()) - 0.01;
  const own = (v: HTMLVideoElement, at: number) => filmAt(timeline(), videos.get(v) ?? "after", at);
  const place = (v: HTMLVideoElement, at: number) => {
    v.currentTime = Math.max(0, Math.min(own(v, at).t, end(v)));
  };
  const stop = () => {
    setPlaying(false);
    cancelAnimationFrame(frame);
    for (const v of videos.keys()) v.pause();
  };
  const seek = (at: number) => {
    stop();
    const clamped = Math.max(0, Math.min(total(), at));
    setT(clamped);
    for (const v of videos.keys()) place(v, clamped);
  };
  const play = () => {
    if (t() >= total() - 0.05) seek(0);
    setPlaying(true);
    // Where the clock was and when, at the speed it has played since: a new speed starts here.
    let from = t();
    let since = performance.now();
    let rate = speed();
    const tick = (now: number) => {
      if (speed() !== rate) {
        from += ((now - since) / 1000) * rate;
        since = now;
        rate = speed();
      }
      const at = from + ((now - since) / 1000) * rate;
      if (at >= total()) {
        setT(total());
        stop();
        return;
      }
      setT(at);
      for (const v of videos.keys()) {
        const f = own(v, at);
        if (!f.held && f.t < end(v)) {
          if (v.playbackRate !== rate) v.playbackRate = rate;
          if (v.paused) void v.play().catch(() => {});
          // Films drift apart as they play; one that falls behind the clock is put back.
          if (Math.abs(v.currentTime - f.t) > 0.15 * Math.max(1, rate)) v.currentTime = f.t;
        } else {
          // With no footage here it holds the frame its stretch starts or ends on.
          if (!v.paused) v.pause();
          if (Math.abs(v.currentTime - Math.min(f.t, end(v))) > 0.05) place(v, at);
        }
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
  };
  const [count, setCount] = createSignal(0);
  const ready = () => count() > 0 && loaded().size >= count();
  createEffect(() => {
    // Both start together only when each can play through now: one loaded before may since have
    // sought, or stalled, back to what it had loaded.
    if (starts && ready() && autoplay() && [...videos.keys()].every((v) => v.readyState >= HTMLMediaElement.HAVE_ENOUGH_DATA)) {
      starts = false;
      untrack(play);
    }
  });
  onCleanup(stop);
  return {
    t,
    film: (side) => filmAt(timeline(), side, t()).t,
    held: (side) => filmAt(timeline(), side, t()).shown,
    playing,
    total,
    ready,
    add: (video, side) => {
      videos.set(video, side);
      setCount(videos.size);
      video.addEventListener("loadedmetadata", () => {
        if (Number.isFinite(video.duration)) setLongest((was) => Math.max(was, video.duration));
        place(video, t());
      });
      // Each canplaythrough, also after a seek, sets a new set, so autoplay asks again.
      video.addEventListener("canplaythrough", () => setLoaded((was) => new Set(was).add(video)));
      onCleanup(() => {
        videos.delete(video);
        setCount(videos.size);
        setLoaded((was) => {
          const now = new Set(was);
          now.delete(video);
          return now;
        });
      });
    },
    seek,
    toggle: () => (playing() ? stop() : play()),
  };
}

/** What a picture shows so far: still loading, on the screen, or not to be loaded. */
export type Shows = "loading" | "shown" | "failed";

/** Tells the stage how far one piece of its picture is, for as long as that piece is there. */
const Piece = createContext<(piece: () => Shows) => void>(() => {});

/** What an image or video that loaded (or could not) from `got` shows, when it should show `src`. */
const showsOf = (got: { src: string; ok: boolean } | undefined, src: string): Shows => (!src || got?.src !== src ? "loading" : got.ok ? "shown" : "failed");

/** A still that keeps showing the picture before it until its own is fetched and decoded, so a
 * step never blanks the stage or changes its height twice; one fetched ahead swaps in at once. */
function Still(props: { src: string; side: Side; label: string }) {
  const [shown, setShown] = createSignal(props.src);
  createEffect(() => {
    const src = props.src;
    if (src === untrack(shown)) return;
    void ready(src).then(() => {
      if (props.src === src) setShown(src);
    });
  });
  const [got, setGot] = createSignal<{ src: string; ok: boolean }>();
  useContext(Piece)(() => showsOf(got(), props.src));
  return (
    <img
      src={shown()}
      alt={props.label}
      data-side={props.side}
      draggable={false}
      decoding="async"
      onLoad={() => setGot({ src: shown(), ok: true })}
      onError={() => setGot({ src: shown(), ok: false })}
    />
  );
}

/** One side of a picture: an image, or a video its clock moves, dimmed and named while it has
 * no footage on the timeline. */
function Media(props: { src: string; side: Side; clock: Clock | undefined; label: string }) {
  const [got, setGot] = createSignal<{ src: string; ok: boolean }>();
  const piece = useContext(Piece);
  if (props.clock) piece(() => showsOf(got(), props.src));
  return (
    <Show when={props.clock} fallback={<Still src={props.src} side={props.side} label={props.label} />}>
      {(clock) => (
        <>
          <video
            ref={(v) => clock().add(v, props.side)}
            src={props.src}
            data-side={props.side}
            data-held={clock().held(props.side) ? "" : undefined}
            aria-label={props.label}
            muted
            playsinline
            preload="auto"
            onLoadedData={() => setGot({ src: props.src, ok: true })}
            onError={() => setGot({ src: props.src, ok: false })}
          />
          <Show when={clock().held(props.side)}>
            <span class="no-footage" data-no-footage={props.side}>
              <span>No footage</span>
            </span>
          </Show>
        </>
      )}
    </Show>
  );
}

/** Where the two differ, as pencil boxes on a frame as large as the picture shows; `filled`
 * lays pen over each, as a redline does. */
function Marks(props: { boxes: Box[]; size: [number, number] | undefined; filled?: boolean }) {
  return (
    <Show when={props.size}>
      {(size) => (
        <div class="marks" aria-hidden="true">
          <For each={props.boxes}>
            {(b, k) => (
              <ChangeMark
                seed={`change ${k()}`}
                filled={props.filled}
                region={{ x: b[0] / size()[0], y: b[1] / size()[1], w: (b[2] - b[0]) / size()[0], h: (b[3] - b[1]) / size()[1] }}
              />
            )}
          </For>
        </div>
      )}
    </Show>
  );
}

/** The zoom every frame of the stage shares, so both sides always show the same place. */
type Zooming = { view: () => View; onView: (view: View) => void; panning: () => boolean };
const Zoom = createContext<Zooming>({ view: () => FIT, onView: () => {}, panning: () => false });

/** Zooms with a pinch (a wheel with Control or Command held) around the pointer, and moves a
 * zoomed picture with the wheel, or by dragging with Space held, the middle button, or anywhere
 * a drag means nothing else. */
function zoomable(frame: HTMLDivElement, zoom: Zooming) {
  const at = (e: { clientX: number; clientY: number }): [number, number] => {
    const r = frame.getBoundingClientRect();
    return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height];
  };
  frame.addEventListener(
    "wheel",
    (e) => {
      const view = zoom.view();
      if (e.ctrlKey || e.metaKey) zoom.onView(zoomedAt(view, Math.exp(-e.deltaY * 0.005), at(e)));
      else if (view.s > 1) {
        const r = frame.getBoundingClientRect();
        zoom.onView(panned(view, [-e.deltaX / r.width, -e.deltaY / r.height]));
      } else return;
      e.preventDefault();
    },
    { passive: false },
  );
  let from: [number, number] | undefined;
  frame.addEventListener(
    "pointerdown",
    (e) => {
      const claimed = (e.target as Element).closest(".notes-layer.can, .slide");
      if (zoom.view().s <= 1 || !(zoom.panning() || e.button === 1 || (e.button === 0 && !claimed))) return;
      e.stopPropagation();
      e.preventDefault();
      frame.setPointerCapture(e.pointerId);
      from = at(e);
    },
    true,
  );
  frame.addEventListener("pointermove", (e) => {
    if (!from) return;
    const now = at(e);
    zoom.onView(panned(zoom.view(), [now[0] - from[0], now[1] - from[1]]));
    from = now;
  });
  const end = () => (from = undefined);
  frame.addEventListener("pointerup", end);
  frame.addEventListener("pointercancel", end);
}

/** A frame as large as its picture shows, so outlines sit on the picture and not on its mat.
 * What it holds zooms with the stage's one view. */
function Frame(
  props: { size: [number, number] | undefined; class?: string; ref?: (el: HTMLDivElement) => void; children: JSX.Element } & Omit<
    JSX.HTMLAttributes<HTMLDivElement>,
    "class" | "style" | "children" | "ref"
  >,
) {
  const [own, rest] = splitProps(props, ["size", "class", "children", "ref"]);
  const zoom = useContext(Zoom);
  // The size its picture turned out to have, when no comparison said: without it the frame
  // would be wider than a picture its height limit letterboxes, and notes, kept as fractions of
  // the frame, would land elsewhere at another window height.
  // It belongs to the file it was learned from: another picture in the same frame is unsized
  // until it loads, never shaped like the one before it.
  const [learned, setLearned] = createSignal<{ src: string; size: [number, number] }>();
  const learn = (e: Event) => {
    const media = e.target;
    const size: [number, number] | undefined =
      media instanceof HTMLImageElement
        ? [media.naturalWidth, media.naturalHeight]
        : media instanceof HTMLVideoElement
        ? [media.videoWidth, media.videoHeight]
        : undefined;
    if (size && size[0] > 0 && size[1] > 0) setLearned({ src: (media as HTMLImageElement | HTMLVideoElement).src, size });
  };
  const forget = (el: HTMLElement) => {
    const was = learned();
    const now = [...el.querySelectorAll<HTMLImageElement | HTMLVideoElement>("img, video")].map((m) => m.src);
    if (was && !now.includes(was.src)) setLearned(undefined);
  };
  const style = () => {
    const size = own.size ?? learned()?.size;
    return size ? { "--ratio": `${size[0]} / ${size[1]}`, "--w": `${size[0]}`, "--h": `${size[1]}` } : {};
  };
  return (
    <div
      {...rest}
      ref={(el) => {
        zoomable(el, zoom);
        el.addEventListener("load", learn, true);
        el.addEventListener("loadedmetadata", learn, true);
        const swapped = new MutationObserver(() => forget(el));
        swapped.observe(el, { subtree: true, childList: true, attributeFilter: ["src"] });
        onCleanup(() => swapped.disconnect());
        own.ref?.(el);
      }}
      class={`frame ${own.size ?? learned() ? "sized" : ""} ${zoom.view().s > 1 ? "zoomed" : ""} ${own.class ?? ""}`}
      style={style()}
    >
      <div
        class={`zoom-layer ${zoom.view().s >= 3 ? "sharp" : ""}`}
        data-zoom-layer
        style={{ transform: transform(zoom.view()), "--z": `${zoom.view().s}` }}
      >
        {own.children}
      </div>
    </div>
  );
}

/** A plate's title strip: the revision's letter and what it is, and on the right what the
 * plate says about itself. */
function Strip(props: { rev?: "A" | "B"; side?: Side; word?: string; label?: string; children?: JSX.Element; right?: JSX.Element; onFlip?: (() => void) | undefined }) {
  return (
    <figcaption class="plate-strip" data-flips={props.onFlip ? "" : undefined} onClick={() => props.onFlip?.()}>
      <span class="plate-name">
        <Show when={props.rev}>
          <span class="rev">
            REV <b data-rev>{props.rev}</b>
          </span>
        </Show>
        <Show when={props.side}>
          <span data-caption={props.side} title={props.label}>
            {props.word}
          </span>
        </Show>
        {props.children}
      </span>
      <Show when={props.right}>
        <span class="plate-right">{props.right}</span>
      </Show>
    </figcaption>
  );
}

/** The ways to compare a before with its after, each a different stage. */
function Compare(props: {
  mode: Mode;
  before: string;
  after: string;
  size: [number, number] | undefined;
  boxes: Box[];
  clock: Clock | undefined;
  beforeLabel: string;
  afterLabel: string;
  beforeWord: string;
  afterWord: string;
  noting: Noting;
}) {
  const media = (side: Side) => (
    <Media
      src={side === "before" ? props.before : props.after}
      side={side}
      clock={props.clock}
      label={side === "before" ? props.beforeLabel : props.afterLabel}
    />
  );
  const marks = () => <Marks boxes={props.boxes} size={props.size} />;
  return (
    <Switch>
      <Match when={props.mode === "side"}>
        <div class="layers side">
          <figure class="plate" data-plate="before">
            <Strip rev="A" side="before" word={props.beforeWord} label={props.beforeLabel} onFlip={props.noting.gestures?.onTap} />
            <Frame size={props.size}>
              {media("before")}
              {marks()}
              <NoteLayer side="before" noting={props.noting} clock={props.clock} />
            </Frame>
          </figure>
          <figure class="plate" data-plate="after">
            <Strip rev="B" side="after" word={props.afterWord} label={props.afterLabel} onFlip={props.noting.gestures?.onTap} />
            <Frame size={props.size}>
              {media("after")}
              {marks()}
              <NoteLayer side="after" noting={props.noting} clock={props.clock} />
            </Frame>
          </figure>
        </div>
      </Match>
      <Match when={props.mode === "slider"}>
        <Slider {...props} media={media} marks={marks} />
      </Match>
      <Match when={props.mode === "onion"}>
        <Onion {...props} media={media} marks={marks} />
      </Match>
      <Match when={props.mode === "diff"}>
        <figure class="layers one plate">
          <Strip right={`${props.boxes.length} ${props.boxes.length === 1 ? "change" : "changes"}`}>
            <span class="rev">ONLY CHANGES</span>
            <span>
              <b>A</b> to <b>B</b>
            </span>
          </Strip>
          <Frame size={props.size} class="redline" data-redline>
            <div class="faded">{media("after")}</div>
            <Marks boxes={props.boxes} size={props.size} filled />
          </Frame>
          <p class="legend">
            <span>
              <b aria-hidden="true">■</b> changed in B
            </span>
            <span>faded: the same in both</span>
          </p>
        </figure>
      </Match>
      <Match when={props.mode === "blink"}>
        <Blink {...props} media={media} marks={marks} />
      </Match>
    </Switch>
  );
}

type Layered = {
  size: [number, number] | undefined;
  beforeLabel: string;
  afterLabel: string;
  beforeWord: string;
  afterWord: string;
  media: (side: Side) => JSX.Element;
  marks: () => JSX.Element;
};

/** An arrow at an end of the cutting plane, pointing at the side that shows revision A. */
const cutArrow = (end: "top" | "bottom") => (
  <svg data-cut-arrow class={`cut-arrow ${end}`} viewBox="-12 0 32 14" aria-hidden="true">
    <path d="M18 7H2M2 7l6-4M2 7l6 4" />
    <text x="-11" y="11.5">
      A
    </text>
  </svg>
);

/** A cutting plane through both revisions: A left of the section line, B right of it. */
function Slider(props: Layered) {
  const [at, setAt] = createSignal(50);
  const [glide, setGlide] = createSignal(false);
  let frame: HTMLDivElement | undefined;
  let dragging = false;
  const put = (v: number, smooth: boolean) => {
    setGlide(smooth);
    setAt(Math.max(0, Math.min(100, v)));
  };
  const fromPointer = (e: PointerEvent) => {
    // The layer the picture zooms on, so the line lands under the pointer at any zoom.
    const r = (frame!.querySelector("[data-zoom-layer]") ?? frame!).getBoundingClientRect();
    return ((e.clientX - r.left) / r.width) * 100;
  };
  return (
    <figure class="layers one plate">
      <Strip right={<kbd>← →</kbd>}>
        <span class="rev">
          REV <b>A</b>
        </span>
        <span data-caption="before" title={props.beforeLabel}>
          {props.beforeWord}
        </span>
        <span class="cut-words">← slide →</span>
        <span class="rev">
          REV <b>B</b>
        </span>
        <span data-caption="after" title={props.afterLabel}>
          {props.afterWord}
        </span>
      </Strip>
      <Frame
        size={props.size}
        class={`slide ${glide() ? "glide" : ""}`}
        ref={(el) => (frame = el)}
        onPointerDown={(e) => {
          dragging = true;
          frame!.setPointerCapture(e.pointerId);
          put(fromPointer(e), true);
        }}
        onPointerMove={(e) => dragging && put(fromPointer(e), false)}
        onPointerUp={() => (dragging = false)}
        onPointerCancel={() => (dragging = false)}
      >
        {props.media("before")}
        <div class="over" style={{ "clip-path": `inset(0 0 0 ${at()}%)` }}>
          {props.media("after")}
        </div>
        {props.marks()}
        <div
          class="handle"
          data-cut
          style={{ left: `${at()}%` }}
          role="slider"
          tabindex="0"
          aria-label="Where revision A ends"
          aria-valuemin="0"
          aria-valuemax="100"
          aria-valuenow={Math.round(at())}
          onKeyDown={(e) => {
            const step = e.shiftKey ? 10 : 2;
            if (e.key === "ArrowLeft") put(at() - step, true);
            else if (e.key === "ArrowRight") put(at() + step, true);
            else return;
            e.preventDefault();
          }}
        >
          {cutArrow("top")}
          {cutArrow("bottom")}
        </div>
      </Frame>
    </figure>
  );
}

/** A scale bar with a chalk pointer, from A (0) to B (100): how much of B shows. */
function Scale(props: { value: number; onChange: (v: number) => void }) {
  let bar!: HTMLDivElement;
  const clamp = (v: number) => Math.round(Math.max(0, Math.min(100, v)));
  const from = (e: PointerEvent) => {
    const r = bar.getBoundingClientRect();
    return clamp(((e.clientX - r.left) / r.width) * 100);
  };
  return (
    <div class="scale-row">
      <span aria-hidden="true">A</span>
      <div
        ref={bar}
        class="scale"
        data-scale
        role="slider"
        tabindex="0"
        aria-label="How much of revision B shows"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={props.value}
        onPointerDown={(e) => {
          bar.setPointerCapture(e.pointerId);
          props.onChange(from(e));
        }}
        onPointerMove={(e) => e.buttons && props.onChange(from(e))}
        onKeyDown={(e) => {
          const step = e.shiftKey ? 25 : 5;
          const to =
            e.key === "ArrowRight" || e.key === "ArrowUp"
              ? props.value + step
              : e.key === "ArrowLeft" || e.key === "ArrowDown"
                ? props.value - step
                : e.key === "Home"
                  ? 0
                  : e.key === "End"
                    ? 100
                    : undefined;
          if (to === undefined) return;
          e.preventDefault();
          props.onChange(clamp(to));
        }}
      >
        <For each={Array.from({ length: 21 }, (_, i) => i)}>{(i) => <i class={i % 5 === 0 ? "long" : ""} style={{ left: `${i * 5}%` }} />}</For>
        <span class="pointer" style={{ left: `${props.value}%` }} />
      </div>
      <span aria-hidden="true">B</span>
    </div>
  );
}

/** Revision B on tracing paper over A, the scale bar setting how much of B shows. */
function Onion(props: Layered) {
  const [show, setShow] = createSignal(50);
  return (
    <figure class="layers one plate">
      <Strip right={<span class="num">{show()}%</span>}>
        <span class="rev">
          REV <b>B</b>
        </span>
        <span data-caption="after" title={props.afterLabel}>
          {props.afterWord}
        </span>
        <span class="cut-words">see through to</span>
        <span class="rev">
          <b>A</b>
        </span>
        <span data-caption="before" title={props.beforeLabel}>
          {props.beforeWord}
        </span>
      </Strip>
      <Frame size={props.size} class="tracing">
        {props.media("before")}
        <div class="over vellum" style={{ opacity: show() / 100 }}>
          {props.media("after")}
        </div>
        {props.marks()}
      </Frame>
      <Scale value={show()} onChange={setShow} />
    </figure>
  );
}

/** A and B flipped in turn, held while the pointer rests on them. */
function Blink(props: Layered) {
  const [before, setBefore] = createSignal(false);
  const [held, setHeld] = createSignal(false);
  const timer = setInterval(() => held() || setBefore((b) => !b), 650);
  onCleanup(() => clearInterval(timer));
  return (
    <figure class="layers one plate">
      <Strip
        rev={before() ? "A" : "B"}
        side={before() ? "before" : "after"}
        word={before() ? props.beforeWord : props.afterWord}
        label={before() ? props.beforeLabel : props.afterLabel}
        right="hold the pointer on it to stop"
      />
      <Frame
        size={props.size}
        class={`blink ${before() ? "show-before" : ""}`}
        onPointerEnter={() => setHeld(true)}
        onPointerLeave={() => setHeld(false)}
      >
        {props.media("before")}
        <div class="over">{props.media("after")}</div>
        {props.marks()}
      </Frame>
    </figure>
  );
}

/** Both films' lanes on one clock: grey where the pictures match, the change colour where
 * they differ, a playhead, and a jump to each moment they differ. Each lane draws what its
 * check said happened in it: a tick for each shown mark, a band for each span, hatched where
 * its timing is free; the clock names the step the playhead is in. A film alone (no `film`
 * comparison) has its one lane, on its `side`. */
function Timeline(props: {
  film?: Comparison | undefined;
  pair?: boolean;
  side?: Side;
  clock: Clock;
  words?: [string, string];
  marks: { before: Marks | null; after: Marks | null };
}) {
  const total = () => props.clock.total();
  const words = () => props.words ?? ["Before", "After"];
  // The film the clock reads out: the after of a pair, where a note's moment is kept.
  const read = (): Side => (props.film || props.pair ? "after" : (props.side ?? "after"));
  let lane: HTMLDivElement | undefined;
  const at = (e: PointerEvent) => {
    const r = lane!.getBoundingClientRect();
    props.clock.seek(((e.clientX - r.left) / r.width) * total());
  };
  const pct = (s: number) => `${(s / total()) * 100}%`;
  const sides = (): (readonly [Side, string, number])[] =>
    props.film
      ? [
          ["before", words()[0], props.film.total_before],
          ["after", words()[1], props.film.total_after],
        ]
      : props.pair
        ? [
            ["before", words()[0], 0],
            ["after", words()[1], 0],
          ]
        : [[props.side ?? "after", props.side === "before" ? words()[0] : words()[1], 0]];
  // Each film's own times placed on the films' timeline, so their marks line up.
  const on = (side: Side, t: number) => timelineAt(props.film?.timeline, side, t);
  const segments = (side: Side, end: number) =>
    props.film
      ? lanes(props.film.pairs, side, end).map((s) => ({ ...s, start: on(side, s.start), stop: on(side, s.stop) }))
      : [{ start: 0, stop: Number.POSITIVE_INFINITY, differs: false }];
  // Each lane as drawn, kept while what it draws is the same: a live event that redraws the run,
  // or a film whose length becomes known, never draws the lanes again, which would play their
  // growing in again.
  const drawn = createMemo(
    () =>
      sides().map(([side, label, end]) => {
        const marks = props.marks[side];
        return {
          side,
          label,
          segments: segments(side, end),
          ticks: (marks?.marks ?? []).filter((m) => !m.hidden).map((m) => ({ ...m, at: on(side, m.at) })),
          spans: (marks?.spans ?? []).map((s) => ({ ...s, start: on(side, s.start), end: on(side, s.end) })),
          gaps: gaps(props.film?.timeline, side),
        };
      }),
    undefined,
    { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) },
  );
  return (
    <div class="film">
      <div class="clock">
        <Button kind="outline" class="play" data-play title="Play or pause (Space)" onClick={() => props.clock.toggle()}>
          {props.clock.playing() ? "Pause" : props.film || props.pair ? "Play both" : "Play"}
        </Button>
        <span class="t" data-clock>
          {hundredths(props.clock.film(read())).toFixed(2)} s
        </span>
        <Show when={stepAt(props.marks[read()], props.clock.film(read()))}>
          {(step) => (
            <span class="step" data-step>
              {step()}
            </span>
          )}
        </Show>
        <div class="speeds" role="group" aria-label="Speed">
          <For each={SPEEDS}>
            {(x) => (
              <Button kind="text" data-speed={x} aria-pressed={speed() === x} title={`Play at ${x}× (< and > step it)`} onClick={() => setSpeed(x)}>
                {`${x}×`}
              </Button>
            )}
          </For>
        </div>
        <div class="moments">
          <For each={props.film?.moments ?? []}>
            {(m) => (
              <Button kind="text" class="jump" data-seek={m.after[0]} onClick={() => props.clock.seek(on("after", m.after[0]))}>
                {m.after[0].toFixed(2)} s
              </Button>
            )}
          </For>
        </div>
      </div>
      <div
        class="timeline"
        data-measured={props.film ? "" : undefined}
        ref={lane}
        role="slider"
        tabindex="0"
        aria-label={props.film ? "Time in both films" : "Time in the film"}
        aria-valuemin="0"
        aria-valuemax={total().toFixed(2)}
        aria-valuenow={hundredths(props.clock.t()).toFixed(2)}
        onPointerDown={(e) => {
          lane!.setPointerCapture(e.pointerId);
          at(e);
        }}
        onPointerMove={(e) => e.buttons && at(e)}
        onKeyDown={(e) => {
          const step = e.shiftKey ? 1 : 0.1;
          if (e.key === "ArrowRight") props.clock.seek(props.clock.t() + step);
          else if (e.key === "ArrowLeft") props.clock.seek(props.clock.t() - step);
          else return;
          e.preventDefault();
        }}
      >
        <For each={drawn()}>
          {({ side, label, segments, ticks, spans, gaps }) => (
            <div class="lane" data-lane={side}>
              <For each={segments}>
                {(s) => (
                  <i
                    data-differs={String(s.differs)}
                    style={{ left: pct(s.start), width: Number.isFinite(s.stop) ? pct(Math.max(0, s.stop - s.start)) : "100%" }}
                  />
                )}
              </For>
              <For each={spans}>
                {(s) => (
                  <span
                    class="span"
                    data-span={s.name}
                    data-timing={s.timing}
                    title={s.timing === "free" ? `${s.name}: neither its look nor its timing is judged, only where it ends` : `${s.name}: its timing must stay the same`}
                    style={{ left: pct(s.start), width: pct(Math.max(0, s.end - s.start)) }}
                  />
                )}
              </For>
              <For each={gaps}>
                {(g) => <span class="gap" data-gap title="No footage: this film holds a frame until its next mark" style={{ left: pct(g.start), width: pct(g.stop - g.start) }} />}
              </For>
              <For each={ticks}>{(m) => <span class="tick" data-mark={m.name} title={m.name} style={{ left: pct(m.at) }} />}</For>
              <em>{label}</em>
            </div>
          )}
        </For>
        <div class="playhead" style={{ left: pct(props.clock.t()) }} />
      </div>
    </div>
  );
}

/** A text of a look from a CLI that did not write its diff into the bundle: its before and
 * after read from the files origin, line by line. */
function TextDiff(props: { before: string; after: string }) {
  const read = async (url: string) => {
    if (!url) return "";
    const answer = await fetch(url);
    if (!answer.ok) throw new Error(`the files origin answered ${answer.status}`);
    return answer.text();
  };
  const [texts] = createResource(
    () => [props.before, props.after] as const,
    ([before, after]) => Promise.all([read(before), read(after)]),
  );
  useContext(Piece)(() => (texts.loading || !(props.before || props.after) ? "loading" : texts.error ? "failed" : "shown"));
  return (
    <Show when={!texts.error} fallback={<p class="missing">The text could not be read.</p>}>
      <Show when={texts()} fallback={<p class="missing">Reading the text.</p>}>
        {(t) => <DiffLines was={t()[0]} now={t()[1]} context={3} />}
      </Show>
    </Show>
  );
}

/** The picture on the stage: what it is, how to compare it, and the comparison itself. */
export function Stage(props: {
  shown: Shown;
  files: string;
  head: string;
  /** The repository as `owner/name`. */
  repository: string;
  mode: Mode;
  onMode: (mode: Mode) => void;
  checks: number;
  noting: Noting;
  /** Where a film's clock is, as it moves: the moment a note on the film marks. */
  onTime: (t: number | undefined) => void;
  /** How far the picture is: `shown` once every piece of it was drawn on the screen. */
  onShows: (shows: Shows) => void;
  /** How far the pictures are zoomed and where, shared by both sides and kept across pictures. */
  view: View;
  onView: (view: View) => void;
  /** Whether Space is held, so a drag moves a zoomed picture instead of drawing a note. */
  panning: boolean;
  /** Whether the picture is grown as big as the window allows, the sidebar gone. */
  full: boolean;
  onFull: () => void;
  /** What the left side shows in place of the base: an earlier run's picture, compared here. */
  against?: Against | undefined;
  /** The strip of runs to compare with, shown above the picture. */
  strip?: JSX.Element;
  /** Which sheet of the review this is, such as `1 of 12`, for the title block. */
  sheet?: string | undefined;
  /** On a phone, which revision the one plate shows side by side: A when flipped. */
  flipped?: boolean;
}) {
  const picture = () => props.shown.picture;
  const url = (path: string | null) => (path && props.files ? fileUrl(props.files, path) : "");
  const film = () => isFilm(picture());
  const text = () => isText(picture());
  // An earlier run's picture is compared in the page; until it is, there is no comparison.
  const comparison = () => (props.against ? (props.against.comparison ?? null) : picture().comparison);
  /** Whether the page still compares the picture with an earlier run. */
  const comparing = () => !!props.against && !props.against.comparison && !props.against.error;
  const size = createMemo((): [number, number] | undefined => {
    const c = comparison();
    if (!c) return undefined;
    const [w, h] = c.size_after;
    return w > 0 && h > 0 ? [w, h] : undefined;
  });
  const both = () => (props.against != null || picture().before != null) && picture().after != null;
  const base = () => short(props.shown.look.base_commit);
  const beforeLabel = () => props.against?.label ?? `Before, ${base()}`;
  const afterLabel = () => `${props.against ? "Now" : "After"}, ${short(props.head)}`;
  const beforeWord = () => props.against?.word ?? "Before";
  const afterWord = () => (props.against ? "Now" : "After");
  const beforeUrl = () => (props.against ? props.against.url : url(picture().before));
  const [pieces, setPieces] = createSignal<(() => Shows)[]>([]);
  const piece = (p: () => Shows) => {
    setPieces((was) => [...was, p]);
    onCleanup(() => setPieces((was) => was.filter((q) => q !== p)));
  };
  // A film or image names its picture once its first frame is in; a frame later it is drawn. A
  // text whose diff came with the proof has nothing to load.
  const loaded = createMemo((): Shows => {
    if (text() && picture().diff) return "shown";
    if (!picture().before && !picture().after) return "failed";
    const all = pieces().map((p) => p());
    return !all.length || all.includes("loading") ? "loading" : all.includes("failed") ? "failed" : "shown";
  });
  createEffect(() => {
    const now = loaded();
    let frame = 0;
    if (now === "shown") frame = requestAnimationFrame(() => (frame = requestAnimationFrame(() => props.onShows(now))));
    else props.onShows(now);
    onCleanup(() => cancelAnimationFrame(frame));
  });
  onCleanup(() => props.onShows("loading"));
  return (
    <article
      class="stage"
      data-stage
      data-key={props.shown.key}
      data-mode={props.mode}
      data-change={picture().change}
      data-flaky={String(!!picture().flaky)}
      aria-label={title(props.shown.parts)}
      data-panning={props.panning && props.view.s > 1 ? "" : undefined}
      data-against={props.against ? (props.against.look ? "look" : "run") : undefined}
      data-flipped={props.flipped ? "" : undefined}
    >
      <Piece.Provider value={piece}>
      <Zoom.Provider value={{ view: () => props.view, onView: (v) => props.onView(v), panning: () => props.panning }}>
      {/* What it is compared with and what that came to share a line where both fit, the words
          beside the strip; where not, the words go below it. */}
      <Show when={props.strip || props.against}>
        <div class="against">
          <Show when={props.against}>
            {(a) => (
              <p
                class="pair-says"
                data-pair-says={a().error ? "error" : a().comparison ? a().comparison!.verdict : "comparing"}
                aria-live="polite"
                aria-busy={!a().error && !a().comparison}
              >
                <Show when={!a().error} fallback={<>Could not compare here: {a().error}</>}>
                  <Show when={a().comparison} fallback={<>Comparing with {a().word.toLowerCase()}…</>}>
                    {(c) => <>{pairSummary(c(), a().word, a().said)}</>}
                  </Show>
                </Show>
              </p>
            )}
          </Show>
          {props.strip}
        </div>
      </Show>
      <Show when={picture().flaky}>
        <p class="flaky-note" data-flaky-note title="This picture changes from run to run, so it is shown but never waits for you">
          Flaky, never waits for you
        </p>
      </Show>
      <Show when={!picture().flaky && variesByItself(picture()) && picture().varies}>
        {(varies) => (
          <p class="flaky-note" data-varies-note title="The base commit, filmed another time, looked the same as this. Its agent is told to make it hold still">
            Varies by itself, never waits for you. Without this change it already differs from run to run: {variesWhere(varies().moments)}.
            <Show when={variesRun(varies(), props.repository)}>
              {(run) => (
                <>
                  {" "}
                  <LinkButton kind="text" href={run()} rel="noreferrer" data-varies-run title="Open the base branch's run that filmed it">
                    Open that run
                  </LinkButton>
                </>
              )}
            </Show>
          </p>
        )}
      </Show>
      <div class="plates">
      <Show when={!text()}>
        <button
          type="button"
          class="full-screen"
          data-full-screen
          aria-pressed={props.full}
          aria-label={props.full ? "Shrink the picture" : "Grow the picture"}
          title={props.full ? "Shrink the picture (f)" : "Grow the picture as big as the window allows (f)"}
          onClick={() => props.onFull()}
        >
          <Icon name={props.full ? "shrink" : "expand"} />
        </button>
      </Show>
      <Show
        when={!text()}
        fallback={
          <Show when={picture().diff} fallback={<TextDiff before={url(picture().before)} after={url(picture().after)} />}>
            {(lines) => <DiffLines lines={lines()} />}
          </Show>
        }
      >
      <Show
        when={both()}
        fallback={
          <figure class="layers one plate">
            <Strip
              rev={picture().after ? "B" : "A"}
              side={picture().after ? "after" : "before"}
              word={picture().after ? "After" : "Before"}
              label={picture().after ? afterLabel() : beforeLabel()}
              right={picture().after ? "no revision A" : "no revision B"}
            />
            <Show when={picture().after ?? picture().before} fallback={<p class="missing">Neither side could be read.</p>}>
              {(path) => {
                const side = () => (picture().after ? "after" : "before");
                const label = () => (picture().after ? afterLabel() : beforeLabel());
                return (
                  <Show
                    when={film() && path()}
                    keyed
                    fallback={
                      <Frame size={size()}>
                        <Media src={url(path())} side={side()} clock={undefined} label={label()} />
                        <NoteLayer side={side()} noting={props.noting} />
                      </Frame>
                    }
                  >
                    {(alone) => {
                      // In full screen, a film stepped to plays at once.
                      const full = untrack(() => props.full);
                      const clock = createClock(() => 0.01, () => full);
                      createEffect(() => props.onTime(clock.film(side())));
                      onCleanup(() => props.onTime(undefined));
                      return (
                        <>
                          <Frame size={size()}>
                            <Media src={url(alone)} side={side()} clock={clock} label={label()} />
                            <NoteLayer side={side()} noting={props.noting} clock={clock} />
                          </Frame>
                          <Timeline side={side()} clock={clock} marks={{ before: picture().before_marks ?? null, after: picture().marks ?? null }} />
                        </>
                      );
                    }}
                  </Show>
                );
              }}
            </Show>
          </figure>
        }
      >
        <Show
          when={film()}
          fallback={
            <Compare
              mode={props.mode}
              before={beforeUrl()}
              after={url(picture().after)}
              size={size()}
              boxes={comparison() ? stillMarks(comparison()!) : []}
              clock={undefined}
              beforeLabel={beforeLabel()}
              afterLabel={afterLabel()}
              beforeWord={beforeWord()}
              afterWord={afterWord()}
              noting={props.noting}
            />
          }
        >
          {/* Both films on one clock, made once per pair, so the comparison arriving only adds
              lanes and outlines. Until both films can play through and are compared they show
              dimmed at their first frame, with what the page is doing. */}
          <Show when={`${beforeUrl()}\n${url(picture().after)}`} keyed>
            {(_) => {
              const measured = () => comparison() ?? undefined;
              const full = untrack(() => props.full);
              const clock = createClock(
                () => {
                  const m = measured();
                  return m ? Math.max(m.total_before, m.total_after) : 0;
                },
                () => full && !comparing(),
                () => measured()?.timeline,
              );
              const sameSize = () => {
                const m = measured();
                return !!m && m.size_before[0] === m.size_after[0] && m.size_before[1] === m.size_after[1];
              };
              const busy = () => (!clock.ready() ? "Loading both films…" : comparing() ? `Comparing with ${props.against!.word.toLowerCase()}…` : undefined);
              createEffect(() => props.onTime(clock.film("after")));
              onCleanup(() => props.onTime(undefined));
              // Outlines belong to the states both films show now; where one has no footage
              // there is nothing to compare.
              const boxes = () =>
                sameSize() && !clock.held("before") && !clock.held("after") ? marksAt(measured()!, clock.film("after")) : [];
              return (
                <>
                  <div class="busy-wrap" data-busy={busy() ? "" : undefined} aria-busy={!!busy()}>
                    <Compare
                      mode={props.mode}
                      before={beforeUrl()}
                      after={url(picture().after)}
                      size={size()}
                      boxes={boxes()}
                      clock={clock}
                      beforeLabel={beforeLabel()}
                      afterLabel={afterLabel()}
                      beforeWord={beforeWord()}
                      afterWord={afterWord()}
                      noting={props.noting}
                    />
                    <Show when={busy()}>
                      {(says) => (
                        <p class="busy-says" data-busy-says role="status">
                          <i aria-hidden="true" />
                          {says()}
                        </p>
                      )}
                    </Show>
                  </div>
                  <Timeline
                    film={measured()}
                    pair
                    side="after"
                    clock={clock}
                    words={[beforeWord(), afterWord()]}
                    marks={{ before: props.against ? props.against.marks : (picture().before_marks ?? null), after: picture().marks ?? null }}
                  />
                </>
              );
            }}
          </Show>
        </Show>
      </Show>
      </Show>
      </div>
      <TitleBlock shown={props.shown} checks={props.checks} sheet={props.sheet} text={text()} view={props.view} onView={props.onView} />
      </Zoom.Provider>
      </Piece.Provider>
    </article>
  );
}

/** Under the drawing, its title block: what it shows, how it changed, its view and theme,
 * which sheet of the review, and the scale it is drawn at. */
function TitleBlock(props: { shown: Shown; checks: number; sheet: string | undefined; text: boolean; view: View; onView: (view: View) => void }) {
  const picture = () => props.shown.picture;
  const word = () => (isFilm(picture()) ? `${WORDS[picture().change]} film` : WORDS[picture().change]);
  const what = () => [props.shown.parts.screen, props.shown.parts.state].filter(Boolean).join(" / ") || picture().name;
  return (
    <footer class="title-block" data-title-block>
      <div class="tb-what">
        <small>SCREEN / STATE</small>
        <b>{what()}</b>
      </div>
      <div title={`${plainSummary(picture())} ${picture().name}, taken by ${props.shown.check}, compared with the same check on ${short(props.shown.look.base_commit)}.${props.shown.look.note ? ` ${props.shown.look.note}` : ""}`}>
        <small>CHANGE</small>
        <Mark level={picture().change === "same" || picture().change === "timing" ? "quiet" : "normal"} seed={word()}>
          {word()}
        </Mark>
      </div>
      <Show when={props.shown.parts.theme}>
        <div>
          <small>THEME</small>
          <b>{props.shown.parts.theme}</b>
        </div>
      </Show>
      <Show when={props.shown.parts.viewport}>
        <div>
          <small>VIEW</small>
          <b>{props.shown.parts.viewport}</b>
        </div>
      </Show>
      <Show when={props.checks > 1}>
        <div>
          <small>CHECK</small>
          <b>{props.shown.check}</b>
        </div>
      </Show>
      <Show when={props.sheet}>
        <div>
          <small>SHEET</small>
          <b data-sheet>{props.sheet}</b>
        </div>
      </Show>
      <Show when={!props.text}>
        <div class="tb-scale">
          <small>SCALE</small>
          <span class="zoom" role="group" aria-label="Zoom">
            <button type="button" data-zoom="out" title="Zoom out (-)" disabled={props.view.s <= 1} onClick={() => props.onView(stepped(props.view, -1))}>
              −
            </button>
            <button type="button" data-zoom="fit" class="num" title="The whole picture (0); pinch or ⌘ scroll to zoom where the pointer is" onClick={() => props.onView(FIT)}>
              {`${Math.round(props.view.s * 100)}%`}
            </button>
            <button type="button" data-zoom="in" title="Zoom in (+)" onClick={() => props.onView(stepped(props.view, 1))}>
              +
            </button>
          </span>
        </div>
      </Show>
    </footer>
  );
}

/** Whether a picture shows two revisions to compare, so the ways to compare apply. */
export function comparable(shown: Shown, against: Against | undefined): boolean {
  return !isText(shown.picture) && (against != null || shown.picture.before != null) && shown.picture.after != null;
}
