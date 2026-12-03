// The rest of the proof, beside the pictures under review (P): what ran where and how long, as
// a time drawing with a lane per CI job; each check with how it ended; how many tests ran; and
// what red before green showed.

import { For, Show } from "solid-js";
import { ScaleBar } from "./parts/ScaleBar";
import type { Red, Run, RunCheck } from "./proof";

/** A time as the drawing writes it, without a space: `42s`, `3m20s`, `1h5m`. */
export function dur(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m${s % 60 ? `${s % 60}s` : ""}`;
  const m = Math.round(s / 60);
  return `${Math.floor(m / 60)}h${m % 60 ? `${m % 60}m` : ""}`;
}

/** A run's lane: its job (and leg) and where it ran. */
const laneOf = (run: Run) => {
  const s = run.source;
  if (s.kind === "local") return { name: "local", where: s.login };
  return { name: s.leg && !s.job.includes(s.leg) ? `${s.job} ${s.leg}` : s.job, where: s.runner_name };
};

/** How a check ended, in one word. */
const ended = (c: RunCheck) => c.entry?.outcome ?? (c.started != null ? "running" : "planned");

/** What red before green showed, in plain words. */
const RED: Record<Red["verdict"], string> = {
  red: "the new tests fail on the base and pass here",
  unbuilt: "the new tests do not build on the base",
  base_fails: "the check fails on the base already",
  not_red: "the new tests pass on the base too",
  new: "the check is new",
  did_not_run: "it did not run on the base",
};

/** One bar of the drawing: a check of a lane, from when it started to when it ended. */
type Bar = { id: string; start: number; length: number; state: string };

/** The bars of `runs` from the first opening on, and how long the drawing is. */
export function drawing(runs: Run[], now: number): { lanes: { run: Run; bars: Bar[] }[]; length: number } {
  const start = Math.min(...runs.map((r) => r.opened));
  let length = 1;
  const lanes = runs.map((run) => {
    let at = run.opened - start;
    const bars = run.checks.flatMap((c): Bar[] => {
      const seconds = c.entry?.seconds ?? (c.started != null ? Math.max(0, now - c.started) : undefined);
      if (seconds == null) return [];
      // A check with no start of its own follows the one before it.
      const from = c.started != null ? c.started - start : at;
      at = from + seconds;
      length = Math.max(length, at);
      return [{ id: c.id, start: from, length: seconds, state: ended(c) }];
    });
    return { run, bars };
  });
  return { lanes, length };
}

export function ProofSheet(props: { run: Run; runs: Run[]; now: number; onClose: () => void }) {
  // Every run of the head shown: a CI run proved in legs is one lane per job.
  const runs = () => props.runs.filter((r) => r.head === props.run.head);
  const drawn = () => drawing(runs(), props.now);
  const checks = () => runs().flatMap((r) => r.checks.map((c) => ({ run: r, check: c })));
  const tests = () => checks().reduce((n, { check }) => n + (check.entry?.tests ?? 0), 0);
  const reds = () => checks().flatMap(({ check }) => (check.entry?.red ? [{ id: check.id, red: check.entry.red }] : []));
  const steps = () => {
    const l = drawn().length;
    return [0, 0.25, 0.5, 0.75, 1].map((at) => ({ at, label: dur(at * l) }));
  };
  return (
    <aside class="rv-proof" data-proof role="dialog" aria-label="The rest of the proof">
      <header class="rv-proof-head">
        <h2>The proof</h2>
        <button type="button" class="rv-icon" data-close-proof aria-label="Close the proof" title="Close (p)" onClick={() => props.onClose()}>
          <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
        </button>
      </header>
      <section class="rv-proof-part" aria-label="What ran where">
        <h3>What ran where</h3>
        <div class="rv-time" data-time>
          <For each={drawn().lanes}>
            {(lane) => (
              <div class="rv-lane" data-lane={laneOf(lane.run).name}>
                <p class="rv-lane-name">
                  <b>{laneOf(lane.run).name}</b> <span>{laneOf(lane.run).where}</span>
                </p>
                <div class="rv-lane-bars">
                  <For each={lane.bars}>
                    {(bar) => (
                      <span
                        class="rv-bar"
                        data-bar={bar.id}
                        data-state={bar.state}
                        title={`${bar.id}: ${dur(bar.length)}`}
                        style={{ left: `${(bar.start / drawn().length) * 100}%`, width: `max(3px, ${(bar.length / drawn().length) * 100}%)` }}
                      />
                    )}
                  </For>
                </div>
              </div>
            )}
          </For>
          <ScaleBar steps={steps()} seed="proof-time" />
        </div>
      </section>
      <section class="rv-proof-part" aria-label="Checks">
        <h3>
          Checks <span class="rv-count" data-tests>{tests()} tests</span>
        </h3>
        <ul class="rv-checks">
          <For each={checks()}>
            {({ check }) => (
              <li data-proof-check={check.id} data-state={ended(check)}>
                <span class="rv-dot" aria-hidden="true" />
                <code>{check.id}</code>
                <span class="rv-said">{ended(check).replace("_", " ")}</span>
                <span class="rv-took">
                  <Show when={check.entry}>{(e) => dur(e().seconds)}</Show>
                </span>
              </li>
            )}
          </For>
        </ul>
      </section>
      <Show when={reds().length}>
        <section class="rv-proof-part" aria-label="Red before green">
          <h3>Red before green</h3>
          <ul class="rv-reds">
            <For each={reds()}>
              {(r) => (
                <li data-red={r.id} data-verdict={r.red.verdict}>
                  <code>{r.id}</code> {RED[r.red.verdict]}
                </li>
              )}
            </For>
          </ul>
        </section>
      </Show>
    </aside>
  );
}
