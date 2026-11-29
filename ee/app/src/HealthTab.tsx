// The Health tab of a repository page: how its proof holds up over its newest CI runs. Each
// check with its typical time as a bar, its longest, and how often it failed; then the tests
// that passed only when run again.

import { For, Show, createResource } from "solid-js";
import { ago } from "./ago";
import { Icon } from "./icons";
import type { Health } from "./proof";

async function healthOf(repository: string): Promise<Health> {
  const answer = await fetch(`/api/v2/health/${repository}`, { credentials: "same-origin" });
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return (await answer.json()) as Health;
}

/** Seconds as people read a check's time. */
export function took(seconds: number): string {
  if (seconds < 1) return "under 1 s";
  if (seconds < 60) return `${Math.round(seconds)} s`;
  const minutes = Math.floor(seconds / 60);
  const rest = Math.round(seconds % 60);
  return rest ? `${minutes} min ${rest} s` : `${minutes} min`;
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
        {(h) => {
          const longest = () => Math.max(...h().checks.map((c) => c.median), 1);
          return (
            <div class="health">
              <p class="health-over">Over the newest {h().runs === 1 ? "run" : `${h().runs} runs`} of CI</p>
              <section class="works-group">
                <h2>
                  Checks <span class="count">{h().checks.length}</span>
                </h2>
                <table class="checks-table">
                  <thead>
                    <tr>
                      <th scope="col">Check</th>
                      <th scope="col">Typical time</th>
                      <th scope="col" class="num">Longest</th>
                      <th scope="col" class="num">Failed</th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={h().checks}>
                      {(c) => (
                        <tr data-check={c.id}>
                          <th scope="row">
                            {c.id}
                            <Show when={c.platform}>{(p) => <span class="platform">{p()}</span>}</Show>
                          </th>
                          <td>
                            <span class="time" title={`${took(c.median)} typical, ${took(c.newest)} in the newest run`}>
                              <span class="bar" style={{ width: `${Math.max(2, (c.median / longest()) * 100)}%` }} />
                              <span class="value">{took(c.median)}</span>
                            </span>
                          </td>
                          <td class="num">{took(c.slowest)}</td>
                          <td class="num">
                            <Show when={c.failed > 0} fallback={<span class="quiet">none of {c.ran}</span>}>
                              <span class="bad">
                                {c.failed} of {c.ran}
                              </span>
                            </Show>
                          </td>
                        </tr>
                      )}
                    </For>
                  </tbody>
                </table>
              </section>
              <section class="works-group" data-section="flaky">
                <h2>
                  Flaky tests <span class="count">{h().flaky.length}</span>
                </h2>
                <Show
                  when={h().flaky.length > 0}
                  fallback={
                    <p class="calm">
                      <Icon name="check" size={16} /> No test passed only when run again.
                    </p>
                  }
                >
                  <ol class="works" aria-label="Flaky tests">
                    <For each={h().flaky}>
                      {(t) => (
                        <li class="flaky-row" data-test={t.name}>
                          <span class="what">
                            <span class="title">{t.name}</span>
                            <span class="meta">{t.check}</span>
                          </span>
                          <span class="when">
                            <span class="word">{t.times === 1 ? "once" : `${t.times} runs`}</span>
                            <span class="ago">{ago(props.now - t.last)}</span>
                          </span>
                        </li>
                      )}
                    </For>
                  </ol>
                </Show>
              </section>
            </div>
          );
        }}
      </Show>
    </Show>
  );
}
