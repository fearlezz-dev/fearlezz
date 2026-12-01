// A repository's page: its name with where its default branch stands beside it, then every other
// work: a strip of how many stand where, and the works grouped by what they ask of a person
// (waits for a look, failing, running, passed, closed and folded), newest activity first in
// each, live. Each row leads to the work's page.

import { For, Match, Show, Switch, createSignal, onCleanup } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { ago } from "./ago";
import { Group, RepoName, Rows, StateIcon } from "./Rows";
import { Icon, type IconName } from "./icons";
import { TopBar } from "./Shell";
import { type Status, connect } from "./live";
import { inlined } from "./inline";
import type { Listed, ListedStanding, Listing } from "./proof";
import { HealthTab } from "./HealthTab";
import { Looks } from "./LooksTab";
import { type GroupKind, ListingFeed, type Tab, type Works, sections, tabOf } from "./repository";

const TABS: { id: Tab; label: string; icon: IconName }[] = [
  { id: "works", label: "Works", icon: "branch" },
  { id: "looks", label: "Looks", icon: "eye" },
  { id: "health", label: "Health", icon: "clock" },
];

/** What each group is called and what it asks of a person. */
const GROUPS: Record<GroupKind, { title: string; ask: string; tone: ListedStanding | "closed" }> = {
  waits: { title: "Waits for a look", ask: "Pictures, notes or a weakening wait for a person.", tone: "waits" },
  failing: { title: "Failing", ask: "The newest run failed or was stopped, or the head conflicts with its base.", tone: "failed" },
  running: { title: "Running", ask: "CI proves the newest push now.", tone: "running" },
  passed: { title: "Passed", ask: "Proven, and nothing waits.", tone: "passed" },
  closed: { title: "Closed", ask: "Pull requests closed or merged, and deleted branches.", tone: "closed" },
};

/** A group as the strip and its legend say it, by how many works are in it. */
const COUNTED: Record<GroupKind, (n: number) => string> = {
  waits: (n) => (n === 1 ? "waits for a look" : "wait for a look"),
  failing: () => "failing",
  running: () => "running",
  passed: () => "passed",
  closed: () => "closed",
};

export function RepositoryPage(props: { repository: string }) {
  const [status, setStatus] = createSignal<Status["kind"]>("connecting");
  const [gone, setGone] = createSignal("");
  const [list, setList] = createStore<{ state?: Works }>({});
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 30_000);
  // The listing the host put in the page draws it at once; the live connection follows.
  const first = inlined<Listing>();
  const drawn = first?.kind === "snapshot" ? new ListingFeed().take(first) : undefined;
  if (drawn) setList("state", drawn);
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
      <main class="repository r-page">
        <header class="r-head">
          <div class="r-head-name">
            <h1>
              <RepoName repository={list.state?.repository ?? props.repository} avatar={44} />
            </h1>
            <Show when={list.state}>
              <nav class="r-tabs" aria-label="What of the repository to show">
                <For each={TABS}>
                  {(t) => (
                    <a href={t.id === "works" ? "#" : `#${t.id}`} aria-current={tab() === t.id ? "page" : undefined} data-tab={t.id}>
                      <Icon name={t.icon} size={15} />
                      {t.label}
                    </a>
                  )}
                </For>
              </nav>
            </Show>
          </div>
          <Show when={list.state && sections(list.state).main}>{(main) => <Main listed={main()} now={now()} />}</Show>
        </header>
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
          <Match when={list.state}>{(state) => <WorksTab state={state()} now={now()} />}</Match>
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

/** Every work but the default branch's: how many stand where, as a strip, then each group. */
function WorksTab(props: { state: Works; now: number }) {
  const laid = () => sections(props.state);
  const open = () => laid().groups.filter((g) => g.kind !== "closed");
  const total = () => open().reduce((n, g) => n + g.works.length, 0);
  const [closedOpen, setClosedOpen] = createSignal(false);
  const said = () => open().map((g) => `${g.works.length} ${COUNTED[g.kind](g.works.length)}`).join(", ");
  const jump = (kind: GroupKind) => document.getElementById(`group-${kind}`)?.scrollIntoView({ behavior: "smooth", block: "start" });
  return (
    <div class="r-works">
      <Show when={total() > 0}>
        <div class="r-overview">
          <div class="r-strip" role="img" aria-label={said()}>
            <For each={open()}>{(g) => <span class={`is-${GROUPS[g.kind].tone}`} style={{ "flex-grow": g.works.length }} />}</For>
          </div>
          <ul class="r-legend">
            <For each={open()}>
              {(g) => (
                <li>
                  <button type="button" onClick={() => jump(g.kind)}>
                    <span class={`r-swatch is-${GROUPS[g.kind].tone}`} aria-hidden="true" />
                    <b>{g.works.length}</b> {COUNTED[g.kind](g.works.length)}
                  </button>
                </li>
              )}
            </For>
          </ul>
        </div>
      </Show>
      <For each={laid().groups}>
        {(group) => {
          const meta = GROUPS[group.kind];
          const closed = group.kind === "closed";
          return (
            <Group
              id={`group-${group.kind}`}
              data={{ "data-group": group.kind }}
              tone={meta.tone}
              count={group.works.length}
              ask={meta.ask}
              title={
                closed ? (
                  <button type="button" class="r-fold" aria-expanded={closedOpen()} onClick={() => setClosedOpen(!closedOpen())}>
                    <Icon name="chevron" size={15} />
                    {meta.title}
                  </button>
                ) : (
                  meta.title
                )
              }
            >
              <Show when={!closed || closedOpen()} fallback={<p class="r-folded">{group.works.length === 1 ? "1 work" : `${group.works.length} works`}, folded.</p>}>
                <Rows label={meta.title} works={group.works} now={props.now} />
              </Show>
            </Group>
          );
        }}
      </For>
    </div>
  );
}

/** Where the default branch stands, beside the repository's name, leading to its page. */
function Main(props: { listed: Listed; now: number }) {
  const standing = () => props.listed.standing;
  const failed = () => props.listed.latest?.failed ?? 0;
  return (
    <a class={`r-main is-${standing()}`} href={props.listed.path} data-main data-state={standing()}>
      <span class="r-main-top">
        <span class="r-branch">
          <Icon name="branch" size={13} />
          {props.listed.work.branch}
        </span>
        <span class="r-ago">{ago(props.now - props.listed.active)}</span>
      </span>
      <span class="r-main-word">
        <StateIcon standing={standing()} word={props.listed.word} size="big" />
        {props.listed.word}
      </span>
      <Show when={failed() > 0 || props.listed.waits.length > 0}>
        <span class="r-main-more">
          <Show when={failed() > 0}>
            <span class="r-tag is-bad">{failed() === 1 ? "1 check failed" : `${failed()} checks failed`}</span>
          </Show>
          <For each={props.listed.waits}>{(w) => <span class="r-ask">{w}</span>}</For>
        </span>
      </Show>
    </a>
  );
}
