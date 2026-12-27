// What the work is for, in the agent's words from its pull request's description, and where each
// part of it stands on the newest head. The words are anyone's who may edit the description, so
// they show as plain text, and each part names the tests and pictures it leans on beside what
// those showed. Until CI starts on that head nothing could show anything, a local run being the
// agent's word, so it is the words alone.

import { For, type JSX, Show } from "solid-js";
import { opens, standsAs } from "./asked";
import { Mark } from "./parts/Mark";
import type { AskedShown, AskedShownPart, Run } from "./proof";
import { short } from "./short";
import { Sheet } from "./WorkNow";

export function WhatFor(props: {
  asked: AskedShown;
  /** The run shown; none until CI starts on the head the parts stand on. */
  run?: Run | undefined;
  /** Whether the person looking can give the look a part waits for. */
  mine?: boolean;
  onOpen?: (key: string) => void;
}) {
  return (
    <Sheet title="What it is for" class="wk-for" data={{ "data-asked": "", "aria-label": "What it is for" }}>
      <p class="wk-purpose">{props.asked.purpose}</p>
      <Show when={props.run && props.asked.parts?.length && props.asked.head !== props.run.head}>
        <p class="wk-soft" data-asked-head>
          Where each part stands is of commit {short(props.asked.head)}, not of the one shown here.
        </p>
      </Show>
      <Show when={props.asked.parts?.length}>
        <ul class="wk-parts">
          <For each={props.asked.parts}>
            {(part) => (
              <li data-part={!part.stands ? "dropped" : props.run ? part.stands.standing : "asked"}>
                <Show when={props.run && opens(part, props.run, props.asked.head)} fallback={<span class="wk-part">{line(part, !!props.run, !!props.mine)}</span>}>
                  {(key) => (
                    <button type="button" class="wk-part" title="Open its picture" onClick={() => props.onOpen?.(key())}>
                      {line(part, true, !!props.mine)}
                    </button>
                  )}
                </Show>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </Sheet>
  );
}

/** A part in its words and, once CI `ran` on its head, where it stands and what its links showed. */
function line(part: AskedShownPart, ran: boolean, mine: boolean): JSX.Element {
  const stand = part.stands?.standing;
  return (
    <>
      <span class="wk-part-text">
        <Show when={stand} fallback={<s>{part.text}</s>}>
          <b>{part.text}</b>
        </Show>
        <For each={part.was}>{(was) => <span>It said before: {was}</span>}</For>
        <Show when={part.dropped != null}>
          <span>{part.dropped || "No reason given."}</span>
        </Show>
        <For each={ran ? part.stands?.links : undefined}>
          {/* Read where it is drawn: an event changes a link in place. */}
          {(on) => (
            <span>
              <code>{on.link.name ? `${on.link.check}: ${on.link.name}` : on.link.check}</code>: {on.why}
            </span>
          )}
        </For>
      </span>
      <Show when={ran || !stand}>
        <Mark level={!stand || stand === "shown" ? "quiet" : "normal"} tone={stand === "shown" ? "ok" : "pen"} seed={part.text}>
          {stand ? standsAs(stand, mine) : "dropped"}
        </Mark>
      </Show>
    </>
  );
}
