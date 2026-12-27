// What the proof leaves open though it can still pass, once for the whole proof, in the proof
// model's words, as the terminal and the job summary say it. It only tells: nothing here waits
// for a person or holds the work.

import { For, Show } from "solid-js";
import { worded } from "./limits";
import { type Item, UNSHOWN_HEAD } from "./proof";
import { Sheet } from "./WorkNow";
import { sentence, stopped } from "./words";

export function Unshown(props: { items: Item[] }) {
  return (
    <Sheet title={UNSHOWN_HEAD} data={{ "data-unshown": "", "aria-label": UNSHOWN_HEAD }}>
      <ul class="wk-limits">
        <For each={props.items}>
          {(item) => (
            <li>
              <p class="wk-limit">
                <Words text={sentence(item.what)} />
              </p>
              <p class="wk-soft">
                <Words text={sentence(item.why)} />
              </p>
              <p class="wk-limit-fix">
                <b>To show it:</b> <Words text={stopped(item.fix)} />
              </p>
            </li>
          )}
        </For>
      </ul>
    </Sheet>
  );
}

function Words(props: { text: string }) {
  return (
    <For each={worded(props.text)}>
      {(part) => (
        <Show when={part.code} fallback={part.text}>
          <code>{part.text}</code>
        </Show>
      )}
    </For>
  );
}
