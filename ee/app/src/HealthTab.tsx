// The Health tab of a repository page: how its proof holds up over its newest CI runs. Each
// check with its typical time as a bar (and whether its newest run was slower), its longest,
// and how often it failed; then the tests that passed only when run again.

import { For, Show, createResource } from "solid-js";
import { ago } from "./ago";
import { slower, took } from "./checks";
import { Group } from "./Rows";
import { Icon } from "./icons";
import type { Health } from "./proof";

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
        {(h) => {
          const longest = () => Math.max(...h().checks.map((c) => c.median), 1);
          return (
            <div class="health r-health">
              <Group
                title="Checks"
                count={h().checks.length}
                ask={`Over the newest ${h().runs === 1 ? "run" : `${h().runs} runs`} of CI, slowest first.`}
              >
                <table class="r-table">
                  <thead>
                    <tr>
                      <th scope="col">Check</th>
                      <th scope="col">Typical time</th>
                      <th scope="col" class="r-n">Longest</th>
                      <th scope="col" class="r-n">Failed</th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={h().checks}>
                      {(c) => (
                        <tr data-check={c.id}>
                          <th scope="row">
                            <span class="r-mono">{c.id}</span>
                            <Show when={c.platform}>{(p) => <span class="r-platform">{p()}</span>}</Show>
                          </th>
                          <td>
                            <span class="r-time" title={`${took(c.median)} typical, ${took(c.newest)} in the newest run`}>
                              <span class="r-bar">
                                <span style={{ width: `${Math.max(1.5, (c.median / longest()) * 100)}%` }} />
                              </span>
                              <span class="r-value">{took(c.median)}</span>
                              <Show when={slower(c.median, c.newest)}>
                                <span class="r-tag is-again">slower lately</span>
                              </Show>
                            </span>
                          </td>
                          <td class="r-n">{took(c.slowest)}</td>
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
              </Group>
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
                      {(t) => (
                        <li class="r-flaky" data-test={t.name}>
                          <span class="r-what">
                            <span class="r-title r-mono">{t.name}</span>
                            <span class="r-sub">
                              <span class="r-in r-mono">{t.check}</span>
                            </span>
                          </span>
                          <span class="r-side">
                            <span class="r-tag is-again">{t.times === 1 ? "once" : `${t.times} runs`}</span>
                            <span class="r-ago">{ago(props.now - t.last)}</span>
                          </span>
                        </li>
                      )}
                    </For>
                  </ol>
                </Show>
              </Group>
            </div>
          );
        }}
      </Show>
    </Show>
  );
}
