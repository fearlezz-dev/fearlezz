// How a repository's proof holds up, as the landing page shows the host's own: one panel of what
// a person asks at a glance (how often a run passes, how long a push waits for its proof, what
// reuse saved, how many tests are flaky) over every run as a bar of its time in its outcome's
// colour.

import { For, Show } from "solid-js";
import { ago } from "./ago";
import { median, passRate, took } from "./checks";
import type { Health, RunHealth } from "./proof";

/** How the proof holds up, in one panel: how often a run passed, as the panel's headline; how
 * long a push typically waits, what reuse saved and how many tests are flaky beside it; then
 * every run as a bar of its time, the typical time a dashed line across them. */
export function Overview(props: { health: Health; now: number }) {
  const rate = () => passRate(props.health.history);
  const typical = () => median(props.health.history.map((r) => r.took));
  const tone = () => (rate().percent >= 90 ? "is-good" : rate().percent < 70 ? "is-poor" : "");
  return (
    <section class="r-pulse" aria-label="How the proof holds up">
      <div class="r-pulse-head">
        <p class="r-verdict">
          <span class={`r-verdict-n ${tone()}`}>{rate().percent}%</span>
          <span class="r-verdict-of">
            of the last {props.health.history.length} runs passed
            <span class="r-quiet">
              {rate().passed} passed, {props.health.history.length - rate().passed} failed
            </span>
          </span>
        </p>
        <dl class="r-facts">
          <div>
            <dt>A push waits</dt>
            <dd>{typical() === undefined ? "none yet" : took(typical()!)}</dd>
            <dd class="r-fact-of">typically, for its proof</dd>
          </div>
          <div>
            <dt>Reuse saved</dt>
            <dd>{props.health.saved > 0 ? took(props.health.saved) : "nothing yet"}</dd>
            <dd class="r-fact-of">{props.health.reused === 1 ? "1 check not run again" : `${props.health.reused} checks not run again`}</dd>
          </div>
          <div class={props.health.flaky.length > 0 ? "is-poor" : ""}>
            <dt>Flaky tests</dt>
            <dd>{props.health.flaky.length}</dd>
            <dd class="r-fact-of">{props.health.failing.length === 1 ? "1 test failed outright" : `${props.health.failing.length} tests failed outright`}</dd>
          </div>
        </dl>
      </div>
      <RunsChart runs={props.health.history} now={props.now} typical={typical()} />
    </section>
  );
}

/** Every run as a bar, oldest first, leading to its work's page; `typical` draws a line. */
function RunsChart(props: { runs: RunHealth[]; now: number; typical: number | undefined }) {
  const oldestFirst = () => [...props.runs].reverse();
  const longest = () => Math.max(1, ...props.runs.map((r) => r.took));
  const said = (r: RunHealth) =>
    `${r.branch}, ${r.passed ? "passed" : `failed: ${r.failed.join(", ") || "a check"}`}, took ${took(r.took)}, ${ago(props.now - r.at)}`;
  return (
    <div class="r-runs">
      <div class="r-runs-scale" aria-hidden="true">
        <span>{took(longest())}</span>
        <span>0</span>
      </div>
      <div class="r-runs-plot">
        <ol class="r-runs-bars" aria-label="Runs, oldest first">
          <For each={oldestFirst()}>
            {(run, i) => (
              <li style={{ "--i": i() }}>
                <a href={run.path} class={run.passed ? "is-passed" : "is-failed"} aria-label={said(run)}>
                  <span class="r-runs-bar" style={{ height: `${Math.max(4, (run.took / longest()) * 100)}%` }} />
                  <span class="r-tip" role="presentation">
                    <b>{run.branch}</b>
                    <span>{run.passed ? "passed" : `failed ${run.failed.join(", ")}`}</span>
                    <span>
                      {took(run.took)}, {ago(props.now - run.at)}
                    </span>
                  </span>
                </a>
              </li>
            )}
          </For>
        </ol>
        <Show when={props.typical}>
          {(t) => (
            <span class="r-typical" style={{ bottom: `${(t() / longest()) * 100}%` }} aria-hidden="true">
              <span>typical {took(t())}</span>
            </span>
          )}
        </Show>
      </div>
      <div class="r-runs-axis" aria-hidden="true">
        <span>oldest</span>
        <span>newest</span>
      </div>
    </div>
  );
}
