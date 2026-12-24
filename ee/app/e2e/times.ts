// How long the pages' animations are set to take, as one text: every transition, keyframe
// animation and animation started in code that runs in any film of the page look, with the time
// its style or its call gives it. A film calls the stretch where anything animates free
// (marks.ts), since a busy machine draws it longer, so its own timing says nothing of an animation
// made slower. What an animation is set to take is the same on every machine, so Fearlezz compares
// this text with the base commit's and a person sees the lines that changed.
//
// One list for all films, so an animation changed once is one line, not one for each film it runs
// in. What never ends, such as a spinner, has no time to say. How smoothly a page draws an
// animation is not here either.

import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import type { Page } from "@playwright/test";

/** An animation that ran: the element (`who`), what of it moved, and the milliseconds it is set to
 * take, `after` a delay. */
export type Animated = { who: string; what: string; ms: number; after: number };

/** Notes each animation of `page` from its next load on, in the list it returns. */
export async function timing(page: Page): Promise<Animated[]> {
  const animated: Animated[] = [];
  await page.exposeBinding("fearlezzAnimated", (_, a: Animated) => {
    animated.push(a);
  });
  await page.addInitScript(() => {
    const say = (a: Animated) => (window as unknown as { fearlezzAnimated: (a: Animated) => void }).fearlezzAnimated(a);
    // The latest transition of each property of an element, or of what a style draws beside it.
    const latest = new WeakMap<Element, Map<string, Animation>>();

    const own = (e: Element) => e.localName + [...e.classList].map((c) => `.${c}`).join("");
    /** `e` by its tag and classes, below the nearest element around it that has a class. */
    const named = (e: Element) => {
      const near = e.parentElement?.closest("[class]");
      return near ? `${[...near.classList].map((c) => `.${c}`).join("")} ${own(e)}` : own(e);
    };

    const list = (v: string) => v.split(",").map((x) => x.trim());
    const nth = (v: string, i: number) => list(v)[i % list(v).length]!;
    const ms = (v: string) => Number.parseFloat(v) * (v.endsWith("ms") ? 1 : 1000);

    /** The properties a style's `name` stands for: a shorthand (`border-color`) for each it sets. */
    const longhands = (name: string) => {
      const probe = document.createElement("i").style;
      probe.setProperty(name, "inherit");
      return [...probe];
    };

    /** The time and delay the style of `e` gives a transition of `property`. */
    const styledTransition = (e: Element, pseudo: string | null, property: string) => {
      const style = getComputedStyle(e, pseudo);
      const i = list(style.transitionProperty)
        .map((name) => name === "all" || longhands(name).includes(property))
        .lastIndexOf(true);
      return i < 0 ? undefined : { ms: ms(nth(style.transitionDuration, i)), after: ms(nth(style.transitionDelay, i)) };
    };

    /** The time and delay the style of `e` gives the keyframes `name`. */
    const styledAnimation = (e: Element, pseudo: string | null, name: string) => {
      const style = getComputedStyle(e, pseudo);
      const i = list(style.animationName).lastIndexOf(name);
      const times = nth(style.animationIterationCount, Math.max(i, 0));
      return i < 0 ? undefined : { ms: ms(nth(style.animationDuration, i)) * (times === "infinite" ? Number.POSITIVE_INFINITY : Number(times)), after: ms(nth(style.animationDelay, i)) };
    };

    const tell = (e: Element, pseudo: string | null, what: string, time: { ms: number; after: number } | undefined) => {
      if (time && Number.isFinite(time.ms)) say({ who: named(e) + (pseudo ?? ""), what, ms: Math.round(time.ms), after: Math.round(time.after) });
    };
    const set = (a: Animation) => ({ ms: Number(a.effect!.getComputedTiming().activeDuration), after: a.effect!.getTiming().delay ?? 0 });
    /** The animation of `e` itself, or of what a style draws beside it, that `is` says. */
    const running = (e: Element, pseudo: string | null, is: (a: Animation) => boolean) =>
      e.getAnimations({ subtree: pseudo !== null }).find((a) => a.effect instanceof KeyframeEffect && a.effect.target === e && a.effect.pseudoElement === pseudo && is(a));

    // Both events come with the frame after what they announce began. On a page too busy to draw it
    // may be over by then and no longer be found, and its style says its time.
    addEventListener(
      "transitionrun",
      (run) => {
        const event = run as TransitionEvent;
        const e = event.target as Element;
        const pseudo = event.pseudoElement || null;
        const property = event.propertyName;
        const a = running(e, pseudo, (a) => a instanceof CSSTransition && a.transitionProperty === property);
        const of = latest.get(e) ?? new Map<string, Animation>();
        latest.set(e, of);
        const key = `${pseudo ?? ""} ${property}`;
        // One that takes over from another halfway (a button let go while it still sinks) runs only
        // as long as the way back needs, which differs from run to run: its style says its time.
        const turned = of.get(key)?.playState === "idle";
        if (a) of.set(key, a);
        tell(e, pseudo, `transition ${property}`, a && !turned ? set(a) : styledTransition(e, pseudo, property));
      },
      true,
    );
    addEventListener(
      "animationstart",
      (start) => {
        const event = start as AnimationEvent;
        const e = event.target as Element;
        const pseudo = event.pseudoElement || null;
        const name = event.animationName;
        const a = running(e, pseudo, (a) => a instanceof CSSAnimation && a.animationName === name);
        tell(e, pseudo, `animation ${name}`, a ? set(a) : styledAnimation(e, pseudo, name));
      },
      true,
    );
    // Whether a press and its way back are drawn at all depends on how soon the button is let go or
    // taken away by what the press did, which differs from run to run. So both are read from the
    // style: the way back as the pointer comes over the button, the way in as it goes down.
    const ways = (button: Element) =>
      [button, ...button.querySelectorAll("*")].flatMap((e) =>
        list(getComputedStyle(e).transitionProperty)
          .filter((name) => name !== "all")
          .flatMap(longhands)
          .map((property) => ({ e, property, time: styledTransition(e, null, property) })),
      );
    let over: { button: Element; back: ReturnType<typeof ways> } | undefined;
    addEventListener(
      "pointerover",
      (event) => {
        const button = (event.target as Element).closest("button, a, [role=button]");
        if (button && button !== over?.button) over = { button, back: ways(button) };
      },
      true,
    );
    addEventListener(
      "pointerdown",
      (event) => {
        if (!over?.button.contains(event.target as Element)) return;
        for (const way of [...over.back, ...ways(over.button)]) tell(way.e, null, `transition ${way.property}`, way.time);
      },
      true,
    );

    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...how) {
      const a = animate.apply(this, how);
      tell(this, null, "from code", set(a));
      return a;
    };
  });
  return animated;
}

/** The entries of `rows` with one key, by that key. */
function grouped<T>(rows: T[], key: (row: T) => unknown[]): T[][] {
  const groups = new Map<string, T[]>();
  for (const row of rows) {
    const k = JSON.stringify(key(row));
    groups.set(k, [...(groups.get(k) ?? []), row]);
  }
  return [...groups.values()];
}

const all = (words: string[]) => [...new Set(words)].sort().join(", ");

/** `delays` in words. Strokes drawn one after another are said by the first and the step between
 * them: how many there are is the size of what is drawn, not its timing. */
function waits(delays: number[]): string {
  const of = [...new Set(delays)].sort((a, b) => a - b);
  const step = of.length > 2 ? of[1]! - of[0]! : 0;
  if (step > 0 && of.every((d, i) => d === of[0]! + i * step)) return ` after ${of[0]} ms and every ${step} ms on`;
  return of.length === 1 && of[0] === 0 ? "" : ` after ${of.join(", ")} ms`;
}

/** The animations of `films`, each film's with its view (`desktop`, `mobile`), as the text: a line
 * per element, what of it moves and its time, with the views it ran in. Properties one style moves
 * alike are one line. */
export function listed(films: { view: string; animated: Animated[] }[]): string {
  const ran = films.flatMap(({ view, animated }) => animated.map((a) => ({ ...a, view })));
  const timed = grouped(ran, (a) => [a.who, a.what, a.ms, a.view]).map((of) => ({ ...of[0]!, time: `${of[0]!.ms} ms${waits(of.map((a) => a.after))}` }));
  const viewed = grouped(timed, (a) => [a.who, a.what, a.time]).map((of) => ({ ...of[0]!, views: all(of.map((a) => a.view)) }));
  const kind = (a: Animated) => a.what.split(" ")[0]!;
  return grouped(viewed, (a) => [a.who, kind(a), a.time, a.views])
    .map((of) => `${of[0]!.who}  ${kind(of[0]!)} ${all(of.map((a) => a.what.slice(kind(a).length + 1)))}  ${of[0]!.time}  ${of[0]!.views}\n`)
    .sort()
    .join("");
}

/** Where the films' notes wait for `gathered`: with the test results, which each run clears first. */
const kept = (out: string) => join(out, "results", "times");

/** Keeps what ran in `film` of `view` below the proof folder `out`, for `gathered`. */
export function keepTimes(out: string, film: string, view: string, animated: Animated[]): void {
  const file = join(kept(out), `${film}.json`);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify({ view, animated }));
}

/** Writes the text of every film kept below `out`, once all of them are; none when no film ran. */
export function gathered(out: string): void {
  const folder = kept(out);
  if (!existsSync(folder)) return;
  const files = readdirSync(folder, { recursive: true, encoding: "utf8" }).filter((f) => f.endsWith(".json"));
  const films = files.map((f) => JSON.parse(readFileSync(join(folder, f), "utf8")) as { view: string; animated: Animated[] });
  mkdirSync(join(out, "texts"), { recursive: true });
  writeFileSync(join(out, "texts", "animation-times.txt"), listed(films));
}
