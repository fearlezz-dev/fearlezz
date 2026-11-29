// The landing page, for anyone not signed in: what Fearlezz does, shown as it happens (an agent's
// change proved, its screen compared with main, a person's note answered), then the host's own
// proof, live: the newest proven screens of the repository it shows and how its checks hold up.
// Its demonstrations of each part live in `Demos.tsx`. Its classes start with `l-`, apart from
// the review pages' own.

import { For, Show, createResource, createSignal, onCleanup, onMount } from "solid-js";
import { took } from "./checks";
import { HowItWorks, MockScreen, Rules } from "./Demos";
import { Icon } from "./icons";
import type { Health } from "./proof";
import "./landing.css";

/** The line a developer pastes into their coding agent to set Fearlezz up. */
export const SETUP_LINE = "Read https://github.com/fearlezz-dev/fearlezz/blob/main/SETUP.md and set up Fearlezz in this repository.";

/** What the host shows of its own proof: the repository, where its showcase pictures load
 * from, and how its checks hold up; none when it shows nothing. */
export type Showcase = { repository: string; files: string; health: Health | null };

/** The screens of the host's own proof the page shows, by their showcase names. */
const SCREENS = [
  { name: "ee-page-look/desktop/work/waits-for-you/light", label: "A change waiting for a look" },
  { name: "ee-page-look/desktop/work/strip-of-runs/light", label: "One screen across every push" },
  { name: "ee-page-look/desktop/repository/works/light", label: "Every branch of a repository" },
];

async function showcaseOf(): Promise<Showcase | null> {
  try {
    const answer = await fetch("/api/v2/landing", { credentials: "same-origin" });
    return answer.ok ? ((await answer.json()) as Showcase) : null;
  } catch {
    return null;
  }
}

/** The steps the stage plays, in order; the last is what a still shows. */
const STEPS = ["edit", "fmt", "tests", "look", "note", "fixed", "right"] as const;
type Step = (typeof STEPS)[number];
const at = (now: Step, step: Step) => STEPS.indexOf(now) >= STEPS.indexOf(step);

/** Which of the three parts of the story a step of the stage plays; at its end all are done. */
const partOf = (step: Step) => (step === "edit" ? 0 : step === "right" ? 3 : at(step, "look") ? 2 : 1);

const PARTS = [
  { title: "The agent changes the code", body: "On its own branch. Fearlezz keeps a journal of every check it ran and what came of it." },
  { title: "Fearlezz proves it", body: "Every check your project declares, rerun only when what it reads changes. A fix has to fail its test on main first." },
  { title: "You look once", body: "Each changed screen sits beside main. Say it looks right, or draw on it and the agent fixes it." },
];

export function Landing() {
  const [showcase] = createResource(showcaseOf);
  const still = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  const [step, setStep] = createSignal<Step>(still ? "right" : "edit");
  onMount(() => {
    if (still) return;
    let i = 0;
    // Two extra beats hold the end before the loop starts over.
    const tick = setInterval(() => {
      i = (i + 1) % (STEPS.length + 2);
      setStep(STEPS[Math.min(i, STEPS.length - 1)]!);
    }, 1500);
    onCleanup(() => clearInterval(tick));
  });
  return (
    <div class="l-page">
      <section class="l-hero">
        <div class="l-pitch">
          <h1>Your coding agent shows its work.</h1>
          <p class="l-lede">
            Fearlezz runs your project's checks while the agent works, records every screen before and after the change, and gives you one page to review
            it.
          </p>
          <div class="l-actions">
            <CopySetup />
            <a class="l-button l-plain" href="/login?next=%2F" data-sign-in>
              Sign in with GitHub
            </a>
          </div>
          <p class="l-fine">Free and open source on your machine. Works with Claude Code, Codex and Cursor.</p>
        </div>
        <Stage step={step()} />
      </section>

      <ol class="l-rail" aria-label="How a change gets proved" data-part={partOf(step())}>
        <For each={PARTS}>
          {(part, i) => (
            <li class={i() < partOf(step()) ? "l-done" : i() === partOf(step()) ? "l-now" : "l-later"}>
              <span class="l-tick" aria-hidden="true" />
              <h2>{part.title}</h2>
              <p>{part.body}</p>
            </li>
          )}
        </For>
      </ol>

      <HowItWorks />

      <Show when={showcase()}>{(s) => <Live showcase={s()} />}</Show>

      <Rules />

      <section class="l-start" aria-labelledby="l-start-title">
        <h2 id="l-start-title">Start with one paste</h2>
        <p>Give this line to your coding agent. It installs Fearlezz, asks you only what the repository cannot answer, and writes the setup.</p>
        <div class="l-setup">
          <code>
            <span class="l-prompt" aria-hidden="true">
              &gt;
            </span>{" "}
            {SETUP_LINE}
          </code>
          <CopySetup compact />
        </div>
      </section>
    </div>
  );
}

/** Copies the setup line, and says so. */
function CopySetup(props: { compact?: boolean }) {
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
      // Without the clipboard the line stays on the page to select.
    }
  };
  return (
    <button type="button" class={props.compact ? "l-button l-copy" : "l-button l-primary"} onClick={copy} data-copy-setup>
      <Icon name={copied() ? "check" : "share"} size={15} />
      {copied() ? "Copied" : props.compact ? "Copy" : "Copy the setup line"}
    </button>
  );
}

/** A change proved and reviewed, played on a loop: the review of its screen in the back, the
 * agent's run in front. Without motion it shows where it ends. */
function Stage(props: { step: Step }) {
  const s = () => props.step;
  return (
    <figure class="l-stage" data-step={s()} aria-label="An agent's change proved by Fearlezz and reviewed by a person">
      <div class="l-review" aria-hidden="true">
        <div class="l-review-head">
          <span class={`l-dot ${at(s(), "right") ? "l-ok" : at(s(), "look") ? "l-wait" : "l-run"}`} />
          <span class="l-review-title">feat: save the profile in one step</span>
          <span class="l-branch">feat/profile-save</span>
        </div>
        <div class="l-pair">
          <div class="l-side">
            <span class="l-side-name">main</span>
            <div class="l-shot">
              <MockScreen after={false} />
            </div>
          </div>
          <div class="l-side">
            <span class="l-side-name">this change</span>
            <div class="l-shot">
              <MockScreen after fixed={at(s(), "fixed")} />
              <Show when={at(s(), "look") && !at(s(), "fixed")}>
                <span class="l-changed" />
              </Show>
              <span class={`l-stage-cursor ${at(s(), "look") && !at(s(), "fixed") ? "l-on" : ""}`} aria-hidden="true">
                <svg viewBox="0 0 16 16" width="18" height="18">
                  <path d="M2 1l11 7-5 1-2 5z" />
                </svg>
              </span>
              <Show when={at(s(), "note") && !at(s(), "fixed")}>
                <span class="l-note">The save button sits too close</span>
              </Show>
            </div>
          </div>
        </div>
        <div class="l-verdict">
          <Show
            when={at(s(), "right")}
            fallback={<span class="l-waiting">{at(s(), "look") ? "1 screen changed. Look at it." : "Waiting for the proof"}</span>}
          >
            <span class="l-looks-right">
              <Icon name="check" size={15} /> Looks right
            </span>
          </Show>
        </div>
      </div>
      <div class="l-term" aria-hidden="true">
        <p>
          <span class="l-prompt">$</span> fearlezz run
        </p>
        <Show when={at(s(), "fmt")}>
          <p>
            <span class="l-w-ok">passed</span> fmt <span class="l-dim">0.4 s</span>
          </p>
          <p>
            <span class="l-w-ok">reused</span> clippy <span class="l-dim">same inputs</span>
          </p>
        </Show>
        <Show when={at(s(), "tests")}>
          <p>
            <span class="l-w-ok">passed</span> tests <span class="l-dim">214 tests, 38 s</span>
          </p>
          <p class="l-dim">red before green: fails on main, passes here</p>
        </Show>
        <Show when={at(s(), "look")}>
          <p>
            <span class="l-w-look">look</span> profile/desktop <span class="l-dim">changed</span>
          </p>
        </Show>
        <Show when={at(s(), "fixed")}>
          <p class="l-gap">
            <span class="l-prompt">$</span> fearlezz --notes
          </p>
          <p class="l-dim">1 note: "The save button sits too close"</p>
          <p>
            <span class="l-w-ok">passed</span> look <span class="l-dim">after the fix</span>
          </p>
        </Show>
        <p class="l-next">{at(s(), "right") ? "next: all proof is in: ready to merge" : at(s(), "look") ? "next: a person looks at 1 changed screen" : "next: running"}</p>
      </div>
    </figure>
  );
}

/** The host's own proof, live: the newest proven screens of its repository and how its checks
 * hold up over its latest runs. */
function Live(props: { showcase: Showcase }) {
  const base = () => `${props.showcase.files}/showcase/${props.showcase.repository}/`;
  const health = () => props.showcase.health;
  const checks = () => (health()?.checks ?? []).slice(0, 6);
  const longest = () => Math.max(1, ...checks().map((c) => c.median));
  return (
    <section class="l-live" aria-labelledby="l-live-title">
      <div class="l-live-head">
        <h2 id="l-live-title">This site is proved by Fearlezz</h2>
        <p>
          <span class="l-pulse" aria-hidden="true" />
          The screens below are from the newest proven push to <a href={`https://github.com/${props.showcase.repository}`}>{props.showcase.repository}</a>.
          When the site changes, they change.
        </p>
      </div>
      <div class="l-screens">
        <For each={SCREENS}>
          {(screen, i) => (
            <figure class={i() === 0 ? "l-screen l-lead" : "l-screen"}>
              <div class="l-frame">
                <img src={`${base()}${screen.name}`} alt={screen.label} loading="lazy" decoding="async" />
              </div>
              <figcaption>{screen.label}</figcaption>
            </figure>
          )}
        </For>
      </div>
      <Show when={health()?.runs && checks().length > 0}>
        <div class="l-health">
          <h3>
            Its checks over the last {health()!.runs} runs
            <Show when={health()!.flaky.length > 0}>
              <span class="l-flaky">
                {health()!.flaky.length} flaky {health()!.flaky.length === 1 ? "test" : "tests"} found
              </span>
            </Show>
          </h3>
          <table>
            <thead>
              <tr>
                <th scope="col">Check</th>
                <th scope="col">Typical time</th>
                <th scope="col">Caught</th>
              </tr>
            </thead>
            <tbody>
              <For each={checks()}>
                {(check) => (
                  <tr>
                    <th scope="row">
                      <code>{check.id}</code>
                      <Show when={check.platform}>
                        <span class="l-dim"> on {check.platform}</span>
                      </Show>
                    </th>
                    <td>
                      <span class="l-bar">
                        <span style={{ width: `${(check.median / longest()) * 100}%` }} />
                      </span>
                      <span class="l-time">{took(check.median)}</span>
                    </td>
                    <td class={check.failed > 0 ? "l-caught" : "l-clean"}>
                      {check.failed > 0 ? `${check.failed} of ${check.ran} failed` : `${check.ran} passed`}
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
      </Show>
    </section>
  );
}
