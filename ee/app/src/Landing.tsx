// The landing page, for anyone not signed in. One sheet in the middle of the window becomes each
// frame of one agent's change as the page scrolls (`scene.ts`): the board of agents, S asks one
// and it answers, its proof, its pictures, it needs you, then you sign off and it merges. One big
// headline at a time stays put and crossfades. Every motion follows the scroll position, forwards
// and back, and the page snaps onto a frame near it; J and K, or the arrows, jump between frames.
// Without motion each frame shows whole. The sheet is drawn at a phone's size and scaled up on a
// wider screen, so its words stay readable on a phone. Below the story only how to start and the
// foot. Its classes start with `l-`.

import { For, type JSX, Show, createEffect, createMemo, createResource, createSignal, createUniqueId, onCleanup, onMount } from "solid-js";
import { ago } from "./ago";
import { type Rng, blob, box, ln, seeded, tick, ticks } from "./draw/pencil";
import { Icon } from "./icons";
import { Button, LinkButton } from "./parts/Button";
import "./parts/conventions.css";
import "./parts/drawing.css";
import type { Health } from "./proof";
import { FRAMES, LAST, type Window, along, headline, part, press, restOf, shownAt, straight, thump, whole } from "./scene";
import "./landing.css";

/** The line a developer pastes into their coding agent to set Fearlezz up. */
export const SETUP_LINE = "Read https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md and set up Fearlezz in this repository.";

/** The guide to setting Fearlezz up in a repository. */
const SETUP_GUIDE = "https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md";

/** What the host says of its own proof: the repository and how its checks hold up (`files`,
 * where its showcase pictures load from, the page no longer shows); none when it shows nothing. */
export type Showcase = { repository: string; files: string; health: Health | null };

async function showcaseOf(): Promise<Showcase | null> {
  try {
    const answer = await fetch("/api/v2/landing", { credentials: "same-origin" });
    return answer.ok ? ((await answer.json()) as Showcase) : null;
  } catch {
    return null;
  }
}

const SIGN_IN = "/login?next=%2F";

const stillMedia = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Whether a key press belongs to a field the person types in. */
const typing = (target: EventTarget | null) =>
  target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));

export function Landing() {
  const [showcase] = createResource(showcaseOf);
  return (
    <div class="bp-drawing l-page">
      <main class="l-main">
        <Story />
        <div class="l-below">
          <section class="l-start" aria-labelledby="l-start-title">
            <h2 id="l-start-title">Start with one paste</h2>
            <p>Give this line to your coding agent.</p>
            <SetupLine />
          </section>
        </div>
      </main>
      <Foot showcase={showcase() ?? null} />
    </div>
  );
}

/** The sheet's own box, a phone's width, in which it is drawn. */
const VIEW = { w: 400, h: 440 };

/** How the stage places the sheet: the room between the headline and the sheet, the room kept
 * for the scale bar under it, the least room at each side, and the least and most height. */
const STAGE = { gap: 12, foot: 40, side: 12, least: 200, most: 600 };

/** How wide the stage is when it lays out as a phone. */
const NARROW = 640;

/** The story: a stage that stays in the window while the page scrolls past it, the headlines
 * over the sheet, and a scale bar of the frames along its foot. The headlines move with the
 * scroll, so a screen reader is given the whole story at once instead, in one list. */
function Story() {
  let story!: HTMLDivElement;
  let stage!: HTMLDivElement;
  let band!: HTMLDivElement;
  const heads: HTMLDivElement[] = [];
  const [p, setP] = createSignal(0);
  const [still, setStill] = createSignal(stillMedia());
  const [place, setPlace] = createSignal({ left: 0, top: 0, w: 0, h: 0 });
  const [narrow, setNarrow] = createSignal(false);
  /** Where the drawing stands: the scroll, or without motion the whole frame it is in. */
  const drawnAt = createMemo(() => (still() ? whole(p()) : p()));
  const shown = createMemo(() => shownAt(p()));

  const height = () => stage.offsetHeight || window.innerHeight;
  /** The frame the keys last sent the page to, so a press while it still scrolls steps on from
   * there; a scroll of the person's own lets go of it. */
  let target: number | null = null;
  const go = (i: number) => {
    target = i;
    window.scrollTo({ top: story.offsetTop + restOf(i) * height(), behavior: still() ? "auto" : "smooth" });
  };

  onMount(() => {
    document.documentElement.classList.add("l-snapping");
    let queued = false;
    const read = () => {
      queued = false;
      setP(Math.max(0, Math.min(LAST + 0.999, (window.scrollY - story.offsetTop) / height())));
    };
    const scrolled = () => {
      if (queued) return;
      queued = true;
      requestAnimationFrame(read);
    };
    /** Where the sheet goes under headlines `words` tall. */
    const placeUnder = (W: number, H: number, words: number) => {
      const top = band.offsetHeight + words + STAGE.gap;
      let h = Math.max(STAGE.least, Math.min(H - top - STAGE.foot, STAGE.most));
      let w = (h * VIEW.w) / VIEW.h;
      if (w > W - 2 * STAGE.side) {
        w = W - 2 * STAGE.side;
        h = (w * VIEW.h) / VIEW.w;
      }
      return { left: (W - w) / 2, top, w, h };
    };
    const same = (a: ReturnType<typeof place>, b: ReturnType<typeof place>) =>
      Math.abs(a.left - b.left) < 1 && Math.abs(a.top - b.top) < 1 && Math.abs(a.w - b.w) < 1 && Math.abs(a.h - b.h) < 1;
    /** Lays the stage out. The headlines wrap to the sheet's width and the sheet sits under the
     * headlines, so it settles them here, in a few passes, rather than by watching them. */
    const layout = () => {
      const W = stage.clientWidth;
      const H = stage.clientHeight;
      setNarrow(W < NARROW);
      for (let pass = 0; pass < 3; pass++) {
        const next = placeUnder(W, H, Math.max(0, ...heads.map((h) => h.offsetHeight)));
        if (same(next, place())) break;
        setPlace(next);
      }
      read();
    };
    const keys = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || typing(e.target)) return;
      if (e.key === "g" || e.key === "G") {
        e.preventDefault();
        window.location.assign(SIGN_IN);
        return;
      }
      // Past the story the arrows scroll the page as they always do.
      if ((window.scrollY - story.offsetTop) / height() >= LAST + 1) return;
      const from = target ?? shown();
      if (e.key === "j" || e.key === "ArrowDown") {
        // From the last frame down leads on past the story, as the page scrolls by itself.
        if (from >= LAST) return;
        e.preventDefault();
        go(from + 1);
      } else if (e.key === "k" || e.key === "ArrowUp") {
        e.preventDefault();
        go(Math.max(0, from - 1));
      }
    };
    const motion = typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;
    const moved = () => setStill(stillMedia());
    const resized = new ResizeObserver(layout);
    resized.observe(stage);
    const own = () => {
      target = null;
    };
    const OWN = ["scrollend", "wheel", "touchstart", "pointerdown"] as const;
    window.addEventListener("scroll", scrolled, { passive: true });
    window.addEventListener("keydown", keys);
    for (const kind of OWN) window.addEventListener(kind, own, { passive: true });
    motion?.addEventListener("change", moved);
    layout();
    void document.fonts?.ready.then(layout);
    onCleanup(() => {
      document.documentElement.classList.remove("l-snapping");
      resized.disconnect();
      window.removeEventListener("scroll", scrolled);
      window.removeEventListener("keydown", keys);
      for (const kind of OWN) window.removeEventListener(kind, own);
      motion?.removeEventListener("change", moved);
    });
  });

  const fade = (i: number) => (still() ? (shown() === i ? 1 : 0) : headline(p(), i));
  const lift = (i: number) => (still() ? 0 : (p() < i ? 1 : -1) * (1 - fade(i)) * 14);

  return (
    <div ref={story} class="l-story" classList={{ "l-narrow": narrow() }} data-story data-frame={FRAMES[shown()]}>
      <For each={FRAMES}>{(_, i) => <div class="l-snap" style={{ top: `calc(${restOf(i())} * var(--l-h))` }} />}</For>
      <div ref={stage} class="l-stage" data-stage>
        <div class="l-grid" style={{ top: `${place().top - 40}px` }} />
        <div class="l-sheet" data-sheet style={{ left: `${place().left}px`, top: `${place().top}px`, width: `${place().w}px`, height: `${place().h}px` }}>
          <Sheet at={drawnAt} size={() => place().w} />
        </div>
        <div class="l-heads" style={{ "--l-measure": `${Math.round(place().w)}px` }}>
          <For each={HEADLINES}>
            {(words, i) => (
              <div
                ref={(el) => heads.push(el)}
                class="l-head"
                data-headline
                inert={shown() !== i() ? true : undefined}
                style={{ opacity: fade(i()), transform: `translateY(${lift(i()).toFixed(1)}px)` }}
              >
                <div aria-hidden="true">{words.head(true)}</div>
                {words.act?.()}
              </div>
            )}
          </For>
        </div>
        <div ref={band} class="bp-band l-band">
          <span class="bp-brand">Fearlezz</span>
          <LinkButton kind="text" href={SIGN_IN} data-sign-in>
            Sign in
          </LinkButton>
        </div>
        <ol class="l-scale" aria-hidden="true">
          <For each={FRAMES}>{(_, i) => <li classList={{ "l-on": i() <= shown() }} />}</For>
        </ol>
      </div>
      <ol class="visually-hidden" data-story-told>
        <For each={HEADLINES}>
          {(words, i) => (
            <li>
              {words.head(false)}
              <p>{CAPTIONS[i()]}</p>
            </li>
          )}
        </For>
      </ol>
    </div>
  );
}

/** Each frame's headline and the words under it, the first the page's own (`head`, set for the
 * eye with `shown`), and what a person can do from it (`act`). */
const HEADLINES: { head: (shown: boolean) => JSX.Element; act?: () => JSX.Element }[] = [
  {
    head: (shown) => (
      <h1>
        Know what your agents are doing.
        {shown ? <br /> : " "}
        <em>And that their work is proved.</em>
      </h1>
    ),
  },
  {
    head: () => (
      <>
        <h2>Ask where it stands.</h2>
        <p>
          Press <kbd>S</kbd> and it answers after its current step.
        </p>
      </>
    ),
  },
  {
    head: () => (
      <>
        <h2>Every change proves itself.</h2>
        <p>Checks, tests, and proof the fix fails without it.</p>
      </>
    ),
  },
  {
    head: () => (
      <>
        <h2>See exactly what changed.</h2>
        <p>One change in 12 pictures, judged once.</p>
      </>
    ),
  },
  {
    head: () => (
      <>
        <h2>It asks only when it needs you.</h2>
        <p>Everything else keeps moving on its own.</p>
      </>
    ),
  },
  {
    head: () => <h2>Sign off. It merges.</h2>,
    act: () => (
      <div class="l-buttons">
        <LinkButton kind="filled" href={SIGN_IN} keyHint="G" data-sign-in seed="landing sign in">
          Sign in with GitHub
        </LinkButton>
        <LinkButton kind="outline" href={SETUP_GUIDE} data-add-repository seed="landing add">
          Add to a repository
        </LinkButton>
      </div>
    ),
  },
];

/** What the sheet shows in each frame, for a screen reader. */
const CAPTIONS = [
  "A board of four agents at work, each with what it does now.",
  "One agent is asked where it stands and answers under its row.",
  "Its proof: five checks tick in, a slow step is marked, and red before green shows the fix.",
  "Its pictures: the screen on main and with the change, the change marked, in 12 pictures.",
  "It is proven and needs you: Merge with Enter, or Later with L.",
  "Merge is pressed and gives way to merged into main, the pen frame, its mark and the agent's word clear away, and the pictures are signed as looking right.",
];

// The sheet's drawing, in its box (`VIEW`): a phone's width, so its words keep their
// size on a phone. The pencil lines are drawn once, from one seed, so every load draws the same.

const r: Rng = seeded("landing story");

/** A pencil box as its four sides, each a path of its own so they draw in one after another. */
const sides = (x: number, y: number, w: number, h: number, o: number, j = 1) => box(r, x, y, w, h, o, j).split(/ (?=M)/);

/** About how wide `words` set at `size` are. */
const wide = (words: string, size: number, bold = false) => words.length * size * (bold ? 0.6 : 0.55);

/** A row of the board: its agent and what it does. */
const ROWS = [
  { name: "Receipt emails", words: "waiting on CI", y: 150, mark: { level: "quiet", text: "running" } },
  { name: "Database upgrade", words: "proven, waiting for you", y: 218, mark: { level: "strong", text: "needs you", tone: "pen" } },
  { name: "Index rebuild", words: "proved in 6m12s", y: 286, mark: { level: "strong", text: "passed", tone: "ok" } },
] as const;

const CHECKS = [
  ["build", "42s"],
  ["lint", "8s"],
  ["unit tests, 214", "1m12s"],
  ["e2e, 31", "3m40s"],
  ["pictures, 12", "51s"],
] as const;

/** The check that ran outside its usual range, and that range, written as the tolerance part
 * writes it: under the check's name. */
const SLOW = { at: 3, usual: "usually 2m to 2m20s" };

/** Each check's baseline; the slow one is taller, for its usual range. */
const CHECK_Y = CHECKS.map((_, i) => 86 + i * 44 + (i > SLOW.at ? 14 : 0));

/** Where the rule under check `i` runs. */
const ruleUnder = (i: number) => CHECK_Y[i]! + (i === SLOW.at ? 30 : 16);

/** The last frame, one thing at a time: once merged, nothing needs a person, so everything
 * that asked for one gives way. */
const SIGNED = {
  press: [5, 0.03, 0.12],
  buttons: [5, 0.13, 0.2],
  intoMain: [5, 0.21, 0.28],
  frame: [5, 0.3, 0.44],
  needs: [5, 0.45, 0.52],
  quote: [5, 0.55, 0.62],
  stamp: [5, 0.64, 0.8],
} satisfies Record<string, Window>;

/** Where the stamp lands once the agent's quote has cleared: between the proof's lines and
 * merged into main, covering neither. */
const STAMP = { x: 200, y: 256 };

/** Where the sheet ends in each frame: as far under its lowest words as its first words sit
 * under the title strip (which ends at 46), measured from what each frame shows at rest. */
const SHEET_BOTTOM = [399.5, 423, 380.5, 412, 390, 380];

/** Each frame's first motion, which the sheet's bottom moves with, so it never moves at rest. */
const FIRST: Window[] = [[0, 0, 0], [1, 0, 0.25], [2, 0, 0.15], [3, 0, 0.15], [4, 0, 0.15], SIGNED.press];

const DONE = ["6 checks passed", "fix proved, red before green", "1 change, in 12 pictures"];

/** Strokes drawn once, in the order the frames use them. */
const LINES = {
  asked: sides(20, 60, 360, 52, 6),
  checks: CHECKS.map((_, i) => sides(348, CHECK_Y[i]! - 14, 17, 17, 2, 0.6)),
  slow: sides(250, CHECK_Y[SLOW.at]! - 16, 54, 22, 4, 0.7),
  change: sides(38, 226, 324, 52, 7),
  done: DONE.map((_, i) => sides(28, 111 + i * 32, 17, 17, 2, 0.6)),
  needs: sides(10, 10, 380, SHEET_BOTTOM[4]! - 10, 12, 1.4),
  merge: sides(28, 318, 150, 46, 5, 0.7),
  later: sides(198, 318, 110, 46, 5, 0.7),
  stamp: [...sides(-128, -42, 256, 84, 8, 1.2), ...sides(-119, -33, 238, 66, 4, 1)],
};

/** The views a check takes of the checkout: a desktop and a phone, light and dark. */
const VIEWS = [
  { w: 34, h: 22, theme: "light" },
  { w: 16, h: 30, theme: "light" },
  { w: 34, h: 22, theme: "dark" },
  { w: 16, h: 30, theme: "dark" },
] as const;

/** Where the row of the change's pictures ends. */
const THUMBS_BOTTOM = 398;

/** The change's 12 pictures, each a small checkout in one of the views, its title and fields in
 * a few pencil lines and its Pay bar marked in pen: the same change in every picture. */
const THUMBS = (() => {
  const gap = (352 - 3 * VIEWS.reduce((sum, v) => sum + v.w, 0)) / 11;
  let x = 24;
  return Array.from({ length: 12 }, (_, i) => {
    const v = VIEWS[i % VIEWS.length]!;
    const y = THUMBS_BOTTOM - v.h;
    const left = x + 3;
    const inner = v.w - 6;
    const at = (share: number) => y + v.h * share;
    const thumb = {
      ...v,
      x,
      y,
      title: ln(r, left, at(0.2), left + inner * 0.5, at(0.2), 0.3),
      fields: [ln(r, left, at(0.38), left + inner, at(0.38), 0.3), ln(r, left, at(0.54), left + inner * 0.6, at(0.54), 0.3)],
      pay: { x: left, y: at(0.68), w: inner, h: 4 },
      mark: box(r, left - 1.5, at(0.68) - 1.5, inner + 3, 7, 1.2, 0.3),
    };
    x += v.w + gap;
    return thumb;
  });
})();

/** A mark drawn in pencil from the left edge `left`, or else to the right edge `right`, its
 * words on the baseline `y`. */
type MarkAt = { level: "quiet" | "strong"; text: string; tone?: "pen" | "ok" | undefined; left?: number; right?: number; y: number };

/** Where the title strip ends: a mark on it keeps its pencil lines inside, without running past
 * its corners. */
const STRIP_BOTTOM = 46;

/** The room inside a mark around its words, the same on every screen. */
const ROOM = 10;

const MARKS = new Map<string, { d: string[]; fill?: string; x: number; w: number }>();

/** A mark's pencil lines around words `words` wide, as the page sets them. Its lines run past its
 * corners by `o`, and `left` and `right` are where they end, so every stroke keeps inside them. */
function markOf(m: MarkAt, words: number) {
  const key = `${m.level} ${m.text} ${m.left} ${m.right} ${m.y} ${words}`;
  let drawn = MARKS.get(key);
  if (!drawn) {
    // Its own seed, so the same mark wobbles the same however wide its words come out.
    const own = seeded(`${m.level} ${m.text} ${m.left} ${m.right} ${m.y}`);
    const w = words + 2 * ROOM;
    if (m.level === "quiet") {
      const x = m.left ?? (m.right ?? 0) - w;
      drawn = { d: [ticks(x, m.y - 17, w, 25, 6)], x, w };
    } else {
      // On the strip it is shorter, and its lines meet at its corners instead of crossing.
      const strip = m.y < STRIP_BOTTOM;
      const o = strip ? 0 : 8;
      const [top, h] = strip ? [m.y - 16, 22] : [m.y - 17, 25];
      const x = m.left !== undefined ? m.left + o : (m.right ?? 0) - w - o;
      drawn = { d: box(own, x, top, w, h, o, 0.8).split(/ (?=M)/), fill: blob(own, x, top, w, h, 1), x, w };
    }
    MARKS.set(key, drawn);
  }
  return drawn;
}

function Sheet(props: { at: () => number; size: () => number }) {
  const at = props.at;
  const into = (w?: Window) => (w ? along(at(), w) : 1);
  const gone = (w?: Window) => (w ? 1 - along(at(), w) : 1);
  const seen = (inWindow?: Window, outWindow?: Window) => into(inWindow) * gone(outWindow);
  const clipBefore = createUniqueId();
  const clipAfter = createUniqueId();

  /** Strokes that draw in one after another over `inWindow`, are erased over `erase` the way
   * they were drawn but backwards (the last stroke first, each from its end), and fade over
   * `outWindow`. */
  const Drawn = (p: { d: string[]; cls: string; in?: Window | undefined; erase?: Window | undefined; out?: Window | undefined }) => (
    <For each={p.d}>
      {(d, k) => {
        const drawn = () => (p.in ? into(part(p.in, k(), p.d.length)) : 1);
        const erased = () => (p.erase ? into(part(p.erase, p.d.length - 1 - k(), p.d.length)) : 0);
        return (
          <path
            d={d}
            pathLength="1"
            class={`l-d ${p.cls}`}
            style={{ "stroke-dashoffset": (1.1 * (1 - drawn() + erased())).toFixed(3), opacity: gone(p.out) }}
          />
        );
      }}
    </For>
  );

  /** A group that fades in over `inWindow` and out over `outWindow`. */
  const G = (p: { in?: Window | undefined; out?: Window | undefined; children: JSX.Element; transform?: string; mark?: boolean }) => (
    <g style={{ opacity: seen(p.in, p.out) }} transform={p.transform} data-mark={p.mark ? "" : undefined}>
      {p.children}
    </g>
  );

  /** A mark sized to its words as they are set, measured again when the sheet's size or its
   * font changes, since a font's width at one size is not its width at another. */
  const Mark = (p: MarkAt & { in?: Window | undefined; out?: Window | undefined }) => {
    let label!: SVGTextElement;
    const [words, setWords] = createSignal(wide(p.text, 13, p.level === "strong"));
    const measure = () => {
      const w = label.getComputedTextLength();
      if (w > 0) setWords(Math.ceil(w));
    };
    createEffect(() => {
      props.size();
      measure();
    });
    onMount(() => void document.fonts?.ready.then(measure));
    const m = createMemo(() => markOf(p, words()));
    const ok = p.tone === "ok";
    return (
      <G in={p.in} out={p.out} mark>
        <Show when={m().fill}>{(fill) => <path d={fill()} data-ground class={ok ? "l-fill-ok" : "l-fill-pen"} />}</Show>
        <For each={m().d}>{(d) => <path d={d} class={p.level === "quiet" ? "l-s-soft" : ok ? "l-s-ok" : "l-s-pen"} />}</For>
        <text ref={label} x={m().x + ROOM} y={p.y} font-size="13" class={p.level === "quiet" ? "l-t-soft" : ok ? "l-t-on-ok l-b" : "l-t-on-pen l-b"}>
          {p.text}
        </text>
      </G>
    );
  };

  /** A drawn check box at `x`, `y`, whose tick draws in over the last two thirds of `w`. */
  const Check = (p: { frame: string[]; x: number; y: number; in: Window }) => (
    <>
      <G in={part(p.in, 0, 3)}>
        <For each={p.frame}>{(d) => <path d={d} class="l-s-soft" />}</For>
      </G>
      <path
        d={tick(17, 17)}
        transform={`translate(${p.x} ${p.y})`}
        pathLength="1"
        class="l-d l-s-ok l-tick"
        style={{ "stroke-dashoffset": (1.1 * (1 - into([p.in[0], p.in[1] + (p.in[2] - p.in[1]) / 3, p.in[2]]))).toFixed(3) }}
      />
    </>
  );

  /** The checkout screen on main, or with the change: its Pay button filled and priced. */
  const Screen = (p: { after: boolean }) => (
    <>
      <rect x="24" y="60" width="352" height="236" class="l-fill-sheet2" />
      <text x="44" y="92" font-size="18" class="l-t-ink l-b">
        Checkout
      </text>
      <text x="44" y="116" font-size="12" class="l-t-soft">
        Card number
      </text>
      <rect x="44" y="122" width="312" height="30" class="l-field-line" />
      <text x="44" y="174" font-size="12" class="l-t-soft">
        Expiry
      </text>
      <rect x="44" y="180" width="148" height="30" class="l-field-line" />
      <text x="208" y="174" font-size="12" class="l-t-soft">
        CVC
      </text>
      <rect x="208" y="180" width="148" height="30" class="l-field-line" />
      <Show
        when={p.after}
        fallback={
          <>
            <rect x="44" y="232" width="312" height="40" class="l-field-line" />
            <text x="200" y="258" font-size="16" text-anchor="middle" class="l-t-soft">
              Pay
            </text>
          </>
        }
      >
        <rect x="44" y="232" width="312" height="40" class="l-fill-ink" />
        <text x="200" y="258" font-size="16" text-anchor="middle" class="l-t-on-ink l-b">
          Pay 42.00
        </text>
      </Show>
    </>
  );

  const BOARD_OUT: Window = [2, 0, 0.15];
  const PROOF_OUT: Window = [3, 0, 0.15];
  const PICTURES_OUT: Window = [4, 0, 0.15];
  /** Where the cutting plane stands, sweeping from the right edge to the left. */
  const cut = () => 376 - 352 * along(at(), [3, 0.2, 0.68]);
  const pressed = () => press(at(), SIGNED.press);
  /** Where the sheet ends: the last frame's bottom, eased to this frame's over its first motion. */
  const bottom = () => {
    const f = Math.max(0, Math.min(LAST, Math.floor(at())));
    if (f === 0) return SHEET_BOTTOM[0]!;
    const was = SHEET_BOTTOM[f - 1]!;
    return was + (SHEET_BOTTOM[f]! - was) * along(at(), FIRST[f]!);
  };
  const stamped = () => straight(at(), SIGNED.stamp);

  return (
    <svg viewBox={`0 0 ${VIEW.w} ${VIEW.h}`} aria-hidden="true">
      <rect x="10" y="10" width="380" height={(bottom() - 10).toFixed(1)} class="l-fill-sheet" />
      <rect x="10" y="10" width="380" height="36" class="l-fill-band" />
      {/* The band: the board, then the change it follows. */}
      <G out={BOARD_OUT}>
        <text x="26" y="34" font-size="14" class="l-t-ink l-b l-m">
          BOARD
        </text>
        <text x="86" y="34" font-size="13" class="l-t-soft">
          4 agents
        </text>
      </G>
      <G in={[2, 0.1, 0.25]}>
        <text x="26" y="34" font-size="14" class="l-t-ink l-b l-m">
          PAYMENT FORM
        </text>
        <text x="144" y="34" font-size="13" class="l-t-soft">
          rev 3
        </text>
      </G>

      {/* The board. S asks the first agent; it answers under its row, and the rows below make room. */}
      <G out={BOARD_OUT}>
        <text x="28" y="82" font-size="17" class="l-t-ink l-b">
          Payment form
        </text>
        <text x="28" y="103" font-size="14" class="l-t-soft">
          writing the card field tests
        </text>
        <Mark level="quiet" text="running" right={372} y={90} />
      </G>
      <Drawn d={LINES.asked} cls="l-s-chalk" in={[1, 0, 0.25]} out={BOARD_OUT} />
      <G in={[1, 0.45, 0.7]} out={BOARD_OUT}>
        <rect x="28" y="122" width="344" height="80" class="l-fill-sheet2" />
        <text x="42" y="144" font-size="12" class="l-t-soft">
          answered 4s after you asked
        </text>
        <text x="42" y="168" font-size="16" class="l-t-ink">
          Card field done, 14 tests pass.
        </text>
        <text x="42" y="190" font-size="16" class="l-t-ink">
          Next: the error states, about 20m.
        </text>
      </G>
      <G out={BOARD_OUT} transform={`translate(0 ${(92 * along(at(), [1, 0.24, 0.44])).toFixed(1)})`}>
        <For each={ROWS}>
          {(row) => (
            <>
              <line x1="28" y1={row.y - 22} x2="372" y2={row.y - 22} class="l-rule" />
              <text x="28" y={row.y} font-size="17" class="l-t-ink l-b">
                {row.name}
              </text>
              <text x="28" y={row.y + 21} font-size="14" class="l-t-soft">
                {row.words}
              </text>
              <Mark level={row.mark.level} text={row.mark.text} tone={"tone" in row.mark ? row.mark.tone : undefined} right={372} y={row.y + 8} />
            </>
          )}
        </For>
        <G out={[1, 0.15, 0.3]}>
          <line x1="28" y1="332" x2="372" y2="332" class="l-rule" />
          <g opacity="0.5">
            <text x="28" y="354" font-size="17" class="l-t-ink l-b">
              Release notes
            </text>
            <text x="28" y="375" font-size="14" class="l-t-soft">
              ended 2h ago
            </text>
          </g>
        </G>
      </G>

      {/* Its proof: the checks tick in one by one, a slow step is marked, then red before green. */}
      <For each={CHECKS}>
        {([name, time], i) => {
          const y = CHECK_Y[i()]!;
          const w: Window = [2, 0.22 + i() * 0.09, 0.34 + i() * 0.09];
          return (
            <G out={PROOF_OUT}>
              <G in={w}>
                <text x="28" y={y} font-size="16" class="l-t-ink">
                  {name}
                </text>
                <text x="300" y={y} font-size="14" text-anchor="end" class="l-t-ink l-m">
                  {time}
                </text>
                <line x1="28" y1={ruleUnder(i())} x2="372" y2={ruleUnder(i())} class="l-rule" />
              </G>
              <Check frame={LINES.checks[i()]!} x={348} y={y - 14} in={w} />
              <Show when={i() === SLOW.at}>
                <Drawn d={LINES.slow} cls="l-s-pen" in={[2, 0.62, 0.72]} />
                <G in={[2, 0.66, 0.74]}>
                  <text x="28" y={y + 19} font-size="12" class="l-t-soft l-m">
                    {SLOW.usual}
                  </text>
                </G>
              </Show>
            </G>
          );
        }}
      </For>
      <G in={[2, 0.78, 0.92]} out={PROOF_OUT}>
        <text x="28" y="330" font-size="16" class="l-t-ink l-b">
          red before green
        </text>
        <text x="28" y="352" font-size="13" class="l-t-soft">
          fails on main, passes here
        </text>
        <Mark level="strong" text="fix proved" tone="ok" right={372} y={338} />
      </G>

      {/* Its pictures: a cutting plane sweeps from main to the change, the change is marked. */}
      <G in={[3, 0.1, 0.25]} out={PICTURES_OUT}>
        <clipPath id={clipBefore}>
          <rect x="24" y="60" width={Math.max(0, cut() - 24).toFixed(1)} height="236" />
        </clipPath>
        <clipPath id={clipAfter}>
          <rect x={cut().toFixed(1)} y="60" width={Math.max(0, 376 - cut()).toFixed(1)} height="236" />
        </clipPath>
        <g clip-path={`url(#${clipBefore})`} data-main>
          <Screen after={false} />
        </g>
        <g clip-path={`url(#${clipAfter})`}>
          <Screen after />
        </g>
        <g transform={`translate(${cut().toFixed(1)} 0)`} data-plane>
          <line x1="0" y1="52" x2="0" y2="304" class="l-plane" />
          <path d="M-7 44H7L0 54Z M-7 312H7L0 302Z" class="l-fill-ink" />
        </g>
        <text x="24" y="326" font-size="12" class="l-t-soft l-m">
          main
        </text>
        <text x="376" y="326" font-size="12" text-anchor="end" class="l-t-soft l-m">
          this change
        </text>
      </G>
      <Drawn d={LINES.change} cls="l-s-pen" in={[3, 0.72, 0.86]} out={PICTURES_OUT} />
      <G in={[3, 0.8, 0.95]} out={PICTURES_OUT}>
        <text x="24" y="356" font-size="13" class="l-t-soft">
          the same change, in 12 pictures
        </text>
        <For each={THUMBS}>
          {(t) => (
            <g data-thumb={t.theme} class={`l-thumb l-thumb-${t.theme}`}>
              <rect x={t.x} y={t.y} width={t.w} height={t.h} data-screen class="l-thumb-screen" />
              <path d={t.title} class="l-thumb-title" />
              <For each={t.fields}>{(d) => <path d={d} data-field class="l-thumb-line" />}</For>
              <rect x={t.pay.x} y={t.pay.y} width={t.pay.w} height={t.pay.h} data-pay class="l-thumb-pay" />
              <For each={t.mark.split(/ (?=M)/)}>{(d) => <path d={d} class="l-s-pen l-thumb-mark" />}</For>
            </g>
          )}
        </For>
      </G>

      {/* It needs you: proven, the pen frame of what needs a person, Merge or Later. */}
      <G in={[4, 0.08, 0.2]}>
        <text x="28" y="92" font-size="22" class="l-t-ink l-b">
          Payment form is proven.
        </text>
      </G>
      <For each={DONE}>
        {(words, i) => {
          const y = 124 + i() * 32;
          const w: Window = [4, 0.14 + i() * 0.07, 0.24 + i() * 0.07];
          return (
            <>
              <Check frame={LINES.done[i()]!} x={28} y={y - 13} in={w} />
              <G in={w}>
                <text x="58" y={y} font-size="15" class="l-t-ink">
                  {words}
                </text>
              </G>
            </>
          );
        }}
      </For>
      {/* The agent's word, which has done its job once merged: it clears to make room for the stamp. */}
      <G in={[4, 0.34, 0.48]} out={SIGNED.quote}>
        <rect x="28" y="214" width="344" height="74" class="l-fill-sheet2" />
        <text x="42" y="236" font-size="12" class="l-t-soft">
          the agent, just now
        </text>
        <text x="42" y="260" font-size="15" class="l-t-ink">
          Ready. The card field and its
        </text>
        <text x="42" y="280" font-size="15" class="l-t-ink">
          error states are done.
        </text>
      </G>
      {/* Drawn to the needs you frame's sheet, and stretched with the sheet after, while it shows. */}
      <g data-pen-frame transform={`translate(0 10) scale(1 ${((bottom() - 10) / (SHEET_BOTTOM[4]! - 10)).toFixed(4)}) translate(0 -10)`}>
        <Drawn d={LINES.needs} cls="l-s-pen l-s-frame" in={[4, 0.45, 0.7]} erase={SIGNED.frame} />
      </g>
      {/* On the title strip, at its right end where the board's rows keep their marks. */}
      <Mark level="strong" text="needs you" tone="pen" right={372} y={33} in={[4, 0.5, 0.6]} out={SIGNED.needs} />
      {/* Merge or Later, until Merge presses in and the change merges: then it gives way. */}
      <G in={[4, 0.6, 0.72]} out={SIGNED.buttons}>
        <g transform={`translate(103 341) scale(${(1 - 0.06 * pressed()).toFixed(3)}) translate(-103 -341)`}>
          <rect x="28" y="318" width="150" height="46" class="l-fill-ink" />
          <For each={LINES.merge}>{(d) => <path d={d} class="l-s-ink" />}</For>
          <text x="46" y="347" font-size="16" class="l-t-on-ink l-b">
            Merge
          </text>
          <text x="164" y="347" font-size="12" text-anchor="end" class="l-t-on-ink l-m">
            Enter
          </text>
        </g>
        <For each={LINES.later}>{(d) => <path d={d} class="l-s-ink" />}</For>
        <text x="214" y="347" font-size="16" class="l-t-ink l-b">
          Later
        </text>
        <text x="296" y="347" font-size="12" text-anchor="end" class="l-t-ink l-m">
          L
        </text>
      </G>

      {/* Signed off (`SIGNED`): Merge presses in, the buttons give way to merged into main, the
          pen frame and its mark clear away, the agent's word clears, then the stamp thumps down
          in the room it left. */}
      <g style={{ opacity: stamped() > 0 ? Math.min(1, stamped() * 4) : 0 }} data-stamp>
        <g transform={`translate(${STAMP.x} ${STAMP.y}) rotate(-5) scale(${(stamped() > 0 ? 1.9 - 0.9 * thump(stamped()) : 1.9).toFixed(3)})`}>
          <For each={LINES.stamp}>{(d) => <path d={d} class="l-s-ok" />}</For>
          <rect x="-118" y="-32" width="236" height="64" class="l-fill-sheet l-veil" />
          <text x="0" y="5" font-size="30" text-anchor="middle" class="l-t-ok l-b">
            LOOKS RIGHT
          </text>
          <text x="0" y="25" font-size="13" text-anchor="middle" class="l-t-ok l-m">
            12 PICTURES, SIGNED
          </text>
        </g>
      </g>
      {/* Where Merge and Later stood, once they have gone. */}
      <Mark level="strong" text="merged into main" tone="ok" left={28} y={346} in={SIGNED.intoMain} />
    </svg>
  );
}

/** The setup line in a field to select, and a button that copies it. */
function SetupLine() {
  const [copied, setCopied] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(SETUP_LINE);
      setCopied(true);
      clearTimeout(timer);
      timer = setTimeout(() => setCopied(false), 2000);
    } catch {
      // Without the clipboard the line stays in its field to select.
    }
  };
  return (
    <div class="l-setup">
      <input class="l-field" type="text" readonly value={SETUP_LINE} aria-label="The setup line" data-setup-line onFocus={(e) => e.currentTarget.select()} />
      <Button kind="filled" class="l-copy" aria-label="Copy the setup line" title="Copy the setup line" onClick={copy} data-copy-setup>
        <Icon name={copied() ? "check" : "copy"} size={18} />
      </Button>
      <span class="visually-hidden" role="status">
        {copied() ? "Copied" : ""}
      </span>
    </div>
  );
}

/** The foot: where the source is, and how this site's own proof stands right now. */
function Foot(props: { showcase: Showcase | null }) {
  const newest = () => props.showcase?.health?.history[0];
  return (
    <footer class="bp-footer l-foot">
      <div>
        Fearlezz<b>Proof for your agents' work</b>
      </div>
      <div>
        Source
        <b>
          <a href="https://github.com/fearlezz-dev/fearlezz">GitHub</a>
        </b>
      </div>
      <div>
        Setup
        <b>
          <a href={SETUP_GUIDE}>Add to a repository</a>
        </b>
      </div>
      <div>
        This site
        <Show when={props.showcase && newest()} fallback={<b>Proved by Fearlezz</b>}>
          {(run) => (
            <b class={run().passed ? "ok" : ""}>
              <a href={`/${props.showcase!.repository}`} data-site-proof>
                {run().passed ? "Passed" : "Failed"} {ago(Date.now() / 1000 - run().at)}
              </a>
            </b>
          )}
        </Show>
      </div>
    </footer>
  );
}
