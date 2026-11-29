// A repository's page: where its default branch stands, then every other work grouped by what
// it asks of a person (waits for a look, failing, running, passed, closed and folded), newest
// activity first in each, live. Each row leads to the work's page.

import { For, Match, Show, Switch, createSignal, onCleanup } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { ago } from "./ago";
import { Icon } from "./icons";
import { TopBar } from "./Shell";
import { type Status, connect } from "./live";
import type { Listed } from "./proof";
import { HealthTab } from "./HealthTab";
import { Looks } from "./LooksTab";
import { type GroupKind, ListingFeed, type Tab, type Works, sections, tabOf } from "./repository";

const TABS: { id: Tab; label: string }[] = [
  { id: "works", label: "Works" },
  { id: "looks", label: "Looks" },
  { id: "health", label: "Health" },
];

const HEADINGS: Record<GroupKind, string> = {
  waits: "Waits for a look",
  failing: "Failing",
  running: "Running",
  passed: "Passed",
  closed: "Closed",
};

export function RepositoryPage(props: { repository: string }) {
  const [status, setStatus] = createSignal<Status["kind"]>("connecting");
  const [gone, setGone] = createSignal("");
  const [list, setList] = createStore<{ state?: Works }>({});
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 30_000);
  const stop = connect(
    location.pathname,
    () => new ListingFeed(),
    (next: Status<Works>) => {
      setStatus(next.kind);
      if (next.kind === "live") setList("state", reconcile(next.state, { key: "path" }));
      if (next.kind === "gone") setGone(next.why);
    },
  );
  onCleanup(() => {
    stop();
    clearInterval(tick);
  });
  document.title = `${props.repository} · Fearlezz`;
  const [tab, setTab] = createSignal<Tab>(tabOf(location.hash));
  const hashed = () => setTab(tabOf(location.hash));
  window.addEventListener("hashchange", hashed);
  onCleanup(() => window.removeEventListener("hashchange", hashed));
  return (
    <>
      <TopBar crumbs={[{ label: list.state?.repository ?? props.repository }]} status={status()} />
      <main class="repository">
        <header class="hero">
          <h1>{list.state?.repository ?? props.repository}</h1>
        </header>
        <Show when={list.state && sections(list.state).main}>{(main) => <Main listed={main()} now={now()} />}</Show>
        <Show when={list.state}>
          <nav class="tabs" aria-label="What of the repository to show">
            <For each={TABS}>
              {(t) => (
                <a href={t.id === "works" ? "#" : `#${t.id}`} aria-current={tab() === t.id ? "page" : undefined} data-tab={t.id}>
                  {t.label}
                </a>
              )}
            </For>
          </nav>
        </Show>
        <Switch>
          <Match when={status() === "gone"}>
            <div class="empty">
              <Icon name="alert" size={22} />
              <p class="note">{gone()}</p>
            </div>
          </Match>
          <Match when={list.state && tab() === "looks"}>
            <Looks main={list.state && sections(list.state).main} />
          </Match>
          <Match when={list.state && tab() === "health"}>
            <HealthTab repository={list.state!.repository} now={now()} />
          </Match>
          <Match when={list.state?.works.length === 0}>
            <div class="empty">
              <Icon name="clock" size={22} />
              <p class="note">No works yet. A branch shows here once CI proves it.</p>
            </div>
          </Match>
          <Match when={list.state}>
            {(state) => {
              const laid = () => sections(state());
              return (
                <>
                  <For each={laid().groups}>
                    {(group) => {
                      const rows = () => (
                        <ol class="works" aria-label={HEADINGS[group.kind]}>
                          <For each={group.works}>{(listed) => <Row listed={listed} now={now()} />}</For>
                        </ol>
                      );
                      const heading = () => (
                        <>
                          {HEADINGS[group.kind]} <span class="count">{group.works.length}</span>
                        </>
                      );
                      return (
                        <Show
                          when={group.kind === "closed"}
                          fallback={
                            <section class="works-group" data-group={group.kind}>
                              <h2>{heading()}</h2>
                              {rows()}
                            </section>
                          }
                        >
                          <details class="works-group" data-group={group.kind}>
                            <summary>
                              <h2>{heading()}</h2>
                            </summary>
                            {rows()}
                          </details>
                        </Show>
                      );
                    }}
                  </For>
                </>
              );
            }}
          </Match>
          <Match when={true}>
            <div class="placeholder" aria-busy="true" aria-label="Connecting">
              <For each={[0, 1, 2, 3]}>{() => <span class="ph row" />}</For>
            </div>
          </Match>
        </Switch>
      </main>
    </>
  );
}

/** Where the default branch stands: one line under the repository's name, leading to its page. */
function Main(props: { listed: Listed; now: number }) {
  const standing = () => props.listed.standing;
  return (
    <a class="main-line" href={props.listed.path} data-main data-state={standing()}>
      <span class={`dot ${standing()}`} role="img" aria-label={props.listed.word} />
      <span class="branch">{props.listed.work.branch}</span>
      <span class={`word ${standing()}`}>{props.listed.word}</span>
      <Show when={props.listed.latest && props.listed.latest.failed > 0}>
        <span class="wait bad">{props.listed.latest!.failed} failed</span>
      </Show>
      <For each={props.listed.waits}>{(w) => <span class="wait">{w}</span>}</For>
      <span class="ago">{ago(props.now - props.listed.active)}</span>
    </a>
  );
}

/** One work, leading to its page; with `repository` its repository is named too. */
export function Row(props: { listed: Listed; now: number; repository?: boolean }) {
  const standing = () => props.listed.standing;
  const pull = () => props.listed.work.pull;
  const local = () => (props.listed.latest?.source.kind === "local" ? props.listed.latest.source.login || "a developer" : "");
  return (
    <li class="work-row" data-listed={props.listed.path} data-state={standing()}>
      <a href={props.listed.path}>
        <span class={`dot ${standing()}`} role="img" aria-label={props.listed.word} />
        <span class="what">
          <span class="title">
            <Show when={pull()} fallback={<span class="branch">{props.listed.work.branch}</span>}>
              {(p) => (
                <>
                  <span class="number">#{p().number}</span> {p().title}
                </>
              )}
            </Show>
          </span>
          <span class="sub">
            <Show when={props.repository}>
              <span class="meta repo">{props.listed.work.repository}</span>
            </Show>
            <Show when={pull()}>
              <span class="meta branch">{props.listed.work.branch}</span>
            </Show>
            <Show when={local()}>
              <span class="tag unproven" data-unproven title="The newest run is a local run: the agent's word, never reviewed">
                local, {local()}
              </span>
            </Show>
            <Show when={props.listed.latest && props.listed.latest.failed > 0 && standing() !== "failed"}>
              <span class="wait bad">{props.listed.latest!.failed} failed so far</span>
            </Show>
            <For each={props.listed.waits}>{(w) => <span class="wait">{w}</span>}</For>
          </span>
        </span>
        <span class="when">
          <span class={`word ${standing()}`}>{props.listed.word}</span>
          <span class="ago">{ago(props.now - props.listed.active)}</span>
        </span>
      </a>
    </li>
  );
}
