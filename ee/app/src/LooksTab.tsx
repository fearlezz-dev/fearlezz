// The Looks tab of a repository page: every picture its default branch shows now, by check,
// each check's from the newest proven run that has them. Each leads to the branch's work page.

import { For, Show, createResource } from "solid-js";
import { fileUrl, grantOf } from "./grant";
import { Group } from "./Rows";
import { Icon } from "./icons";
import { looksOf } from "./looks";
import { isFilm, isText } from "./pictures";
import type { Listed, Live } from "./proof";

/** Asks the host for the work at `path` as its page's live connection starts. */
async function snapshotOf(path: string) {
  const answer = await fetch(`/live${path}`, { credentials: "same-origin" });
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  const live = (await answer.json()) as Live;
  return live.kind === "snapshot" ? looksOf(live) : [];
}

/** A picture's name as its screen, then the rest (viewport, theme) quieter, apart by spaces, without the file's
 * extension. */
function named(name: string): { screen: string; rest: string } {
  const parts = name.replace(/\.[a-z0-9]+$/i, "").split("/");
  return { screen: parts[0] ?? name, rest: parts.slice(1).join(" ") };
}

export function Looks(props: { main: Listed | undefined }) {
  const [looks] = createResource(() => props.main?.path, snapshotOf);
  return (
    <Show
      when={props.main && !looks.loading}
      fallback={
        <Show
          when={props.main}
          fallback={
            <div class="empty">
              <Icon name="clock" size={22} />
              <p class="note">The default branch has no proof yet.</p>
            </div>
          }
        >
          <div class="placeholder" aria-busy="true" aria-label="Loading">
            <span class="ph strip" />
          </div>
        </Show>
      }
    >
      <Show
        // A failed resource throws when read, so its error is asked first.
        when={!looks.error && looks()?.length}
        fallback={
          <div class="empty">
            <Icon name="eye" size={22} />
            <p class="note">{looks.error ? "The pictures could not be loaded; try again." : "No proof of the default branch took a picture yet."}</p>
          </div>
        }
      >
        <div class="looks r-looks">
          <For each={looks()}>
            {(shelf) => {
              const files = grantOf(() => shelf.run);
              return (
                <Group
                  data={{ "data-run": shelf.run }}
                  count={shelf.pictures.length}
                  ask={shelf.platform ? `On ${shelf.platform}, from the newest proof of the default branch.` : "From the newest proof of the default branch."}
                  title={<span class="r-mono">{shelf.check}</span>}
                >
                  <ul class="r-shelf">
                    <For each={shelf.pictures}>
                      {(picture) => {
                        const name = () => named(picture.name);
                        return (
                          <li data-picture={picture.name}>
                            <a href={props.main!.path}>
                              <span class="r-shot">
                                <Show when={!isText(picture) && files() && picture.after} fallback={<span class="r-text-thumb">{picture.summary}</span>}>
                                  {(after) => (
                                    <Show when={isFilm(picture)} fallback={<img src={fileUrl(files(), after())} alt="" loading="lazy" decoding="async" />}>
                                      <video
                                        src={fileUrl(files(), after())}
                                        muted
                                        playsinline
                                        preload="metadata"
                                        aria-hidden="true"
                                        onLoadedMetadata={(e) => {
                                          const v = e.currentTarget;
                                          if (Number.isFinite(v.duration)) v.currentTime = Math.max(0, v.duration - 0.05);
                                        }}
                                      />
                                    </Show>
                                  )}
                                </Show>
                              </span>
                              <span class="r-shot-name">
                                <b>{name().screen}</b> {name().rest}
                              </span>
                            </a>
                          </li>
                        );
                      }}
                    </For>
                  </ul>
                </Group>
              );
            }}
          </For>
        </div>
      </Show>
    </Show>
  );
}
