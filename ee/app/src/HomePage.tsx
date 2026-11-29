// The home page: for a signed in person what waits for them, their own works and the
// repositories they may see; for anyone else what Fearlezz is and a way to sign in.

import { For, Show, createResource, createSignal, onCleanup } from "solid-js";
import { ago } from "./ago";
import { type HomeState, homeOf } from "./home";
import { Icon } from "./icons";
import type { Home, Watched } from "./proof";
import { Row } from "./RepositoryPage";
import { TopBar } from "./Shell";

export function HomePage() {
  const [home] = createResource<HomeState>(homeOf);
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 30_000);
  onCleanup(() => clearInterval(tick));
  document.title = "Fearlezz";
  return (
    <>
      <TopBar crumbs={[]} />
      <main class="home">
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
            state.kind === "signed-out" ? (
              <SignedOut />
            ) : state.kind === "failed" ? (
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
    </>
  );
}

function SignedOut() {
  return (
    <section class="welcome">
      <h1>Proof of your agent's work</h1>
      <p>Tests, pictures and review of every change, live.</p>
      <a class="btn ok" href="/login?next=%2F" data-sign-in>
        Sign in with GitHub
      </a>
    </section>
  );
}

function SignedIn(props: { home: Home; now: number }) {
  return (
    <>
      <header class="hero">
        <h1>What waits for you</h1>
      </header>
      <Show
        when={props.home.waits.length > 0}
        fallback={
          <p class="calm" data-nothing-waits>
            <Icon name="check" size={16} /> Nothing waits for you.
          </p>
        }
      >
        <ol class="works" aria-label="What waits for you" data-section="waits">
          <For each={props.home.waits}>{(listed) => <Row listed={listed} now={props.now} repository />}</For>
        </ol>
      </Show>
      <Show when={props.home.mine.length > 0}>
        <section class="works-group" data-section="mine">
          <h2>
            Your work <span class="count">{props.home.mine.length}</span>
          </h2>
          <ol class="works" aria-label="Your work">
            <For each={props.home.mine}>{(listed) => <Row listed={listed} now={props.now} repository />}</For>
          </ol>
        </section>
      </Show>
      <section class="works-group" data-section="repositories">
        <h2>
          Repositories <span class="count">{props.home.repositories.length}</span>
        </h2>
        <Show
          when={props.home.repositories.length > 0}
          fallback={<p class="calm">No repository has sent a proof yet. One shows here once its CI proves a change.</p>}
        >
          <ol class="works" aria-label="Repositories">
            <For each={props.home.repositories}>{(watched) => <Repository watched={watched} now={props.now} />}</For>
          </ol>
        </Show>
      </section>
    </>
  );
}

/** One repository: where its default branch stands and what of it waits or fails. */
function Repository(props: { watched: Watched; now: number }) {
  const main = () => props.watched.main;
  const standing = () => main()?.standing ?? "none";
  return (
    <li class="work-row" data-repository={props.watched.repository} data-state={standing()}>
      <a href={`/${props.watched.repository}`}>
        <span class={`dot ${standing()}`} role="img" aria-label={main()?.word ?? "no run of its default branch yet"} />
        <span class="what">
          <span class="title">{props.watched.repository}</span>
          <span class="sub">
            <Show when={main()}>
              {(m) => (
                <span class="meta">
                  <span class="branch">{m().work.branch}</span> {m().word}
                </span>
              )}
            </Show>
            <Show when={props.watched.waiting > 0}>
              <span class="wait">{props.watched.waiting} waiting</span>
            </Show>
            <Show when={props.watched.failing > 0}>
              <span class="wait bad">{props.watched.failing} failing</span>
            </Show>
          </span>
        </span>
        <span class="when">
          <span class="ago">{ago(props.now - props.watched.active)}</span>
        </span>
      </a>
    </li>
  );
}
