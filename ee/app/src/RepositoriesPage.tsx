// The repositories page (`/repositories`), in the shell: every repository the person may see with
// where its default branch stands, then their own open work. What waits for them is the
// overview's to list; here one line leads there, by the overview's own count. Keys 1 and 2 jump
// to the two sections. Someone signed out sees the landing.

import { For, type JSX, Show, createComputed, createEffect, createMemo, createResource, createSignal, createUniqueId, on, onCleanup, onMount } from "solid-js";
import { ago } from "./ago";
import { Fill, Ghost, GhostRows } from "./Ghost";
import { homeOf } from "./home";
import { Icon } from "./icons";
import { Landing } from "./Landing";
import { gapLine } from "./needs";
import { Button } from "./parts/Button";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { TitleFooter } from "./parts/TitleBlock";
import type { Home, Listed, Watched } from "./proof";
import { type Said, keepReading } from "./reading";
import { asksKnown, detailOf, healthLine, inboxLine, mainStands, openLine, workStands } from "./repositories";
import { Conflict, Jumps, RepositoryName, Sheet, Standing, jump } from "./Sheet";
import { Frame, type Key } from "./shell/Frame";
import { paletteOpen, typing } from "./shell/Palette";
import "./repositories.css";

const SECTIONS = [
  { id: "repositories", short: "Repositories" },
  { id: "mine", short: "Your work" },
] as const;

export function RepositoriesPage() {
  const [first] = createResource(homeOf);
  createEffect(() => (document.title = first()?.kind === "signed-out" ? "Fearlezz" : "Repositories · Fearlezz"));
  return (
    <Show
      when={first()}
      keyed
      fallback={
        <Frame page="repositories" head={<Title />}>
          <Loader rows={4} label="Loading your repositories" />
        </Frame>
      }
    >
      {(state) => (state.kind === "signed-out" ? <Landing /> : <Repositories first={state} />)}
    </Show>
  );
}

function Title() {
  return <h1 class="rl-name-of-page" data-headline>Repositories</h1>;
}

/** The page of a signed in person, starting from what the host said `first`. */
function Repositories(props: { first: Said }) {
  const { said, home, now, read } = keepReading(props.first);
  const why = () => {
    const state = said();
    return state.kind === "failed" ? state.why : undefined;
  };
  const jumps = () => !!home()?.mine.length;
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (!jumps() || paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      const section = SECTIONS[Number(e.key) - 1];
      if (!section) return;
      e.preventDefault();
      jump(section.id);
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  const keys = (): Key[] => (jumps() ? [["1 and 2", "jump to a section"]] : []);
  return (
    <Frame
      page="repositories"
      live={said().kind === "home"}
      asks={home()?.asks.length}
      login={home()?.login}
      keys={keys()}
      head={<Head home={home()} stale={why()} read={read} jumps={jumps()} />}
    >
      <Show when={home()} fallback={<Unread why={why() ?? ""} read={read} />}>
        {(known) => <Lists home={known()} stale={!!why()} now={now()} />}
      </Show>
    </Frame>
  );
}

/** The page's name with the way to the overview, how the default branches stand, the jumps, and
 * why what is shown may be old (`stale`) or not all. */
function Head(props: { home: Home | undefined; stale: string | undefined; read: () => Promise<void>; jumps: boolean }) {
  const known = (home: Home) => !props.stale && !gapLine(home);
  return (
    <header class="rl-head">
      <div class="rl-title">
        <Title />
        <Show when={props.home}>{(home) => <Inbox asks={home().asks.length} known={known(home())} />}</Show>
        <Show when={props.jumps}>
          <Jumps sections={SECTIONS} />
        </Show>
      </div>
      <Show when={props.home}>
        {(home) => (
          <>
            <Show when={home().repositories.length > 0}>
              <Measure>{healthLine(home().repositories, known(home()))}</Measure>
            </Show>
            <Show
              when={props.stale}
              fallback={
                <Show when={gapLine(home())}>
                  {(gap) => (
                    <p class="rl-notice" role="status" data-unsure>
                      {gap()}
                    </p>
                  )}
                </Show>
              }
            >
              {(why) => (
                <div class="rl-notice" role="status" data-stale>
                  <span>{why()} This is what it said before.</span> <Retry read={props.read} />
                </div>
              )}
            </Show>
          </>
        )}
      </Show>
    </header>
  );
}

/** The way to the overview, with its count of asks. That nothing waits is only said when all of
 * it is `known` now; until then the head says what is missing. */
function Inbox(props: { asks: number; known: boolean }) {
  return (
    <Show when={props.asks > 0 || props.known}>
      <a class="rl-inbox" href="/" data-inbox>
        <Show when={props.asks > 0} fallback={inboxLine(0)}>
          <Mark level="strong" seed="inbox">
            {inboxLine(props.asks)}
          </Mark>
        </Show>
      </a>
    </Show>
  );
}

/** Asks the host again, and says so while it does. Once the host answers, asked here or not, the
 * button goes: the focus it had then goes on to the repositories, and nothing scrolls. */
function Retry(props: { read: () => Promise<void> }) {
  const [asking, setAsking] = createSignal(false);
  let button!: HTMLButtonElement;
  onCleanup(() => {
    // Before the button leaves the page, then after.
    if (document.activeElement !== button) return;
    queueMicrotask(() => {
      if (document.activeElement === document.body) document.getElementById("section-repositories")?.focus({ preventScroll: true });
    });
  });
  const again = async () => {
    setAsking(true);
    await props.read();
    setAsking(false);
  };
  return (
    <Button ref={button} kind="text" onClick={() => void again()} aria-disabled={asking()} data-retry>
      {asking() ? "Asking" : "Try again"}
    </Button>
  );
}

/** The host has not said anything yet of the person's repositories. */
function Unread(props: { why: string; read: () => Promise<void> }) {
  return (
    <div role="alert">
      <Sheet title="Repositories">
        <Ghost
          shape={<GhostRows rows={3} />}
          fill={
            <Fill pen icon={<Icon name="alert" />} action={<Retry read={props.read} />}>
              {props.why}
            </Fill>
          }
        />
      </Sheet>
    </div>
  );
}

function Section(props: { id: (typeof SECTIONS)[number]["id"]; name: string; children: JSX.Element }) {
  return (
    <section class="rp-section" id={`section-${props.id}`} data-section={props.id} tabindex="-1" aria-label={props.name}>
      {props.children}
    </section>
  );
}

/** Keeps the focus in a row that moves as `changed` does: moving puts the row in the page again,
 * and the browser then drops the focus. */
function keepFocus(changed: () => unknown) {
  let held: Element | null = null;
  // Before the rows move, then after.
  createComputed(on(changed, () => (held = document.activeElement)));
  createEffect(
    on(changed, () => {
      if (held instanceof HTMLElement && held.isConnected && document.activeElement === document.body) held.focus({ preventScroll: true });
    }),
  );
}

function Lists(props: { home: Home; stale: boolean; now: number }) {
  keepFocus(() => props.home);
  const repositories = () => props.home.repositories;
  const mine = () => props.home.mine;
  const numbered = (n: number) => (mine().length ? n : undefined);
  // Rows are named by value, so a read that changes nothing keeps every row and the focus in it.
  const watchedOf = (name: string) => createMemo<Watched>((had) => repositories().find((r) => r.repository === name) ?? had!);
  const workOf = (path: string) => createMemo<Listed>((had) => mine().find((w) => w.path === path) ?? had!);
  return (
    <div class="rp-sections">
      <Section id="repositories" name="Repositories">
        <Sheet n={numbered(1)} title="Repositories" sum="where each default branch stands">
          <Show
            when={repositories().length > 0}
            fallback={
              <Ghost
                shape={<GhostRows rows={3} />}
                // While not all is known the head says why, and one may still turn up.
                fill={gapLine(props.home) ? undefined : <Fill icon={<Icon name="branch" />}>No repository has sent a proof yet. One shows here once its CI proves a change.</Fill>}
              />
            }
          >
            <ul class="rp-rows" aria-label="Repositories">
              <For each={repositories().map((r) => r.repository)}>
                {(name) => {
                  const watched = watchedOf(name);
                  return <RepositoryRow watched={watched()} now={props.now} />;
                }}
              </For>
            </ul>
          </Show>
        </Sheet>
      </Section>
      <Show when={mine().length > 0}>
        <Section id="mine" name="Your work">
          <Sheet n={2} title="Your work" sum={`${mine().length} open`}>
            <ol class="rp-rows" aria-label="Your work">
              <For each={mine().map((w) => w.path)}>
                {(path) => {
                  const listed = workOf(path);
                  return <WorkRow listed={listed()} now={props.now} />;
                }}
              </For>
            </ol>
          </Sheet>
        </Section>
      </Show>
      {/* The footer counts what is known now: nothing when no repository is, or the host did not answer. */}
      <Show when={!props.stale && repositories().length > 0}>
        <TitleFooter
          cells={[
            { label: "signed in", value: props.home.login },
            { label: "repositories", value: String(repositories().length) },
            { label: "your open work", value: String(mine().length) },
            { label: "asks", value: asksKnown(props.home) },
          ]}
        />
      </Show>
    </div>
  );
}

/** One repository: its name, what of its open work waits or fails, and where its default branch
 * stands. The whole row leads to its page. */
function RepositoryRow(props: { watched: Watched; now: number }) {
  const main = () => props.watched.main;
  const about = createUniqueId();
  return (
    <li class="rl-row" data-repository={props.watched.repository} data-state={mainStands(props.watched)}>
      <span class="rl-what">
        <a class="rl-name" href={`/${props.watched.repository}`} aria-describedby={`${about}-detail ${about}-end`}>
          <RepositoryName repository={props.watched.repository} />
        </a>
        <span class="rl-detail" id={`${about}-detail`}>{openLine(props.watched)}</span>
      </span>
      <span class="rl-ago">{ago(props.now - props.watched.active)}</span>
      <span class="rl-end" id={`${about}-end`}>
        {/* The host may not know which branch that is just now, so this never says there is no run. */}
        <Show when={main()} fallback={<span class="rl-detail">no run of its default branch is known</span>}>
          {(m) => (
            <>
              <code>{m().work.branch}</code>
              <Show when={mainStands(props.watched) === "local"} fallback={<Standing listed={m()} />}>
                <LocalRun seed={m().path} />
              </Show>
            </>
          )}
        </Show>
      </span>
    </li>
  );
}

/** The mark of what only a local run says: that it is one, never how it went, since it proves nothing. */
function LocalRun(props: { seed: string }) {
  return (
    <Mark level="quiet" seed={props.seed}>
      local run
    </Mark>
  );
}

/** One open work of the person's: its title, where it is and what waits on it, and where it
 * stands. The whole row leads to its page. */
function WorkRow(props: { listed: Listed; now: number }) {
  const about = createUniqueId();
  return (
    <li class="rl-row" data-listed={props.listed.path} data-state={workStands(props.listed)}>
      <span class="rl-what">
        <a class="rl-name" href={props.listed.path} aria-describedby={`${about}-detail ${about}-end`}>
          {props.listed.work.pull?.title || props.listed.work.branch}
          <Show when={props.listed.work.pull}>{(pull) => <span class="rp-mono"> #{pull().number}</span>}</Show>
        </a>
        <span class="rl-detail" id={`${about}-detail`}>{detailOf(props.listed)}</span>
      </span>
      <span class="rl-ago">{ago(props.now - props.listed.active)}</span>
      <span class="rl-end" id={`${about}-end`}>
        <Show when={workStands(props.listed) === "local"} fallback={<Standing listed={props.listed} />}>
          <LocalRun seed={props.listed.path} />
        </Show>
        <Conflict listed={props.listed} />
      </span>
    </li>
  );
}
