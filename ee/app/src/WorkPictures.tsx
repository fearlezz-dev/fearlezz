// A run's pictures on the work page. The first changed one is large, before beside after, as the
// first thing a person sees (`First`); what the work is for stands under it with its parts
// (`WhatFor`); then the other pictures that changed on their own, and each change many pictures share
// as one row (`Rest`). A picture opens the review on itself. Before there are any, a quiet sheet
// says what to expect; when none changed, one line says so.

import { For, Show, createMemo } from "solid-js";
import { type Asked, type AskedPart, type PartStanding, STANDS, askedOf, firstPicture } from "./asked";
import { type Change, changesOf, restOf } from "./changes";
import { failedOf } from "./Failures";
import { fileUrl, grantOf } from "./grant";
import { largeStyle } from "./large";
import { yesFor } from "./notes";
import { BreakLine } from "./parts/BreakLine";
import { Mark } from "./parts/Mark";
import { type Shown, WORDS, isFilm, isText, picturesOf } from "./pictures";
import type { Run, Snapshot } from "./proof";
import { standingOf, toLookAt } from "./review";
import { Thumb } from "./Thumb";
import { Sheet } from "./WorkNow";

/** How many pictures that changed on their own the work page shows, after the large one. */
const GLANCE = 6;

const nameOf = (p: Shown) => [p.parts.screen, p.parts.state].filter(Boolean).join(" / ") || p.check;
const whereOf = (p: Shown) => [p.parts.viewport, p.parts.theme, isFilm(p.picture) && "film"].filter(Boolean).join(", ");

/** The pictures to look at: those changed on their own first, then the changes many share. */
function split(run: Run) {
  const all = picturesOf(run);
  const look = all.filter(toLookAt);
  const groups = changesOf(run, look, new Set());
  return { all, look, groups, alone: restOf(run, look, groups) };
}

/** The picture the page opens with, one a person can see at a glance: never a text. */
export function firstOf(run: Run, state: Snapshot): Shown | undefined {
  const { look, alone, groups } = split(run);
  const seen = (list: Shown[]) => list.filter((p) => !isText(p.picture));
  return firstPicture(seen(look), seen([...alone, ...groups.map((g) => g.members[0]!)]), askedOf(state));
}

/** The first changed picture, large: before beside after, or the one there is. */
export function First(props: { shown: Shown; run: Run; onOpen: (key: string) => void }) {
  const files = grantOf(() => props.run.id);
  const p = () => props.shown.picture;
  // A film shows the middle of the first moment that changed.
  const moment = (side: "before" | "after") => {
    const span = p().comparison?.moments[0]?.[side];
    return span && (span[0] + span[1]) / 2;
  };
  const side = (which: "before" | "after", path: () => string, word: () => string) => {
    const style = createMemo(() => largeStyle(p().comparison?.[`size_${which}`], p().comparison?.moments[0]?.box));
    return (
      <span class="wk-first-side" data-sized={style() ? "" : undefined}>
        <span class="wk-first-word">{word()}</span>
        <span class="wk-first-shot" style={style()}>
          <Show when={files()} fallback={<span class="blank" />}>
            {(files) => (
              <Show when={isFilm(p())} fallback={<img src={fileUrl(files(), path())} alt={`${word()}: ${nameOf(props.shown)}`} loading="lazy" />}>
                <Thumb shown={{ ...props.shown, picture: { ...p(), after: path() } }} files={files()} at={moment(which)} />
              </Show>
            )}
          </Show>
        </span>
      </span>
    );
  };
  return (
    <button type="button" class="wk-first" data-first data-glance={props.shown.key} title="Open the review on this picture" onClick={() => props.onOpen(props.shown.key)}>
      <span class="wk-first-sides" data-sides={p().before && p().after ? 2 : 1}>
        <Show when={p().before}>{(path) => side("before", path, () => (p().after ? "Before" : "Gone"))}</Show>
        <Show when={p().after}>{(path) => side("after", path, () => (p().before ? "After" : "New"))}</Show>
      </span>
      <span class="wk-first-name">
        <b>{nameOf(props.shown)}</b> <span>{whereOf(props.shown)}</span>
      </span>
    </button>
  );
}

/** What the work is for, and where each part of it stands. */
export function WhatFor(props: { asked: Asked; run: Run; state: Snapshot; onOpen: (key: string) => void }) {
  const pictures = createMemo(() => new Map(picturesOf(props.run).map((p) => [p.key, p])));
  // A person's looks right shows here at once, as on the pictures. One with nothing to look at
  // gets none, so it holds nothing.
  const stands = (part: AskedPart): PartStanding => {
    if (part.standing !== "waits") return part.standing;
    const shown = (part.pictures ?? []).flatMap((key) => pictures().get(key) ?? []).filter(toLookAt);
    return shown.length && shown.every((p) => standingOf(props.state, props.run, p) === "looks_right") ? "shown" : "waits";
  };
  return (
    <Sheet title="What it is for" class="wk-for" data={{ "data-asked": "" }}>
      <p class="wk-purpose">{props.asked.purpose}</p>
      <Show when={props.asked.parts.length}>
        <ul class="wk-parts">
          <For each={props.asked.parts}>
            {(part) => {
              const stand = createMemo(() => stands(part));
              const line = () => (
                <>
                  <span class="wk-part-text">
                    <b>{part.text}</b>
                    <Show when={part.why}>
                      <span>{part.why}</span>
                    </Show>
                  </span>
                  <Mark level={stand() === "shown" ? "quiet" : "normal"} tone={stand() === "shown" ? "ok" : "pen"} seed={part.text}>
                    {STANDS[stand()]}
                  </Mark>
                </>
              );
              return (
                <li data-part={stand()}>
                  <Show when={part.pictures?.[0]} fallback={<span class="wk-part">{line()}</span>}>
                    {(key) => (
                      <button type="button" class="wk-part" title="Open the picture that shows it" onClick={() => props.onOpen(key())}>
                        {line()}
                      </button>
                    )}
                  </Show>
                </li>
              );
            }}
          </For>
        </ul>
      </Show>
    </Sheet>
  );
}

/** The pictures after the first: the others that changed on their own, then each shared change. */
export function Rest(props: { run: Run; state: Snapshot; first: Shown | undefined; onReview: (picture?: string) => void }) {
  const files = grantOf(() => props.run.id);
  const parts = createMemo(() => split(props.run));
  const any = () => props.run.checks.some((c) => c.look);
  // A run that failed says why above; that it took no pictures is no news then.
  const empty = () => {
    if (props.run.state === "running") return "Pictures show here as checks take them.";
    return failedOf(props.run).length ? "" : "No pictures in this run.";
  };
  const alone = createMemo(() => {
    const first = props.first?.key;
    return parts().alone.filter((p) => p.key !== first);
  });
  // Those that did not change at all. A flaky one that did, or a film a moment late, is neither
  // the same nor a person's to look at.
  const same = () => parts().all.filter((p) => p.picture.change === "same").length;
  const calm = () => {
    const some = parts().all.length > same();
    const said = `No picture ${some ? "needs a look" : "changed"}${props.run.state === "running" ? " so far" : ""}.`;
    return same() ? `${said} ${same()} stayed the same.` : said;
  };
  /** How many pictures of a change the one its row opens answers for. */
  const one = (g: Change) => yesFor(props.state, props.run, g.members[0]!, g).length;
  // Said of it: one with an open note does not wait for a look, and does not look right either.
  const right = (p: Shown) => standingOf(props.state, props.run, p) === "looks_right";
  return (
    <Show
      when={any() && parts().look.length}
      fallback={
        <Show when={any() ? calm() : empty()}>
          {(words) => (
            <div class="bp-hatched wk-quiet" data-pictures data-empty>
              <section class="wk-sheet wk-in">
                <p class="wk-soft">{words()}</p>
              </section>
            </div>
          )}
        </Show>
      }
    >
      <Show when={alone().length || parts().groups.length}>
        <Sheet class="wk-pictures" data={{ "data-pictures": "" }} title="More pictures" end={same() ? `${same()} stayed the same` : undefined}>
          <Show when={alone().length}>
            <ul class="wk-plates" aria-label="Changed on their own">
              <For each={alone().slice(0, GLANCE)}>{(p) => <Plate shown={p} files={files() ?? ""} right={right(p)} onOpen={() => props.onReview(p.key)} />}</For>
            </ul>
            <Show when={alone().length > GLANCE}>
              <button type="button" class="wk-fold" onClick={() => props.onReview()}>
                <BreakLine seed="pictures">{alone().length - GLANCE} more in the review</BreakLine>
              </button>
            </Show>
          </Show>
          <Show when={parts().groups.length}>
            <ul class="wk-shared-changes" aria-label="Changes many pictures share">
              <For each={parts().groups}>
                {(g) => (
                  <li>
                    <button type="button" data-shared-change={g.key} data-glance={g.members[0]!.key} onClick={() => props.onReview(g.members[0]!.key)}>
                      <span class="wk-few" aria-hidden="true">
                        <For each={g.members.slice(0, 3)}>{(m) => <Thumb shown={m} files={files() ?? ""} />}</For>
                      </span>
                      <span class="wk-part-text">
                        <b>One look for {one(g) === 1 ? "1 picture" : `${one(g)} pictures`}</b>
                        <Show when={g.members.length - one(g)}>{(more) => <span>{more()} more with a note of {more() === 1 ? "its" : "their"} own.</span>}</Show>
                      </span>
                      <Show when={g.members.every(right)}>
                        <Mark level="quiet" tone="ok" seed={g.key}>
                          looks right
                        </Mark>
                      </Show>
                    </button>
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </Sheet>
      </Show>
    </Show>
  );
}

/** One picture on its plate: the picture small, its name, where it was taken, and its change. */
function Plate(props: { shown: Shown; files: string; right: boolean; onOpen: () => void }) {
  return (
    <li class="wk-plate">
      <button type="button" data-glance={props.shown.key} title={`${nameOf(props.shown)} ${whereOf(props.shown)}`.trim()} onClick={() => props.onOpen()}>
        <span class="wk-shot">
          <Thumb shown={props.shown} files={props.files} />
        </span>
        <span class="wk-plate-name">
          <b>{nameOf(props.shown)}</b>
          <span>{whereOf(props.shown)}</span>
        </span>
        <span class="wk-plate-mark">
          <Mark level={props.right ? "quiet" : "normal"} tone={props.right ? "ok" : "pen"} seed={props.shown.key}>
            {props.right ? "looks right" : WORDS[props.shown.picture.change].toLowerCase()}
          </Mark>
        </span>
      </button>
    </li>
  );
}
