// The repositories page: for a signed in person what waits for them, their own works and the
// repositories they may see; for anyone else what Fearlezz is and a way to sign in.

import { For, Show, createEffect, createResource, createSignal, onCleanup } from "solid-js";
import { ago } from "./ago";
import { FINDING, FINDS, type HomeState, homeOf, readHome } from "./home";
import { Icon } from "./icons";
import { Landing } from "./Landing";
import { Group, RepoName, Rows, StateIcon } from "./Rows";
import { gapLine } from "./needs";
import type { Home, Watched } from "./proof";
import { TopBar } from "./Shell";

export function HomePage() {
  const [home, { mutate }] = createResource<HomeState>(homeOf);
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 30_000);
  onCleanup(() => clearInterval(tick));
  // While the host still finds their repositories the page asks again, so what it says of them
  // comes true by itself. A read that fails keeps what is shown.
  let finds = 0;
  let reading = false;
  createEffect(() => {
    const state = home();
    if (state?.kind !== "home" || !state.home.finding) return;
    const again = setInterval(async () => {
      if (reading || finds >= FINDS || document.visibilityState !== "visible") return;
      finds += 1;
      reading = true;
      const next = await readHome();
      reading = false;
      if (next.kind !== "failed") mutate(next);
    }, FINDING);
    onCleanup(() => clearInterval(again));
  });
  document.title = "Fearlezz";
  // Someone signed out sees the landing page, which draws its own header.
  return (
    <Show when={home()?.kind !== "signed-out"} fallback={<Landing />}>
      <TopBar crumbs={[]} />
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
            state.kind === "failed" ? (
              <div class="empty">
                <Icon name="alert" size={22} />
                <p class="note">{state.why}</p>
              </div>
            ) : (
              state.kind === "home" && <SignedIn home={state.home} now={now()} />
            )
          }
        </Show>
      </main>
    </Show>
  );
}

/** What waits for a person, as the page's headline; `gap` is why more may wait. */
function waitsLine(n: number, gap?: string): string {
  if (n === 0) return gap ? "Not all is known yet" : "Nothing waits for you";
  return n === 1 ? "1 change waits for you" : `${n} changes wait for you`;
}

function SignedIn(props: { home: Home; now: number }) {
  const failing = () => props.home.repositories.reduce((n, r) => n + (r.main?.standing === "failed" ? 1 : 0), 0);
  const gap = () => gapLine(props.home);
  return (
    <div class="r-home">
      <header class="r-head r-home-head">
        <div class="r-head-name">
          <h1>{waitsLine(props.home.waits.length, gap())}</h1>
          <p class="r-hello">
            Signed in as <b>{props.home.login}</b>.{" "}
            <Show when={failing() > 0}>{failing() === 1 ? "1 default branch fails." : `${failing()} default branches fail.`}</Show>
          </p>
          <Show when={gap()}>
            <p class="r-hello" role="status" data-unsure>
              {gap()}
            </p>
          </Show>
        </div>
      </header>
      <Group
        title="Waits for you"
        tone="waits"
        count={props.home.waits.length}
        ask="Changes that ask something of you."
        data={{ "data-section": "waits" }}
      >
        <Show
          when={props.home.waits.length > 0}
          fallback={
            <Show when={!gap()} fallback={<p class="r-hello">Nothing in the repositories that are known.</p>}>
              <p class="r-calm" data-nothing-waits>
                <Icon name="check" size={16} /> You are all caught up.
              </p>
            </Show>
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
          fallback={
            <Show when={!gap()} fallback={<p class="r-hello">None is known yet.</p>}>
              <p class="r-calm">No repository has sent a proof yet. One shows here once its CI proves a change.</p>
            </Show>
          }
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
