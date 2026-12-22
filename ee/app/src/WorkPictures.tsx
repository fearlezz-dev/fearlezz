// A run's pictures on the work page: a sheet with how many changed, are new, are gone and stayed
// the same on its strip, and a glance at the first ones on plates, each with its name, viewport
// and theme and a mark for its kind of change. A plate opens the review on its picture; the
// Review button in what needs the person now opens it on what waits. Before there are any, a
// quiet sheet says what to expect.

import { For, Show } from "solid-js";
import { failedOf } from "./Failures";
import { grantOf } from "./grant";
import { BreakLine } from "./parts/BreakLine";
import { Mark } from "./parts/Mark";
import { type Shown, WORDS, counts, isText, picturesOf } from "./pictures";
import type { PictureChange, Run, Snapshot } from "./proof";
import { Thumb } from "./Thumb";
import { Sheet } from "./WorkNow";

/** How many pictures the work page shows at a glance. */
const GLANCE = 6;

/** The kinds of change a person looks at get the pen; the rest a quiet mark. */
const QUIET: PictureChange[] = ["same", "timing"];

export function Pictures(props: { run: Run; state: Snapshot; onReview: (picture?: string) => void }) {
  const pictures = () => picturesOf(props.run);
  const any = () => props.run.checks.some((c) => c.look);
  // A run that failed says why above; that it took no pictures is no news then.
  const empty = () => {
    if (props.run.state === "running") return "Pictures show here as checks take them.";
    return failedOf(props.run).length ? "" : "No pictures in this run.";
  };
  const glance = () => pictures().filter((p) => !isText(p.picture)).slice(0, GLANCE);
  const more = () => pictures().length - glance().length;
  const files = grantOf(() => props.run.id);
  return (
    <Show
      when={any()}
      fallback={
        <Show when={empty()}>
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
      <Sheet
        class="wk-pictures"
        data={{ "data-pictures": "" }}
        title="Pictures"
        end={
          <span class="wk-counts" aria-label="Pictures by change">
            <For each={counts(pictures())}>
              {(c, i) => (
                <span data-count={c.change}>
                  {i() ? " · " : ""}
                  <b>{c.n}</b> {WORDS[c.change].toLowerCase()}
                </span>
              )}
            </For>
          </span>
        }
      >
        <ul class="wk-plates" aria-label="Some of the pictures">
          <For each={glance()}>{(p) => <Plate shown={p} files={files() ?? ""} onOpen={() => props.onReview(p.key)} />}</For>
        </ul>
        <Show when={more() > 0}>
          <button type="button" class="wk-fold" onClick={() => props.onReview()}>
            <BreakLine seed="pictures">{more()} more in the review</BreakLine>
          </button>
        </Show>
      </Sheet>
    </Show>
  );
}

/** One picture on its plate: the picture small, its name, where it was taken, and its change. */
function Plate(props: { shown: Shown; files: string; onOpen: () => void }) {
  const p = () => props.shown.parts;
  const name = () => [p().screen, p().state].filter(Boolean).join(" / ") || props.shown.check;
  const where = () => [p().viewport, p().theme].filter(Boolean).join(" ");
  const change = () => props.shown.picture.change;
  return (
    <li class="wk-plate">
      <button type="button" data-glance={props.shown.key} title={`${name()} ${where()}`.trim()} onClick={() => props.onOpen()}>
        <span class="wk-shot">
          <Thumb shown={props.shown} files={props.files} />
        </span>
        <span class="wk-plate-name">
          <b>{name()}</b>
          <span>{where()}</span>
        </span>
        <span class="wk-plate-mark">
          <Mark level={QUIET.includes(change()) ? "quiet" : "normal"} seed={props.shown.key}>
            {WORDS[change()].toLowerCase()}
          </Mark>
        </span>
      </button>
    </li>
  );
}
