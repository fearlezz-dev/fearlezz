// What the work is for, in the agent's words from its pull request's description, and where each
// part of it stands on the newest head. The words are anyone's who may edit the description, so
// they show as plain text, and each part names the tests and pictures it leans on beside what
// those showed.

import { For, type JSX, Show } from "solid-js";
import { standsAs } from "./asked";
import { Mark } from "./parts/Mark";
import { picturesOf } from "./pictures";
import type { AskedShown, AskedShownPart, Run } from "./proof";
import { short } from "./short";
import { Sheet } from "./WorkNow";

export function WhatFor(props: {
  asked: AskedShown;
  run: Run;
  /** Whether the person looking can give the look a part waits for. */
  mine: boolean;
  onOpen: (key: string) => void;
}) {
  // The first picture of a part that the run shown has: another leg's opens from its own run, and
  // a part never stands on a local run's.
  const opens = (part: AskedShownPart) => {
    const here = new Set(picturesOf(props.run).map((p) => p.key));
    return props.run.source.kind === "ci" && props.asked.head === props.run.head ? part.pictures?.find((key) => here.has(key)) : undefined;
  };
  return (
    <Sheet title="What it is for" class="wk-for" data={{ "data-asked": "", "aria-label": "What it is for" }}>
      <p class="wk-purpose">{props.asked.purpose}</p>
      <Show when={props.asked.parts?.length && props.asked.head !== props.run.head}>
        <p class="wk-soft" data-asked-head>
          Where each part stands is of {short(props.asked.head)}, the newest commit.
        </p>
      </Show>
      <Show when={props.asked.parts?.length}>
        <ul class="wk-parts">
          <For each={props.asked.parts}>
            {(part) => (
              <li data-part={part.stands?.standing ?? "dropped"}>
                <Show when={opens(part)} fallback={<span class="wk-part">{line(part, props.mine)}</span>}>
                  {(key) => (
                    <button type="button" class="wk-part" title="Open the picture that shows it" onClick={() => props.onOpen(key())}>
                      {line(part, props.mine)}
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

function line(part: AskedShownPart, mine: boolean): JSX.Element {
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
        <For each={part.stands?.links}>
          {/* Read where it is drawn: an event changes a link in place. */}
          {(on) => (
            <span>
              <code>{on.link.name ? `${on.link.check}: ${on.link.name}` : on.link.check}</code>: {on.why}
            </span>
          )}
        </For>
      </span>
      <Mark level={!stand || stand === "shown" ? "quiet" : "normal"} tone={stand === "shown" ? "ok" : "pen"} seed={part.text}>
        {stand ? standsAs(stand, mine) : "dropped"}
      </Mark>
    </>
  );
}
