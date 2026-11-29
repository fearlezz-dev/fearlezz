// The Looks tab of a repository page: every picture its default branch shows now, from the
// newest proven run of it, by check. Each leads to the branch's work page.

import { For, Show, createResource } from "solid-js";
import { fileUrl, grantOf } from "./grant";
import { Icon } from "./icons";
import { looksOf } from "./looks";
import { isFilm, isText } from "./pictures";
import type { Listed, Live } from "./proof";

/** Asks the host for the work at `path` as its page's live connection starts. */
async function snapshotOf(path: string) {
  const answer = await fetch(`/live${path}`, { credentials: "same-origin" });
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  const live = (await answer.json()) as Live;
  return live.kind === "snapshot" ? looksOf(live) : undefined;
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
        when={looks()}
        fallback={
          <div class="empty">
            <Icon name="eye" size={22} />
            <p class="note">{looks.error ? "The pictures could not be loaded; try again." : "No proof of the default branch took a picture yet."}</p>
          </div>
        }
      >
        {(shown) => {
          const files = grantOf(() => shown().run.id);
          return (
            <div class="looks" data-run={shown().run.id}>
              <For each={shown().shelves}>
                {(shelf) => (
                  <section class="works-group">
                    <h2>
                      {shelf.check} <span class="count">{shelf.pictures.length}</span>
                    </h2>
                    <ul class="shelf">
                      <For each={shelf.pictures}>
                        {(picture) => (
                          <li class="look-tile" data-picture={picture.name}>
                            <a href={props.main!.path}>
                              <span class="look-shot">
                                <Show when={!isText(picture) && files() && picture.after} fallback={<span class="text-thumb">{picture.summary}</span>}>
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
                              <span class="name">{picture.name}</span>
                            </a>
                          </li>
                        )}
                      </For>
                    </ul>
                  </section>
                )}
              </For>
            </div>
          );
        }}
      </Show>
    </Show>
  );
}
