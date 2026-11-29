// The Health tab of a repository page: how its proof holds up over its newest CI runs. First
// what a person asks at a glance (how often a run passes, how long a push waits for its proof,
// what reuse saved, how many tests are flaky), then every run as a bar of its time in its
// outcome's colour, each check with its trail across those runs, its typical time and how often
// it failed, and the tests that fail most and that passed only when run again.

import { For, Show, createResource } from "solid-js";
import { ago } from "./ago";
import { median, passRate, slower, took } from "./checks";
import { Icon } from "./icons";
import type { CheckHealth, Health, HealthMark, RunHealth } from "./proof";
import { Group } from "./Rows";

async function healthOf(repository: string): Promise<Health> {
  const answer = await fetch(`/api/v2/health/${repository}`, { credentials: "same-origin" });
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return (await answer.json()) as Health;
}

export function HealthTab(props: { repository: string; now: number }) {
  const [health] = createResource(() => props.repository, healthOf);
  return (
    <Show
      when={!health.loading}
      fallback={
        <div class="placeholder" aria-busy="true" aria-label="Loading">
          <span class="ph block" />
        </div>
      }
    >
      <Show
        when={health() && health()!.runs > 0 && health()}
        fallback={
          <div class="empty">
            <Icon name={health.error ? "alert" : "clock"} size={22} />
            <p class="note">{health.error ? "The health could not be loaded; try again." : "No CI run has ended with its proof yet."}</p>
          </div>
        }
      >
        {(h) => (
          <div class="health r-health">
            <Glance health={h()} />
            <Group title="Runs" count={h().history.length} ask="Each CI run, oldest on the left: its height is how long it took.">
              <RunsChart runs={h().history} now={props.now} />
            </Group>
            <Group title="Checks" count={h().checks.length} ask="Slowest first, with what each did in every run.">
              <ChecksTable checks={h().checks} />
            </Group>
            <Show when={h().failing.length > 0}>
              <Group title="Failing tests" count={h().failing.length} ask="Tests that failed most often." data={{ "data-section": "failing" }}>
                <ol class="r-list" aria-label="Failing tests">
                  <For each={h().failing}>
                    {(t) => <TestRow name={t.name} check={t.check} times={t.times} last={t.last} now={props.now} tone="bad" />}
                  </For>
                </ol>
              </Group>
            </Show>
            <Group title="Flaky tests" count={h().flaky.length} ask="Tests that failed, then passed when run again." data={{ "data-section": "flaky" }}>
              <Show
                when={h().flaky.length > 0}
                fallback={
                  <p class="r-calm">
                    <Icon name="check" size={16} /> No test passed only when run again.
                  </p>
                }
              >
                <ol class="r-list" aria-label="Flaky tests">
                  <For each={h().flaky}>
                    {(t) => <TestRow name={t.name} check={t.check} times={t.times} last={t.last} now={props.now} tone="again" />}
                  </For>
                </ol>
              </Show>
            </Group>
          </div>
        )}
      </Show>
    </Show>
  );
}

/** What a person asks first, each with what it counts. */
function Glance(props: { health: Health }) {
  const rate = () => passRate(props.health.history);
  const typical = () => median(props.health.history.map((r) => r.took));
  return (
    <ul class="r-glance" aria-label="At a glance">
      <li class={rate().percent >= 90 ? "is-good" : rate().percent < 70 ? "is-poor" : ""}>
        <span class="r-glance-label">Runs that passed</span>
        <span class="r-glance-value">{rate().percent}%</span>
        <span class="r-glance-of">
          {rate().passed} of {props.health.history.length}
        </span>
        <span class="r-meter" aria-hidden="true">
          <span style={{ width: `${rate().percent}%` }} />
        </span>
      </li>
      <li>
        <span class="r-glance-label">A push waits for its proof</span>
        <span class="r-glance-value">{typical() === undefined ? "none yet" : took(typical()!)}</span>
        <span class="r-glance-of">typically</span>
      </li>
      <li>
        <span class="r-glance-label">Reuse saved</span>
        <span class="r-glance-value">{props.health.saved > 0 ? took(props.health.saved) : "nothing yet"}</span>
        <span class="r-glance-of">{props.health.reused === 1 ? "1 check not run again" : `${props.health.reused} checks not run again`}</span>
      </li>
      <li class={props.health.flaky.length > 0 ? "is-poor" : "is-good"}>
        <span class="r-glance-label">Flaky tests</span>
        <span class="r-glance-value">{props.health.flaky.length}</span>
        <span class="r-glance-of">{props.health.failing.length === 1 ? "1 test failed outright" : `${props.health.failing.length} tests failed outright`}</span>
      </li>
    </ul>
  );
}

/** Every run as a bar, oldest first, leading to its work's page. */
function RunsChart(props: { runs: RunHealth[]; now: number }) {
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
      <div class="r-runs-axis" aria-hidden="true">
        <span>oldest</span>
        <span>newest</span>
      </div>
    </div>
  );
}

/** What a check's mark in one run says. */
function markWord(mark: HealthMark): string {
  switch (mark.kind) {
    case "passed":
      return `passed in ${took(mark.seconds)}`;
    case "failed":
      return `failed after ${took(mark.seconds)}`;
    case "reused":
      return "reused";
    case "absent":
      return "did not run";
  }
}

function ChecksTable(props: { checks: CheckHealth[] }) {
  const longest = () => Math.max(...props.checks.map((c) => c.median), 1);
  return (
    <table class="r-table">
      <thead>
        <tr>
          <th scope="col">Check</th>
          <th scope="col">Every run</th>
          <th scope="col">Typical time</th>
          <th scope="col" class="r-n">Failed</th>
        </tr>
      </thead>
      <tbody>
        <For each={props.checks}>
          {(c) => (
            <tr data-check={c.id}>
              <th scope="row">
                <span class="r-mono">{c.id}</span>
                <Show when={c.platform}>{(p) => <span class="r-platform">{p()}</span>}</Show>
              </th>
              <td>
                <span class="r-trail" role="img" aria-label={`${c.failed} of ${c.ran} runs failed`}>
                  <For each={[...c.trail].reverse()}>{(mark) => <span class={`is-${mark.kind}`} title={markWord(mark)} />}</For>
                </span>
              </td>
              <td>
                <span class="r-time" title={`${took(c.median)} typical, ${took(c.newest)} in the newest run, ${took(c.slowest)} at most`}>
                  <span class="r-bar">
                    <span style={{ width: `${Math.max(1.5, (c.median / longest()) * 100)}%` }} />
                  </span>
                  <span class="r-value">{took(c.median)}</span>
                  <Show when={slower(c.median, c.newest)}>
                    <span class="r-tag is-again">slower lately</span>
                  </Show>
                </span>
              </td>
              <td class="r-n">
                <Show when={c.failed > 0} fallback={<span class="r-quiet">none of {c.ran}</span>}>
                  <span class="r-bad">
                    {c.failed} of {c.ran}
                  </span>
                </Show>
              </td>
            </tr>
          )}
        </For>
      </tbody>
    </table>
  );
}

function TestRow(props: { name: string; check: string; times: number; last: number; now: number; tone: "bad" | "again" }) {
  return (
    <li class="r-flaky" data-test={props.name}>
      <span class="r-what">
        <span class="r-title r-mono">{props.name}</span>
        <span class="r-sub">
          <span class="r-in r-mono">{props.check}</span>
        </span>
      </span>
      <span class="r-side">
        <span class={`r-tag is-${props.tone}`}>{props.times === 1 ? "once" : `${props.times} runs`}</span>
        <span class="r-ago">{ago(props.now - props.last)}</span>
      </span>
    </li>
  );
}
