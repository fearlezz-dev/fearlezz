// What failed in the run shown, after what needs the person: each failed check as a sheet with
// its name, a failed mark and its time on the strip, then why it failed, what to do, the
// findings on the lines the change touched as a ruled table, its failed tests, and the end of its
// output folded behind a break line. The checks column only says that it failed; this says why.

import { For, Show, createSignal } from "solid-js";
import { namedTests } from "./live";
import { BreakLine } from "./parts/BreakLine";
import { Mark } from "./parts/Mark";
import type { Check, Finding, Run } from "./proof";
import { dur } from "./repository";
import { Sheet } from "./WorkNow";

/** The run's failed checks, in its order. */
export const failedOf = (run: Run): Check[] => run.checks.flatMap((c) => (c.entry?.outcome === "failed" ? [c.entry] : []));

export function Failures(props: { checks: Check[] }) {
  return (
    <section class="wk-failures" data-failures aria-label="Failed checks">
      <For each={props.checks}>{(check) => <Failure check={check} />}</For>
    </section>
  );
}

/** The first letter up, as a sentence starts. */
const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** The last `n` lines of `text`. */
const tail = (text: string, n = 40) => text.trimEnd().split("\n").slice(-n).join("\n");

function Failure(props: { check: Check }) {
  const named = () => namedTests(props.check);
  const findings = () => (props.check.findings ?? []).filter((f) => f.level !== "hint");
  const [open, setOpen] = createSignal(false);
  return (
    <Sheet
      class="wk-failure"
      data={{ "data-failure": props.check.id }}
      title={
        <>
          <code class="wk-check">{props.check.id}</code>
          <Mark level="strong" seed={props.check.id}>
            failed
          </Mark>
        </>
      }
      end={dur(props.check.seconds)}
    >
      <Show when={!props.check.failure && !findings().length && !named().tests.length && !props.check.output?.trim()}>
        <p class="wk-soft">It said no more than that it failed; its run on GitHub has its whole log.</p>
      </Show>
      <Show when={props.check.failure}>
        {(item) => (
          <>
            <p class="wk-big" data-why>
              {sentence(item().why)}
            </p>
            <p class="wk-soft" data-fix>
              {sentence(item().fix)}
            </p>
          </>
        )}
      </Show>
      <Show when={findings().length}>
        <div class="wk-table">
          <table aria-label="Findings">
            <thead>
              <tr>
                <th>Where</th>
                <th>Says</th>
                <th>Rule</th>
              </tr>
            </thead>
            <tbody>
              <For each={findings()}>{(f) => <FindingRow finding={f} />}</For>
            </tbody>
          </table>
        </div>
      </Show>
      <Show when={named().tests.length}>
        <ul class="wk-tests" aria-label="Tests">
          <For each={named().tests}>
            {(test) => (
              <li data-test={test.state}>
                <code>{test.name}</code>
                <Show when={test.state !== "failed"}>
                  <Mark level="quiet">{test.state === "flaky" ? "passed on a rerun" : "flaky, listed"}</Mark>
                </Show>
              </li>
            )}
          </For>
          <Show when={named().more}>{(more) => <li class="wk-soft">and {more()} more</li>}</Show>
        </ul>
      </Show>
      <Show when={props.check.output?.trim()}>
        {(output) => (
          <div class="wk-output" data-output>
            <button type="button" class="wk-fold" aria-expanded={open()} onClick={() => setOpen(!open())}>
              <BreakLine seed={`output ${props.check.id}`}>{open() ? "Hide the output" : "Output"}</BreakLine>
            </button>
            <Show when={open()}>
              <pre>{tail(output())}</pre>
            </Show>
          </div>
        )}
      </Show>
    </Sheet>
  );
}

function FindingRow(props: { finding: Finding }) {
  const f = () => props.finding;
  const where = () => (f().anywhere ? f().file : `${f().file}:${f().line}`);
  return (
    <tr data-finding={f().level}>
      <td>
        <code class="wk-where">{where()}</code>
      </td>
      <td>{f().message}</td>
      <td class="wk-rule">{f().rule}</td>
    </tr>
  );
}
