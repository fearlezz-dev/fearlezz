// The landing page's demonstrations: each part of Fearlezz played as a small loop that starts
// when it scrolls into sight (`loop.ts`). What happens while the agent works, in three rows on
// the terminal's dark band, then the rules of what counts as proof, each on a card that shows
// it. Every loop rests on its last step without motion, which says the same in one picture.

import { For, type JSX, Show } from "solid-js";
import { Icon } from "./icons";
import { loop } from "./loop";

/** A made up settings screen: `after` adds a banner and moves the button down; `fixed` gives
 * the button room. */
export function MockScreen(props: { after: boolean; fixed?: boolean; class?: string }) {
  const buttonY = () => (props.after ? (props.fixed ? 150 : 140) : 128);
  return (
    <svg viewBox="0 0 240 180" class={`l-mock ${props.class ?? ""}`} role="presentation">
      <rect width="240" height="180" class="m-bg" />
      <rect width="240" height="22" class="m-bar" />
      <circle cx="13" cy="11" r="5" class="m-accent" />
      <rect x="24" y="8" width="38" height="6" rx="3" class="m-ink" />
      <Show when={props.after}>
        <rect x="20" y="32" width="200" height="16" rx="4" class="m-banner" />
        <rect x="28" y="37" width="96" height="6" rx="3" class="m-ink m-soft" />
      </Show>
      <rect x="20" y={props.after ? 58 : 36} width="60" height="8" rx="4" class="m-ink" />
      <For each={[0, 1, 2]}>
        {(i) => (
          <>
            <rect x="20" y={(props.after ? 74 : 54) + i * 22} width="36" height="5" rx="2.5" class="m-ink m-soft" />
            <rect x="20" y={(props.after ? 81 : 61) + i * 22} width="200" height="10" rx="3" class="m-field" />
          </>
        )}
      </For>
      <rect x="20" y={buttonY()} width="52" height="16" rx="4" class="m-accent m-button" />
    </svg>
  );
}

/** Shown from step `at` of a loop on, fading and rising in. */
function At(props: { now: number; at: number; class?: string; children: JSX.Element }) {
  return <span class={`l-at ${props.now >= props.at ? "l-on" : ""} ${props.class ?? ""}`}>{props.children}</span>;
}

/** What happens while the agent works, on the dark band. */
export function HowItWorks() {
  return (
    <section class="l-band" aria-labelledby="l-band-title">
      <div class="l-band-head">
        <h2 id="l-band-title">What happens while the agent works</h2>
        <p>Three things, every time it changes your code. Each plays below as it happens.</p>
      </div>
      <div class="l-feature">
        <div class="l-feature-words">
          <h3>Every check runs, and only when it must</h3>
          <p>
            Formatters, linters, tests and builds: the checks your project declares. A result is kept by the files it read, so an edit to prose reruns
            nothing. A fix has to fail its test on main before it counts.
          </p>
        </div>
        <ChecksDemo />
      </div>
      <div class="l-feature l-flip">
        <div class="l-feature-words">
          <h3>Every screen sits beside main</h3>
          <p>
            Checks that take pictures run on main too. Fearlezz compares each still and film, marks what changed, and times films from the moments your
            test names, so a slower load never reads as a change.
          </p>
        </div>
        <LooksDemo />
      </div>
      <div class="l-feature">
        <div class="l-feature-words">
          <h3>Your note is the agent's next task</h3>
          <p>
            Draw on a screen and say what is wrong. The agent reads your note with the region drawn, fixes it and proves it again. You say it looks right
            once.
          </p>
        </div>
        <NotesDemo />
      </div>
    </section>
  );
}

/** Checks settle one by one, then red before green: the test fails on main and passes here. */
function ChecksDemo() {
  const { step, watch } = loop(8, 900);
  const s = step;
  return (
    <figure class="l-demo l-checks" ref={watch} aria-label="Checks running: fmt passes, clippy is reused, 214 tests pass, and the new test fails on main but passes with the change">
      <div class="l-demo-bar" aria-hidden="true">
        <span class="l-prompt">$</span> fearlezz run
      </div>
      <ul aria-hidden="true">
        <li>
          <span class="l-check-name">fmt</span>
          <span class={`l-track ${s() >= 1 ? "l-full" : ""}`}>
            <span />
          </span>
          <At now={s()} at={1} class="l-badge l-ok">
            passed
          </At>
        </li>
        <li>
          <span class="l-check-name">clippy</span>
          <span class={`l-track l-skip ${s() >= 2 ? "l-full" : ""}`}>
            <span />
          </span>
          <At now={s()} at={2} class="l-badge l-quiet">
            reused
          </At>
        </li>
        <li>
          <span class="l-check-name">tests</span>
          <span class={`l-track l-slow ${s() >= 3 ? "l-full" : ""}`}>
            <span />
          </span>
          <Show when={s() === 3}>
            <span class="l-badge l-run">
              <Icon name="spinner" size={13} /> running
            </span>
          </Show>
          <At now={s()} at={4} class="l-badge l-ok">
            214 passed
          </At>
        </li>
      </ul>
      <div class="l-lanes" aria-hidden="true">
        <span class="l-lanes-title">red before green</span>
        <div class={`l-lane ${s() >= 5 ? "l-red" : ""}`}>
          <span>on main</span>
          <At now={s()} at={5} class="l-mark l-bad">
            <Icon name="cross" size={14} /> fails
          </At>
        </div>
        <div class={`l-lane ${s() >= 6 ? "l-green" : ""}`}>
          <span>with the change</span>
          <At now={s()} at={6} class="l-mark l-ok">
            <Icon name="check" size={14} /> passes
          </At>
        </div>
      </div>
      <At now={s()} at={7} class="l-demo-next">
        next: a fix, proved
      </At>
    </figure>
  );
}

/** The change's screen wipes in over main's, its changes are marked, and two films line up at
 * the moments their test names. */
function LooksDemo() {
  const { step, watch } = loop(6, 1100);
  const s = step;
  return (
    <figure class="l-demo l-looks" ref={watch} aria-label="A screen compared with main: the new screen wipes in, the banner and the moved button are marked, and two films line up at their marks">
      <div class="l-wipe" aria-hidden="true" data-step={s()}>
        <MockScreen after={false} />
        <div class="l-wipe-after">
          <MockScreen after />
        </div>
        <span class="l-wipe-handle" />
        <At now={s()} at={2} class="l-box l-box-banner">
          {""}
        </At>
        <At now={s()} at={2} class="l-box l-box-button">
          {""}
        </At>
      </div>
      <div class="l-looks-side" aria-hidden="true">
        <At now={s()} at={3} class="l-summary">
          <b>changed</b> a banner, the button moved 20 px
        </At>
        <div class="l-films">
          <span class="l-films-title">two films, one clock</span>
          <div class={`l-film ${s() >= 4 ? "l-aligned" : ""}`}>
            <span class="l-film-name">main</span>
            <span class="l-film-line">
              <span class="l-film-mark" style={{ left: "38%" }} />
            </span>
          </div>
          <div class={`l-film l-later ${s() >= 4 ? "l-aligned" : ""}`}>
            <span class="l-film-name">change</span>
            <span class="l-film-line">
              <span class="l-film-mark" />
            </span>
          </div>
          <At now={s()} at={5} class="l-film-said">
            pressed save: same timing
          </At>
        </div>
      </div>
    </figure>
  );
}

/** A person drags a region and leaves a note; the agent reads it and fixes the screen. */
function NotesDemo() {
  const { step, watch } = loop(7, 1000);
  const s = step;
  return (
    <figure class="l-demo l-notes" ref={watch} aria-label="A note drawn on the save button, read by the agent with fearlezz --notes, and the fixed screen marked looks right">
      <div class="l-notes-screen" aria-hidden="true" data-step={s()}>
        <MockScreen after fixed={s() >= 5} />
        <span class={`l-region ${s() >= 2 ? "l-on" : ""} ${s() >= 5 ? "l-settled" : ""}`} />
        <span class={`l-cursor ${s() >= 1 ? "l-on" : ""} ${s() >= 2 ? "l-dragged" : ""} ${s() >= 4 ? "l-gone" : ""}`}>
          <svg viewBox="0 0 16 16" width="16" height="16">
            <path d="M2 1l11 7-5 1-2 5z" />
          </svg>
        </span>
        <At now={s()} at={3} class={`l-bubble ${s() >= 5 ? "l-resolved" : ""}`}>
          {s() >= 5 ? "Resolved" : "Give the save button room"}
        </At>
      </div>
      <div class="l-notes-side" aria-hidden="true">
        <div class="l-mini-term">
          <At now={s()} at={4} class="l-line">
            <span class="l-prompt">$</span> fearlezz --notes
          </At>
          <At now={s()} at={4} class="l-line l-dim">
            1 note on profile/desktop, saved with its region drawn
          </At>
          <At now={s()} at={5} class="l-line">
            <span class="l-w-ok">passed</span> look <span class="l-dim">after the fix</span>
          </At>
        </div>
        <At now={s()} at={6} class="l-looks-right">
          <Icon name="check" size={15} /> Looks right
        </At>
      </div>
    </figure>
  );
}

/** The rules every run is held to, each played on its card. */
export function Rules() {
  return (
    <section class="l-rules" aria-labelledby="l-rules-title">
      <div class="l-rules-head">
        <h2 id="l-rules-title">What counts as proof</h2>
        <p>Green means something here. Four rules every run is held to.</p>
      </div>
      <ul class="l-rule-cards">
        <li>
          <LinesDemo />
          <h3>Only new lines count</h3>
          <p>A lint finding blocks only on lines the change touched, so old code never holds new work.</p>
        </li>
        <li>
          <ZeroDemo />
          <h3>Zero tests fails</h3>
          <p>A test run that found nothing to run is a failure, not a pass.</p>
        </li>
        <li>
          <ReuseDemo />
          <h3>Nothing runs twice</h3>
          <p>A result is kept by the files it read, across worktrees, so an edit to prose reruns nothing.</p>
        </li>
        <li>
          <WeakenDemo />
          <h3>Weakening needs an admin</h3>
          <p>Turning a check off or loosening a lint fails the change until an admin accepts exactly that.</p>
        </li>
      </ul>
    </section>
  );
}

/** Old lines keep their findings quiet; a new line's finding blocks. */
function LinesDemo() {
  const { step, watch } = loop(4, 1000);
  const s = step;
  return (
    <div class="l-mini l-code" ref={watch} aria-hidden="true">
      <span class="l-code-line">
        <span class="l-squiggle l-old">let x = parse(input)</span>
      </span>
      <span class="l-code-line">if x.ok() {"{"}</span>
      <span class={`l-code-line l-new ${s() >= 1 ? "l-on" : ""}`}>
        <span class={`l-squiggle ${s() >= 2 ? "l-on" : ""}`}>save(x);</span>
        <At now={s()} at={3} class="l-gate">
          gate
        </At>
      </span>
      <span class="l-code-line">{"}"}</span>
    </div>
  );
}

/** A test run that ran nothing ends red. */
function ZeroDemo() {
  const { step, watch } = loop(4, 1000);
  const s = step;
  return (
    <div class="l-mini l-zero" ref={watch} aria-hidden="true">
      <span class="l-zero-row">
        <span>tests</span>
        <span class={`l-track ${s() >= 1 ? "l-full" : ""} ${s() >= 3 ? "l-failed" : ""}`}>
          <span />
        </span>
      </span>
      <At now={s()} at={2} class="l-zero-count">
        ran 0 tests
      </At>
      <At now={s()} at={3} class="l-stamp l-bad">
        <Icon name="cross" size={14} /> fail
      </At>
    </div>
  );
}

/** An edit to prose reuses every check; an edit to code reruns the tests alone. */
function ReuseDemo() {
  const { step, watch } = loop(5, 1000);
  const s = step;
  const code = () => s() >= 2;
  // Each edit's checks settle a step after it: reused at once, or the tests run again.
  const settled = () => s() % 2 === 1 || s() >= 4;
  return (
    <div class="l-mini l-reuse" ref={watch} aria-hidden="true">
      <span class={`l-file ${code() ? "l-code-file" : ""}`}>{code() ? "src/save.rs" : "README.md"} edited</span>
      <For each={["fmt", "clippy", "tests"]}>
        {(name) => {
          const runs = () => code() && name === "tests";
          return (
            <span class="l-reuse-row">
              <span>{name}</span>
              <Show
                when={runs()}
                fallback={
                  <At now={settled() ? 1 : 0} at={1} class="l-badge l-quiet">
                    reused
                  </At>
                }
              >
                <Show
                  when={s() >= 4}
                  fallback={
                    <span class="l-badge l-run">
                      <Icon name="spinner" size={12} /> running
                    </span>
                  }
                >
                  <span class="l-badge l-ok">passed</span>
                </Show>
              </Show>
            </span>
          );
        }}
      </For>
    </div>
  );
}

/** Turning a check off fails the change until an admin accepts it. */
function WeakenDemo() {
  const { step, watch } = loop(4, 1000);
  const s = step;
  return (
    <div class="l-mini l-weaken" ref={watch} aria-hidden="true">
      <span class="l-code-line">[check.tests]</span>
      <span class="l-code-line l-dim">run = "cargo test"</span>
      <span class={`l-code-line l-new l-bad-line ${s() >= 1 ? "l-on" : ""}`}>off = true</span>
      <span class="l-weaken-says">
        <At now={s()} at={2} class="l-stamp l-bad">
          weakens check.tests
        </At>
        <At now={s()} at={3} class="l-stamp l-ok">
          <Icon name="shield" size={13} /> an admin accepted it
        </At>
      </span>
    </div>
  );
}
