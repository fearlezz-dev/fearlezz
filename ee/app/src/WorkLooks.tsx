// Every picture that waits for a look, by the run that shows it, when the run the page shows does
// not hold them all: a row per run, which opens the review on its first one. So nobody opens run
// after run to find what they are asked.

import { For } from "solid-js";
import { Mark } from "./parts/Mark";
import type { Run } from "./proof";
import { type Looks, jobOf, roundOf } from "./rounds";

const pictures = (n: number) => `${n} ${n === 1 ? "picture" : "pictures"}`;

/** What the looks show, by the screens they are of: the first two, and how many more. */
function shows(looks: Looks): string {
  const screens = [...new Set(looks.pictures.map((p) => p.parts.screen || p.check))];
  const more = screens.length - 2;
  return more > 0 ? `${screens.slice(0, 2).join(", ")} and ${more} more` : screens.join(", ");
}

/** How many pictures wait in all, and in how many runs. */
export const looksSaid = (looks: Looks[]) =>
  `${pictures(looks.reduce((n, l) => n + l.pictures.length, 0))} to look at${looks.length > 1 ? `, in ${looks.length} runs` : ""}`;

export function LookList(props: { looks: Looks[]; runs: Run[]; onLook: (looks: Looks) => void }) {
  return (
    <ul class="wk-parts wk-looks" aria-label="Runs with pictures to look at" data-looks>
      <For each={props.looks}>
        {(l) => (
          <li>
            <button type="button" class="wk-part" data-looks-of={l.run.id} title="Open the review on the first of them" onClick={() => props.onLook(l)}>
              <span class="wk-part-text">
                <b>{jobOf(l.run)}</b>
                <span>
                  Round {roundOf(props.runs, l.run.head)}: {shows(l)}
                </span>
              </span>
              <Mark level="strong" seed={l.run.id}>
                {l.pictures.length} to look at
              </Mark>
            </button>
          </li>
        )}
      </For>
    </ul>
  );
}
