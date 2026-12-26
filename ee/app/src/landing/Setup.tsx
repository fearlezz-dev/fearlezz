// How to start: the instruction a developer gives their coding agent, with a button that copies
// it. When the browser refuses, the instruction is selected so it can be copied by hand, and the
// page says so only when it really is. The bug that got past a test further up sits on the
// instruction, and copying it puts a glass over the bug.

import { For, createSignal, onCleanup } from "solid-js";
import { Sketch } from "../draw/Sketch";
import { box } from "../draw/pencil";
import { Button } from "../parts/Button";
import { Bug } from "./Bug";

/** The guide to setting Fearlezz up in a repository. */
export const SETUP_GUIDE = "https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md";

/** The line a developer pastes into their coding agent to set Fearlezz up. */
const SETUP_LINE = `Read ${SETUP_GUIDE} and set up Fearlezz in this repository.`;

type Copied = "no" | "yes" | "selected" | "refused";

/** What the page says of a copy. */
const SAID: Record<Copied, string> = {
  no: "",
  yes: "Copied",
  selected: "Copy the selected instruction with your browser’s Copy command.",
  refused: "Copy the instruction with your browser’s Copy command.",
};

export function Setup() {
  return (
    <section id="setup" class="l-part l-setup l-blue l-sheet" aria-labelledby="l-setup-title">
      <div class="l-lead">
        <h2 id="l-setup-title">Give your agent the checks you already trust.</h2>
        <p class="l-say">
          Your agent runs your project’s checks as it works and sees what to fix. CI verifies the commit independently. Open the proof from your pull request to decide what’s ready.
        </p>
      </div>
      <h3>Give your coding agent this instruction</h3>
      <Instruction />
      <div class="l-more">
        <a href={SETUP_GUIDE}>Read the setup guide</a>
        <p>Local and CI checks are open source. The optional hosted proof page lets you compare changes and leave notes on screenshots and recordings.</p>
      </div>
      <ul class="l-systems" aria-label="Runs on">
        <For each={["Linux", "macOS", "Windows through WSL"]}>{(system) => <li>{system}</li>}</For>
      </ul>
    </section>
  );
}

function Instruction() {
  let line!: HTMLElement;
  const [copied, setCopied] = createSignal<Copied>("no");
  const [caught, setCaught] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Counts the presses, so only the last one says how it went. */
  let presses = 0;
  onCleanup(() => {
    presses++;
    clearTimeout(timer);
  });
  const select = (): Copied => {
    const selection = getSelection();
    selection?.selectAllChildren(line);
    return selection?.toString().trim() === SETUP_LINE ? "selected" : "refused";
  };
  /** Whether the browser took the line; it has no clipboard at all on an insecure address. */
  const writes = async () => {
    try {
      await navigator.clipboard.writeText(SETUP_LINE);
      return true;
    } catch {
      return false;
    }
  };
  const copy = async () => {
    const press = ++presses;
    clearTimeout(timer);
    setCopied("no");
    const went = await writes();
    // Empty for a moment, so a reader hears the same words again.
    await new Promise((done) => setTimeout(done, 60));
    if (press !== presses) return;
    if (!went) {
      setCopied(select());
      return;
    }
    setCopied("yes");
    setCaught(true);
    timer = setTimeout(() => setCopied("no"), 2200);
  };
  const byHand = () => copied() === "selected" || copied() === "refused";
  return (
    <>
      <div class="l-paste" data-framed>
        <Sketch seed="paste" draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 10), width: 1.8, color: "var(--ink)" }] }]} />
        <span class="l-sits" data-bug={caught() ? "caught" : "loose"}>
          <Bug caught={caught()} />
        </span>
        <code ref={line} data-setup-line>
          {SETUP_LINE}
        </code>
        <Button kind="filled" seed="copy instruction" onClick={copy} data-copy-setup>
          {copied() === "yes" ? "Copied" : "Copy instruction"}
        </Button>
      </div>
      <p role="status" class={byHand() ? "l-by-hand" : "visually-hidden"} data-copy-said>
        {SAID[copied()]}
      </p>
    </>
  );
}
