// 5. Releases: published ones, the last published first, each leading to its page on GitHub, or why there is
// nothing to list. None published, GitHub not showing them and a host that could not say are
// told apart, and only the last can be tried again.

import { For, Match, Show, Switch, createResource } from "solid-js";
import { ago } from "./ago";
import { Fill, Ghost, GhostRows } from "./Ghost";
import { Icon } from "./icons";
import { Button } from "./parts/Button";
import { Mark } from "./parts/Mark";
import { type Release, releasesOf } from "./releases";
import { Sheet } from "./Sheet";

export function ReleasesSection(props: { repository: string; now: number }) {
  const [read, { refetch }] = createResource(() => props.repository, releasesOf);
  // A failed resource throws when read, so its error is asked first.
  const said = () => (read.error ? undefined : read());
  const listed = () => {
    const s = said();
    return s?.kind === "listed" ? s : undefined;
  };
  // The button goes once pressed: the focus it had goes on to its section.
  const again = () => {
    document.getElementById("section-releases")?.focus({ preventScroll: true });
    void refetch();
  };
  return (
    <Sheet n={5} title="Releases" sum={listed()?.releases.length ? "published on GitHub" : undefined}>
      <Switch>
        <Match when={read.loading}>
          <Ghost
            shape={<GhostRows rows={2} />}
            fill={
              <Fill status icon={<Icon name="spinner" />}>
                Loading
              </Fill>
            }
          />
        </Match>
        <Match when={read.error}>
          <Ghost
            shape={<GhostRows rows={2} />}
            fill={
              <Fill
                pen
                icon={<Icon name="alert" />}
                action={
                  <Button kind="text" onClick={again} data-retry>
                    Try again
                  </Button>
                }
              >
                The releases could not be loaded.
              </Fill>
            }
          />
        </Match>
        <Match when={said()?.kind === "unavailable"}>
          <Ghost shape={<GhostRows rows={2} />} fill={<Fill icon={<Icon name="alert" />}>GitHub does not show Fearlezz the releases here.</Fill>} />
        </Match>
        <Match when={listed()?.releases.length === 0}>
          <Ghost shape={<GhostRows rows={2} />} fill={<Fill icon={<Icon name="commit" />}>No release is published yet.</Fill>} />
        </Match>
        <Match when={listed()}>
          {(l) => (
            <>
              <ol class="rp-rows" aria-label="Published releases, newest first">
                <For each={l().releases}>{(r) => <Row release={r} now={props.now} />}</For>
              </ol>
              <Show when={l().more}>
                <a class="rp-all" href={`https://github.com/${props.repository}/releases`} data-all-releases>
                  All releases on GitHub
                </a>
              </Show>
            </>
          )}
        </Match>
      </Switch>
    </Sheet>
  );
}

function Row(props: { release: Release; now: number }) {
  const r = () => props.release;
  return (
    <li class="rp-row rp-release" data-release={r().tag}>
      <a class="rp-name" href={r().url}>
        <b>{r().name}</b>
        <Show when={r().name !== r().tag}>
          <span class="rp-mono"> {r().tag}</span>
        </Show>
      </a>
      <span class="rp-end">
        <Show when={r().prerelease}>
          <Mark level="quiet" seed={r().tag}>
            pre-release
          </Mark>
        </Show>
      </span>
      <span class="rp-mono rp-when">{ago(props.now - r().published)}</span>
    </li>
  );
}
