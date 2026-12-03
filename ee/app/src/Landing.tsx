// The landing page, for anyone not signed in. A full height header holds one scene of fixed size
// that tells the whole story in six steps (`scene.ts`): you see what your agents do, and their
// work comes back proved. Below it only how to start and a way to sign in. Its classes start
// with `l-`.

import { For, type JSX, Match, Show, Switch, createResource, createSignal, onCleanup, onMount } from "solid-js";
import { ago } from "./ago";
import { ChangeMark } from "./parts/ChangeMark";
import { Card } from "./parts/Card";
import { CheckBox } from "./parts/CheckBox";
import { Button, LinkButton } from "./parts/Button";
import { Mark } from "./parts/Mark";
import { Stamp } from "./parts/Stamp";
import "./parts/drawing.css";
import "./parts/conventions.css";
import { Icon } from "./icons";
import type { Health } from "./proof";
import { STEPS, STEP_MS, STILL, type Step, after, reached } from "./scene";
import "./landing.css";

/** The line a developer pastes into their coding agent to set Fearlezz up. */
export const SETUP_LINE = "Read https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md and set up Fearlezz in this repository.";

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

export function Landing() {
  const [showcase] = createResource(showcaseOf);
  const still = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  const [step, setStep] = createSignal<Step>(still ? STILL : STEPS[0]);
  onMount(() => {
    if (still) return;
    const timer = setInterval(() => setStep(after), STEP_MS);
    onCleanup(() => clearInterval(timer));
  });
  return (
    <div class="bp-drawing l-page">
      <header class="l-head">
        <div class="bp-band l-band">
          <span class="bp-brand">Fearlezz</span>
          <span class="bp-band-end">
            <LinkButton kind="text" href={SIGN_IN} data-sign-in>
              Sign in
            </LinkButton>
          </span>
        </div>
        <div class="l-stage">
          <h1 class="l-title">
            <span>See what your agents do.</span> <span>Get their work back proved.</span>
          </h1>
          <Scene step={step()} />
        </div>
      </header>
      <main class="l-below">
        <section class="l-start" aria-labelledby="l-start-title">
          <h2 id="l-start-title">Start with one paste</h2>
          <p>Give this line to your coding agent.</p>
          <SetupLine />
          <p class="l-or">
            Set up already? <LinkButton kind="outline" href={SIGN_IN} data-sign-in>
              Sign in with GitHub
            </LinkButton>
          </p>
        </section>
      </main>
      <Foot showcase={showcase() ?? null} />
    </div>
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
          <a href="https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md">Guide</a>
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

/** What each step is called on the rail under the scene. */
const NAMES: Record<Step, string> = {
  work: "Agents work",
  ask: "Ask one",
  prove: "It proves",
  changed: "What changed",
  needs: "Needs you",
  merge: "Merged",
};

/** One agent on the scene's board: its name and its latest words at each step. */
type Agent = { name: string; words: (step: Step) => string; tone: (step: Step) => "ok" | "pen" | "soft" };

const AGENTS: Agent[] = [
  {
    name: "Profile save",
    words: (s) =>
      ({ work: "Moving Save into the form", ask: "Answering you", prove: "Proving its work", changed: "1 screen changed", needs: "Needs you", merge: "Merged" })[s],
    tone: (s) => (s === "merge" ? "soft" : s === "needs" ? "pen" : "ok"),
  },
  { name: "Search index", words: (s) => (reached(s, "prove") ? "Tests pass, 2 left" : "Writing failing tests"), tone: () => "ok" },
  { name: "Release notes", words: (s) => (reached(s, "changed") ? "Waits on CI" : "Drafting 2.4"), tone: (s) => (reached(s, "changed") ? "soft" : "ok") },
];

/** The story played on a loop: a board of agents and, beside it, what the first one does at
 * each step. It never changes size, so nothing on the page moves. */
function Scene(props: { step: Step }) {
  const s = () => props.step;
  return (
    <figure class="l-scene" data-scene data-step={s()} aria-label="Agents at work on a board; one is asked, proves its work, shows what changed, needs you, and merges">
      <div class="l-window" aria-hidden="true">
        <div class="l-window-band">
          <span class="l-window-brand">Fearlezz</span>
          <span class="l-window-page">Board</span>
          <Key on={s() === "ask"} label="S" />
          <Key on={s() === "merge"} label="Enter" />
        </div>
        <div class="l-window-body">
          <ul class="l-board">
            <For each={AGENTS}>
              {(agent, i) => (
                <li class={`l-agent ${i() === 0 && reached(s(), "ask") && s() !== "merge" ? "l-current" : ""}`}>
                  <i class={`l-square l-${agent.tone(s())}`} />
                  <b>{agent.name}</b>
                  <Show when={i() === 0 && s() === "needs"} fallback={<span class="l-words">{agent.words(s())}</span>}>
                    <Mark level="strong" seed="needs you">
                      needs you
                    </Mark>
                  </Show>
                </li>
              )}
            </For>
          </ul>
          <div class="l-detail">
            <Switch>
              <Match when={s() === "work"}>
                <Panel step="work" title="Profile save">
                  <ol class="l-log">
                    <li>Read the profile form</li>
                    <li>Moved Save into the form</li>
                    <li class="l-now">Running its checks</li>
                  </ol>
                </Panel>
              </Match>
              <Match when={s() === "ask"}>
                <Panel step="ask" title="Status from Profile save">
                  <dl class="l-status">
                    <dt>Doing</dt>
                    <dd>Moving Save into the form</dd>
                    <dt>Next</dt>
                    <dd>Prove it, then show you</dd>
                  </dl>
                </Panel>
              </Match>
              <Match when={s() === "prove"}>
                <Panel step="prove" title="Proof">
                  <ul class="l-checks">
                    <For each={["fmt", "clippy", "214 tests", "fails on main first", "screens"]}>
                      {(check, i) => (
                        <li style={{ "--n": String(i()) }}>
                          <CheckBox checked seed="landing tick">
                            {check}
                          </CheckBox>
                        </li>
                      )}
                    </For>
                  </ul>
                </Panel>
              </Match>
              <Match when={s() === "changed"}>
                <Panel step="changed" title="1 screen changed">
                  <Pair marked />
                </Panel>
              </Match>
              <Match when={s() === "needs"}>
                <div class="l-panel" data-in="needs">
                  <Card level="needs" title="Looks right?" seed="landing needs you">
                    <Pair marked />
                    <div class="l-ask">
                      <Button kind="filled" keyHint="Enter" tabIndex={-1} seed="landing accept">
                        Accept
                      </Button>
                    </div>
                  </Card>
                </div>
              </Match>
              <Match when={s() === "merge"}>
                <Panel step="merge" title="Profile save">
                  <div class="l-merged">
                    <Pair />
                    <Stamp seed="merged">Accepted, merged</Stamp>
                  </div>
                </Panel>
              </Match>
            </Switch>
          </div>
        </div>
      </div>
      <figcaption>
        <ol class="l-rail">
          <For each={STEPS}>
            {(step, i) => (
              <li class={step === s() ? "l-on" : reached(s(), step) ? "l-done" : ""} aria-current={step === s() ? "step" : undefined}>
                <span class="l-n">{i() + 1}</span>
                <span class="l-name">{NAMES[step]}</span>
              </li>
            )}
          </For>
        </ol>
      </figcaption>
    </figure>
  );
}

/** One step's sheet in the scene: its title strip and what it shows. */
function Panel(props: { step: Step; title: string; children: JSX.Element }) {
  return (
    <div class="l-panel" data-in={props.step}>
      <Card level="normal" title={props.title}>
        <div class="l-panel-body">{props.children}</div>
      </Card>
    </div>
  );
}

/** A key on the scene's band, pressed while `on`. */
function Key(props: { on: boolean; label: string }) {
  return <kbd class={`l-key ${props.on ? "l-pressed" : ""}`}>{props.label}</kbd>;
}

/** A screen on main and the same screen with the change: a form whose Save moved into it. */
function Pair(props: { marked?: boolean }) {
  return (
    <div class="l-pair">
      <Screen side="main" />
      <Screen side="change" marked={props.marked} />
    </div>
  );
}

function Screen(props: { side: "main" | "change"; marked?: boolean | undefined }) {
  return (
    <div class="l-screen">
      <span class="l-side">{props.side === "main" ? "main" : "this change"}</span>
      <div class={`l-plate l-${props.side}`}>
        <i class="l-line l-wide" />
        <i class="l-input" />
        <i class="l-input" />
        <i class="l-save" />
        <Show when={props.marked}>
          <ChangeMark region={{ x: 0.05, y: 0.45, w: 0.38, h: 0.24 }} seed="landing change" />
        </Show>
      </div>
    </div>
  );
}
