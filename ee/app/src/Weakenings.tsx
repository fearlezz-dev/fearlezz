// What the change weakens about the proof its base branch requires: a sheet with each weakened
// part on a row, each way it weakened, and on request its part of the config on the base and on
// the head. The accept itself is asked in what needs the person now (`WorkNow`); once given, the
// strip says who gave it.

import { For, Show, createSignal } from "solid-js";
import { ago } from "./ago";
import { DiffLines } from "./DiffLines";
import { Button } from "./parts/Button";
import { Mark } from "./parts/Mark";
import type { Review, Weakening } from "./proof";
import { Sheet } from "./WorkNow";

export function Weakenings(props: { review: Review }) {
  return (
    <Sheet
      class="wk-weakenings"
      data={{ "data-weakenings": "", "data-accepted": String(!!props.review.accept) }}
      title="Weaker proof"
      end={
        <Show when={props.review.accept} fallback={`${props.review.weakened.length} ${props.review.weakened.length === 1 ? "part" : "parts"}`}>
          {(a) => (
            <span title={ago(Date.now() / 1000 - a().at)}>
              <Mark level="strong" tone="ok" seed="accepted">
                accepted by {a().by}
              </Mark>
            </span>
          )}
        </Show>
      }
    >
      <ul class="wk-weakened">
        <For each={props.review.weakened}>{(w) => <WeakeningRow weakening={w} />}</For>
      </ul>
    </Sheet>
  );
}

/** One weakened part: its name and each way it weakened, and on request the change itself,
 * its part of the config on the base and on the head, and why it waits for a person. */
function WeakeningRow(props: { weakening: Weakening }) {
  const [open, setOpen] = createSignal(false);
  const w = () => props.weakening;
  const name = () => {
    const weakening = w();
    return "check" in weakening ? weakening.check : weakening.setting;
  };
  const shown = () => w().was != null || w().now != null;
  return (
    <li data-weakening data-open={String(open())}>
      <div class="wk-weakening">
        <code class="wk-check">{name()}</code>
        <span class="wk-hows">
          <For each={w().hows}>
            {(how, i) => (
              <span data-how>
                {how.replace(/^it /, "")}
                {i() < w().hows.length - 1 ? ", " : ""}
              </span>
            )}
          </For>
        </span>
        <Show when={shown()}>
          <Button kind="text" data-show-change aria-expanded={open()} onClick={() => setOpen(!open())}>
            {open() ? "Hide change" : "Show change"}
          </Button>
        </Show>
      </div>
      <Show when={open()}>
        <div class="wk-change">
          <DiffLines was={w().was} now={w().now} />
          <p class="wk-soft">Fearlezz can't tell whether this proves as much as before. Accept only if it does.</p>
        </div>
      </Show>
    </li>
  );
}
