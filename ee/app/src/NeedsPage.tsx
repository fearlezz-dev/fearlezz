// What needs you: the overview every page's Esc returns to. One column per kind of thing a
// person has to do, the longest waiting first, each card leading to where they do it (1 to 5 jump
// to a column, j k h l move, Enter opens, G opens the pull request). What CI or an agent has to
// do first is no card: with nothing to do the page says so, and what goes on by itself.
//
// Pull requests whose workflows wait to be started on GitHub are one quiet line below, no card and
// in no count (`Starts`). It also says where some may wait that the host could not read.
//
// The host says what waits; the page reads it again while it is shown and when a person comes back
// to it (`keepReading`).

import { For, Match, Show, Switch, createComputed, createEffect, createMemo, createSignal, on, onCleanup, onMount } from "solid-js";
import { Sketch } from "./draw/Sketch";
import { box } from "./draw/pencil";
import { type Column, asksLine, columns, from, keyOf, leadsTo, measureLine, gapLine, moveOf, moved, proving, pullOf, quietHead, quietLine, startsShown, startsUnreadLine, tabTitle, titleOf } from "./needs";
import { LinkButton } from "./parts/Button";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { TitleFooter } from "./parts/TitleBlock";
import type { AskKind, Home, Start, Waiting } from "./proof";
import { type Said, keepReading } from "./reading";
import { Frame, type Key } from "./shell/Frame";
import { paletteOpen, typing } from "./shell/Palette";
import "./needs.css";

/** The overview, starting from what the host said `first`. */
export function NeedsPage(props: { first: Said }) {
  // The last home the host gave: a read that fails keeps it, and the band says Offline.
  const { said, home, now } = keepReading(props.first);
  const cols = createMemo(() => columns(home()?.asks ?? []));
  const asks = () => home()?.asks.length;
  const why = () => {
    const state = said();
    return state.kind === "failed" ? state.why : "";
  };
  createEffect(() => {
    document.title = tabTitle(asks() ?? 0);
  });
  const keys = (): Key[] => {
    if (!home()) return [];
    if (!asks()) return gapLine(home()!) ? [] : [["R", "repositories"]];
    return [
      [cols().length > 1 ? `1 to ${cols().length}` : "1", "jump to a column"],
      ["j k h l", "move"],
      ["Enter", "open"],
      ["G", "on GitHub"],
    ];
  };
  return (
    <Frame page="overview" live={said().kind === "home"} asks={asks()} keys={keys()}>
      <Show
        when={home()}
        fallback={
          <div class="ny-alone">
            <Unread why={why()} />
          </div>
        }
      >
        {(known) => (
          <div class={asks() ? "ny-overview" : "ny-alone"}>
            <Switch fallback={<Overview cols={cols()} home={known()} now={now()} />}>
              <Match when={!asks() && known().unsure > 0}>
                <Unread why={`${gapLine(known())} If this stays, sign out and in again.`} />
              </Match>
              <Match when={!asks() && known().finding}>
                <Finding />
              </Match>
              <Match when={!asks()}>
                <Empty home={known()} />
              </Match>
            </Switch>
            {/* One line whatever stands above it, so the last ask leaving or a first one coming
                keeps the focus in it, and the rest of it open. */}
            <Starts home={known()} />
            <Show when={asks()}>
              <TitleFooter
                cells={[
                  { label: "signed in", value: known().login },
                  { label: "CI proves, of yours", value: String(proving(known().mine)) },
                  { label: "repositories", value: String(known().repositories.length) },
                  { label: "asks", value: String(asks()) },
                ]}
              />
            </Show>
          </div>
        )}
      </Show>
    </Frame>
  );
}

/** Answers keys while the page has them: nothing covers it, nobody types and no other key is
 * held. `handle` says whether it took the key. */
function onKeys(handle: (e: KeyboardEvent) => boolean) {
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      if (handle(e)) e.preventDefault();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
}

/** Follows a link of the card `key`, as a click on it does, so one that leads away opens a tab:
 * where the card leads, or its pull request on GitHub. */
function follow(key: string | undefined, link: "[data-open]" | "[data-pull]") {
  document.querySelector<HTMLAnchorElement>(`[data-ask="${CSS.escape(key ?? "")}"] ${link}`)?.click();
}

/** The columns with a card per ask. */
function Overview(props: { cols: Column[]; home: Home; now: number }) {
  const [picked, setPicked] = createSignal<string>();
  // The current card stays an ask that waits; one that left hands its place to the first.
  const current = () => {
    const keys = props.cols.flatMap((c) => c.asks.map(keyOf));
    return keys.find((k) => k === picked()) ?? keys[0];
  };
  onKeys((e) => {
    const move = moveOf(e.key);
    if (move !== undefined) {
      setPicked(moved(props.cols, current(), move));
      document.querySelector("[data-ask][data-current]")?.scrollIntoView({ block: "nearest" });
      return true;
    }
    if (e.key === "g" || e.key === "G") {
      follow(current(), "[data-pull]");
      return true;
    }
    // A focused link or button takes its own Enter.
    if (e.key !== "Enter" || (e.target instanceof Element && e.target.closest("a, button"))) return false;
    follow(current(), "[data-open]");
    return true;
  });
  const asks = () => props.home.asks;
  // Named by value, so a read that changes nothing keeps every card and the focus in it.
  const kinds = () => props.cols.map((c) => c.kind);
  const columnOf = (kind: AskKind) => createMemo<Column>((had) => props.cols.find((c) => c.kind === kind) ?? had!);
  const askOf = (key: string) => createMemo<Waiting>((had) => asks().find((a) => keyOf(a) === key) ?? had!);
  return (
    <>
      <header class="ny-head">
        <div class="ny-title">
          <h1 data-headline>Needs you</h1>
          <Mark level="strong">{asksLine(asks().length)}</Mark>
        </div>
        <Measure>{measureLine(asks(), props.now)}</Measure>
        <Show when={gapLine(props.home)}>
          <p class="ny-unsure" role="status" data-unsure>
            {gapLine(props.home)}
          </p>
        </Show>
      </header>
      <div class="ny-cols" style={{ "--cols": String(props.cols.length) }}>
        <For each={kinds()}>
          {(kind, i) => {
            const col = columnOf(kind);
            return (
              <section class="ny-col" data-kind={kind} aria-label={col().name}>
                <h2 class="ny-col-head">
                  <kbd>{i() + 1}</kbd>
                  {col().name}
                  <span class="ny-n">{col().asks.length}</span>
                </h2>
                <For each={col().asks.map(keyOf)}>
                  {(key) => {
                    const ask = askOf(key);
                    return <AskCard ask={ask()} now={props.now} current={key === current()} />;
                  }}
                </For>
              </section>
            );
          }}
        </For>
      </div>
    </>
  );
}

/** One ask: the change, where it comes from, what it asks and what a click does. The whole card
 * leads where its title does; its second link opens the pull request on GitHub. */
function AskCard(props: { ask: Waiting; now: number; current: boolean }) {
  const to = () => leadsTo(props.ask);
  return (
    <article class="ny-card" data-ask={keyOf(props.ask)} data-current={props.current ? "" : undefined} aria-current={props.current ? "true" : undefined}>
      <Show when={props.current}>
        <Sketch seed={`ask ${keyOf(props.ask)}`} pad={6} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 4, 1.1), width: 1.8, color: "var(--chalk)" }] }]} />
      </Show>
      <div class="over ny-card-in">
        <a class="ny-card-title" href={to().href} data-open>
          {titleOf(props.ask)}
        </a>
        <span class="ny-card-from">{from(props.ask, props.now)}</span>
        <span class="ny-card-ask">{props.ask.words}</span>
        <span class="ny-card-foot">
          <span class="ny-card-does">{to().does}</span>
          <a class="ny-link" href={pullOf(props.ask)} target="_blank" rel="noopener noreferrer" data-pull>
            GitHub
          </a>
        </span>
      </div>
    </article>
  );
}

/** The pull requests whose workflows GitHub holds until someone starts them: one quiet line, apart
 * from the asks and their count, each link leading to where GitHub starts them. */
function Starts(props: { home: Home }) {
  const [all, setAll] = createSignal(false);
  const starts = () => props.home.starts;
  const said = createMemo(() => startsShown(starts(), all()));
  const unread = () => startsUnreadLine(props.home);
  let line: HTMLElement | undefined;
  // When all it shows went too old to show, the focus in it goes to what it says instead, and back
  // to the links once they are read again. Asked before either leaves, moved after.
  createComputed(
    on(
      () => [starts().length > 0, !!unread()],
      () => {
        if (!line?.contains(document.activeElement)) return;
        queueMicrotask(() => {
          if (document.activeElement !== document.body) return;
          line?.querySelector<HTMLElement>("[data-start], [data-starts-unread]")?.focus();
        });
      },
      { defer: true },
    ),
  );
  return (
    <Show when={starts().length > 0 || unread()}>
      <section ref={line} class="ny-starts" aria-labelledby="ny-starts" data-starts>
        <h2 id="ny-starts">Workflows to start on GitHub</h2>
        <ul role="list">
          {/* One list, named by address, so a link stays the same one, and keeps the focus, whatever
              else comes or goes. */}
          <For each={said().shown.map((s) => s.url)}>
            {(url) => {
              const start = createMemo<Start>((had) => starts().find((s) => s.url === url) ?? had!);
              const name = () => `${start().repository} #${start().pull}`;
              return (
                <li>
                  <a href={url} target="_blank" rel="noopener noreferrer" data-start>
                    {/* The title a mouse shows, kept from the link itself, which would say it twice. */}
                    <span title={start().title} aria-hidden="true">
                      {name()}
                    </span>
                    <span class="visually-hidden">
                      {name()}: {start().title}
                    </span>
                  </a>
                </li>
              );
            }}
          </For>
        </ul>
        <Show when={said().more > 0}>
          <Rest more={said().more} all={all()} toggle={() => setAll(!all())} />
        </Show>
        <Show when={unread()}>
          <p role="status" tabindex="-1" data-starts-unread>
            {unread()}
          </p>
        </Show>
      </section>
    </Show>
  );
}

/** Opens and closes the rest of the workflows to start. When a read leaves no rest while this has the
 * focus, the last link before it takes the focus, which would else start over at the page's top. */
function Rest(props: { more: number; all: boolean; toggle: () => void }) {
  let button!: HTMLButtonElement;
  onCleanup(() => {
    if (document.activeElement !== button) return;
    const line = button.closest("[data-starts]");
    // Once the page shows what was read; a line that left with it has no link to take it.
    queueMicrotask(() => {
      if (line?.isConnected) [...line.querySelectorAll<HTMLAnchorElement>("[data-start]")].at(-1)?.focus();
    });
  });
  return (
    <button ref={button} type="button" aria-expanded={props.all} onClick={() => props.toggle()}>
      {props.all ? "Show fewer" : `${props.more} more`}
    </button>
  );
}

/** Nothing for the person to do, and what goes on by itself. */
function Empty(props: { home: Home }) {
  onKeys((e) => {
    if (e.key !== "r" && e.key !== "R") return false;
    location.assign("/repositories");
    return true;
  });
  return (
    <div class="bp-hatched ny-empty-cut" data-empty>
      <div class="ny-empty">
        <h1 data-headline>{quietHead(props.home)}</h1>
        <p>{quietLine(props.home.mine)}</p>
        <LinkButton kind="outline" keyHint="R" href="/repositories">
          Your repositories
        </LinkButton>
      </div>
    </div>
  );
}

/** The host has not found every repository of the person yet, and none it has asks for them. */
function Finding() {
  return (
    <div class="ny-empty" role="status" data-finding>
      <h1 data-headline>Finding your repositories</h1>
      <p>What waits for you shows here as they are found.</p>
    </div>
  );
}

/** The host could not say what waits, which is not the same as nothing waiting. */
function Unread(props: { why: string }) {
  return (
    <div class="ny-empty" role="alert" data-unread>
      <h1 data-headline>Not known right now</h1>
      <p>{props.why} This page keeps asking.</p>
    </div>
  );
}
