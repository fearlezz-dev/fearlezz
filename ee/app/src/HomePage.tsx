// The home page: for a signed in person what waits for them, their own works and the
// repositories they may see, and a way to their board of agent sessions; for anyone else what
// Fearlezz is and a way to sign in.

import { For, Show, createResource, createSignal, onCleanup } from "solid-js";
import { ago } from "./ago";
import { type HomeState, homeOf } from "./home";
import { Icon } from "./icons";
import { Landing } from "./Landing";
import { Group, RepoName, Rows, StateIcon } from "./Rows";
import type { Home, Watched } from "./proof";
import { TopBar } from "./Shell";

export function HomePage() {
  const [home] = createResource<HomeState>(homeOf);
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 30_000);
  onCleanup(() => clearInterval(tick));
  document.title = "Fearlezz";
  // Someone signed out sees the landing page, which draws its own header.
  return (
    <Show when={home()?.kind !== "signed-out"} fallback={<Landing />}>
      <TopBar crumbs={[]}>
        {/* The board of the person's agent sessions, which only they see. */}
        <Show when={home()?.kind === "home"}>
          <a class="bar-link" href="/board" data-board-link>
            Board
          </a>
        </Show>
      </TopBar>
      <main class="home r-page">
        <Show
          when={home()}
          keyed
          fallback={
            <div class="placeholder" aria-busy="true" aria-label="Loading">
              <For each={[0, 1, 2]}>{() => <span class="ph row" />}</For>
            </div>
          }
        >
          {(state) =>
            state.kind === "signed-out" ? null : state.kind === "failed" ? (
              <div class="empty">
                <Icon name="alert" size={22} />
                <p class="note">{state.why}</p>
              </div>
            ) : (
              <SignedIn home={state.home} now={now()} />
            )
          }
        </Show>
      </main>
    </Show>
  );
}

/** What waits for a person, as the page's headline. */
function waitsLine(n: number): string {
  if (n === 0) return "Nothing waits for you";
  return n === 1 ? "1 change waits for you" : `${n} changes wait for you`;
}

function SignedIn(props: { home: Home; now: number }) {
  const failing = () => props.home.repositories.reduce((n, r) => n + (r.main?.standing === "failed" ? 1 : 0), 0);
  return (
    <div class="r-home">
      <header class="r-head r-home-head">
        <div class="r-head-name">
          <h1>{waitsLine(props.home.waits.length)}</h1>
          <p class="r-hello">
            Signed in as <b>{props.home.login}</b>.{" "}
            <Show when={failing() > 0}>{failing() === 1 ? "1 default branch fails." : `${failing()} default branches fail.`}</Show>
          </p>
        </div>
      </header>
      <Group
        title="Waits for you"
        tone="waits"
        count={props.home.waits.length}
        ask="Changes whose pictures, notes or weakenings you may answer."
        data={{ "data-section": "waits" }}
      >
        <Show
          when={props.home.waits.length > 0}
          fallback={
            <p class="r-calm" data-nothing-waits>
              <Icon name="check" size={16} /> You are all caught up.
            </p>
          }
        >
          <Rows label="What waits for you" works={props.home.waits} now={props.now} repository />
        </Show>
      </Group>
      <Show when={props.home.mine.length > 0}>
        <Group title="Your work" tone="plain" count={props.home.mine.length} ask="Your pull requests and your local runs." data={{ "data-section": "mine" }}>
          <Rows label="Your work" works={props.home.mine} now={props.now} repository />
        </Group>
      </Show>
      <Group
        title="Repositories"
        tone="plain"
        count={props.home.repositories.length}
        ask="Where each default branch stands."
        data={{ "data-section": "repositories" }}
      >
        <Show
          when={props.home.repositories.length > 0}
          fallback={<p class="r-calm">No repository has sent a proof yet. One shows here once its CI proves a change.</p>}
        >
          <ul class="r-cards" aria-label="Repositories">
            <For each={props.home.repositories}>{(watched) => <Repository watched={watched} now={props.now} />}</For>
          </ul>
        </Show>
      </Group>
    </div>
  );
}

/** One repository: where its default branch stands and what of it waits or fails. */
function Repository(props: { watched: Watched; now: number }) {
  const main = () => props.watched.main;
  const standing = () => main()?.standing ?? "none";
  return (
    <li class="r-card" data-repository={props.watched.repository} data-state={standing()}>
      <a href={`/${props.watched.repository}`}>
        <span class="r-card-name">
          <RepoName repository={props.watched.repository} avatar={28} />
        </span>
        <span class="r-card-main">
          <StateIcon standing={standing()} word={main()?.word ?? "no run of its default branch yet"} />
          <Show when={main()} fallback={<span class="r-quiet">No run of its default branch yet</span>}>
            {(m) => (
              <span>
                <span class="r-mono">{m().work.branch}</span> <span class={`r-word is-${standing()}`}>{m().word}</span>
              </span>
            )}
          </Show>
        </span>
        <span class="r-card-foot">
          <Show when={props.watched.waiting > 0}>
            <span class="r-ask">{props.watched.waiting} waiting</span>
          </Show>
          <Show when={props.watched.failing > 0}>
            <span class="r-tag is-bad">{props.watched.failing} failing</span>
          </Show>
          <span class="r-ago">{ago(props.now - props.watched.active)}</span>
        </span>
      </a>
    </li>
  );
}
