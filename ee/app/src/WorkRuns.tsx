// The right column of a work's page: its runs as a revision table (a round per head pushed, with
// its revision triangle, the job, how many checks ended and how it came out; newest first, a job
// still waiting for a runner as a row of its own, older rounds folded behind a break line), and
// the checks of the run picked: a block per check, then the checks grouped by how they stand.

import { For, Show, createSignal } from "solid-js";
import { type CheckState, namedTests, stateOf } from "./live";
import { BreakLine } from "./parts/BreakLine";
import { LinkButton } from "./parts/Button";
import { Mark } from "./parts/Mark";
import { RevisionMark } from "./parts/Revision";
import type { Job, Run, RunCheck, Snapshot } from "./proof";
import { dur } from "./repository";
import { localBy } from "./review";
import { short } from "./short";
import { lastOf } from "./work";
import { Sheet } from "./WorkNow";

/** Which round `head` is: how many heads were pushed up to it, the first one round 1. A head no
 * run proves yet is the next round. */
export function roundOf(runs: Run[], head: string): number {
  const heads = [...new Set(runs.map((r) => r.head))].reverse();
  const at = heads.indexOf(head);
  return at < 0 ? heads.length + 1 : at + 1;
}

/** A run's job as GitHub names its check: a leg's job is the same for every leg, so its name says
 * the leg too. A local run says who ran it. */
function jobOf(run: Run): string {
  const source = run.source;
  if (source.kind !== "ci") return "local";
  return source.leg && !source.job.includes(source.leg) ? `${source.job} ${source.leg}` : source.job;
}

/** How long a run took, or has run so far. */
const took = (run: Run, now: number) => dur(Math.max(0, (run.state === "running" ? now : lastOf(run)) - run.opened));

export function Runs(props: { state: Snapshot; shown: Run | undefined; now: number; onShow: (id: string) => void }) {
  const newest = () => props.state.runs[0]?.head;
  const latest = () => props.state.runs.filter((r) => r.head === newest());
  const earlier = () => props.state.runs.filter((r) => r.head !== newest());
  const [unfolded, setUnfolded] = createSignal(false);
  // The earlier rounds show when a person unfolds them, or when the run picked is among them.
  const open = () => unfolded() || earlier().some((r) => r.id === props.shown?.id);
  const row = (run: Run, hidden: boolean) => (
    <RunRow run={run} round={roundOf(props.state.runs, run.head)} now={props.now} shown={props.shown?.id === run.id} hidden={hidden} onShow={() => props.onShow(run.id)} />
  );
  return (
    <Sheet class="wk-runs" title="Runs" end="newest first" data={{ "data-runs": "" }}>
      <div class="wk-table">
        <table>
          <thead>
            <tr>
              <th class="wk-rev">Rev</th>
              <th>Job</th>
              <th class="wk-n">Checks</th>
              <th class="wk-result">
                <span class="visually-hidden">Result</span>
              </th>
            </tr>
          </thead>
          <tbody>
            <For each={props.state.waiting ?? []}>{(job) => <Waiting job={job} round={roundOf(props.state.runs, job.head)} now={props.now} />}</For>
            <For each={latest()}>{(run) => row(run, false)}</For>
            {/* Folded rows stay in the page, hidden, as a closed fold keeps its contents. */}
            <For each={earlier()}>{(run) => row(run, !open())}</For>
          </tbody>
        </table>
      </div>
      <Show when={earlier().length && !earlier().some((r) => r.id === props.shown?.id)}>
        <button type="button" class="wk-fold" data-earlier aria-expanded={open()} onClick={() => setUnfolded(!unfolded())}>
          <BreakLine seed="earlier runs">
            {open() ? "Fold the earlier rounds" : `${earlier().length} earlier ${earlier().length === 1 ? "run" : "runs"}`}
          </BreakLine>
        </button>
      </Show>
    </Sheet>
  );
}

/** How a run came out, as a mark: filled in pen when a check failed, in ok when every one
 * passed, quiet while it runs or when it stopped. */
function Result(props: { run: Run }) {
  const failed = () => props.run.checks.some((c) => c.entry?.outcome === "failed");
  return (
    <Show when={props.run.state === "done"} fallback={<Mark level="quiet">{props.run.state === "cancelled" ? "stopped" : "running"}</Mark>}>
      <Show
        when={failed()}
        fallback={
          <Mark level="strong" tone="ok" seed={props.run.id}>
            passed
          </Mark>
        }
      >
        <Mark level="strong" seed={props.run.id}>
          failed
        </Mark>
      </Show>
    </Show>
  );
}

/** A run in one row: its round, its job (or who ran it locally) and how long it took, how many
 * checks ended, and how it came out. Picking it shows its checks below and its pictures. */
function RunRow(props: { run: Run; round: number; now: number; shown: boolean; hidden: boolean; onShow: () => void }) {
  const done = () => props.run.checks.filter((c) => c.entry).length;
  const by = () => localBy(props.run);
  // A local run proves nothing: it ran, it did not prove.
  const verb = () => {
    if (props.run.state === "cancelled") return "Stopped";
    if (by()) return props.run.state === "running" ? "Running" : "Ran";
    return props.run.state === "running" ? "Proving" : "Proved";
  };
  const about = () => `${verb()} ${short(props.run.head)}${by() ? `, local, by ${by()}` : ""}, in ${took(props.run, props.now)}`;
  return (
    <tr
      class="wk-run"
      classList={{ "is-shown": props.shown }}
      data-run={props.run.id}
      data-state={props.run.state}
      data-source={props.run.source.kind}
      data-shown={String(props.shown)}
      hidden={props.hidden}
    >
      <td class="wk-rev">
        <RevisionMark n={props.round} />
      </td>
      <td class="wk-job">
        <button type="button" aria-pressed={props.shown} title={about()} onClick={() => props.onShow()}>
          <b>{jobOf(props.run)}</b>
          <small>
            <Show when={by()} fallback={took(props.run, props.now)}>
              {(who) => (
                <span data-unproven title="A local run is the agent's word: it is never reviewed">
                  by {who()}, unproven
                </span>
              )}
            </Show>
          </small>
        </button>
      </td>
      <td class="wk-n">{props.run.state === "cancelled" ? "stopped" : `${done()}/${props.run.checks.length}`}</td>
      <td class="wk-result">
        <Result run={props.run} />
      </td>
    </tr>
  );
}

/** A CI job GitHub says waits for a runner, before Fearlezz in it opens a run. */
function Waiting(props: { job: Job; round: number; now: number }) {
  return (
    <tr class="wk-run is-waiting" data-waiting={props.job.name} title={`Waits for a runner since ${dur(props.now - props.job.since)}, ${short(props.job.head)}`}>
      <td class="wk-rev">
        <RevisionMark n={props.round} />
      </td>
      <td class="wk-job">
        <b>{props.job.name}</b>
        <small>for {dur(Math.max(0, props.now - props.job.since))}</small>
      </td>
      <td class="wk-n">queued</td>
      <td class="wk-result" />
    </tr>
  );
}

const WORDS: Record<CheckState, string> = {
  failed: "failed",
  running: "running",
  passed: "passed",
  planned: "waiting",
  not_run: "not run",
};

/** The order the groups stand in: what needs attention first. */
const ORDER: CheckState[] = ["failed", "running", "passed", "planned", "not_run"];

/** The tests a check passed with only because its `flaky_tests` lists them; a failed check's
 * tests show with why it failed. */
const listedFlaky = (check: RunCheck) =>
  check.entry?.outcome === "failed" ? [] : namedTests(check.entry).tests.flatMap((t) => (t.state === "listed" ? [t.name] : []));

/** The checks of the run picked: a block per check in its state, then a group per state. Failed
 * and running checks each have a row; so does a passed one that lists a flaky test, with the
 * test. The rest of a group folds behind a break line, since a list of passes says nothing a
 * count does not. */
export function Checks(props: { run: Run; round: number; now: number }) {
  const groups = () =>
    ORDER.flatMap((state) => {
      const checks = props.run.checks.filter((c) => stateOf(c) === state);
      return checks.length ? [{ state, checks }] : [];
    });
  const url = () => (props.run.source.kind === "ci" ? props.run.source.run_url : undefined);
  return (
    <Sheet class="wk-checks" title="Checks" end={`round ${props.round} · ${jobOf(props.run)}`} data={{ "data-checks": "" }}>
      <div class="wk-blocks" aria-hidden="true">
        <For each={props.run.checks}>{(check) => <i class={`is-${stateOf(check)}`} />}</For>
      </div>
      <For each={groups()}>{(group) => <Group state={group.state} checks={group.checks} now={props.now} />}</For>
      <Show when={url()}>
        {(u) => (
          <div class="wk-act">
            <LinkButton kind="text" href={u()} rel="noreferrer" data-job>
              Open on GitHub
            </LinkButton>
          </div>
        )}
      </Show>
    </Sheet>
  );
}

function GroupMark(props: { state: CheckState; n: number }) {
  const words = () => `${props.n} ${WORDS[props.state]}`;
  return (
    <Show when={props.state === "failed" || props.state === "passed"} fallback={<Mark level="quiet">{words()}</Mark>}>
      <Mark level={props.state === "failed" ? "strong" : "normal"} tone={props.state === "failed" ? "pen" : "ok"} seed={props.state}>
        {words()}
      </Mark>
    </Show>
  );
}

function Group(props: { state: CheckState; checks: RunCheck[]; now: number }) {
  const kept = (c: RunCheck) => ["failed", "running"].includes(props.state) || listedFlaky(c).length > 0;
  const listed = () => props.checks.filter(kept);
  const folded = () => props.checks.filter((c) => !kept(c));
  const [open, setOpen] = createSignal(false);
  // How long the group took: the longest of its checks, as they run side by side.
  const longest = () => Math.max(0, ...props.checks.map((c) => c.entry?.seconds ?? 0));
  return (
    <div class="wk-group" data-group={props.state}>
      <div class="wk-group-head">
        <GroupMark state={props.state} n={props.checks.length} />
        <Show when={longest()}>
          <span class="wk-time">{dur(longest())}</span>
        </Show>
      </div>
      <ul class="wk-check-rows">
        <For each={listed()}>{(check) => <CheckRow check={check} now={props.now} hidden={false} />}</For>
        <For each={folded()}>{(check) => <CheckRow check={check} now={props.now} hidden={!open()} />}</For>
      </ul>
      <Show when={folded().length}>
        <button type="button" class="wk-fold" data-fold={props.state} aria-expanded={open()} onClick={() => setOpen(!open())}>
          <BreakLine seed={`fold ${props.state}`}>{open() ? "Fold them" : listed().length ? `${folded().length} more ${WORDS[props.state]}` : "List them"}</BreakLine>
        </button>
      </Show>
    </div>
  );
}

function CheckRow(props: { check: RunCheck; now: number; hidden: boolean }) {
  const state = () => stateOf(props.check);
  // Seconds it took, or, while it runs, how long it has run so far.
  const seconds = () => {
    const entry = props.check.entry;
    if (entry) return dur(entry.seconds);
    const started = props.check.started;
    return started == null ? "" : dur(Math.max(0, props.now - started));
  };
  return (
    <li data-check={props.check.id} data-state={state()} hidden={props.hidden}>
      <code class="wk-check">{props.check.id}</code>
      <span class="wk-time">{seconds()}</span>
      <Show when={listedFlaky(props.check).length}>
        <ul class="wk-flaky">
          <For each={listedFlaky(props.check)}>
            {(name) => (
              <li data-test="listed" title="It failed, then passed on a rerun. The check lists it in flaky_tests, so it passes.">
                <code>{name}</code>
                <Mark level="quiet">flaky, listed</Mark>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </li>
  );
}
