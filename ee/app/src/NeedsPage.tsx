// What needs you: the overview every page's Esc returns to. One column per kind of thing a
// person has to do, the longest waiting first, each card leading to where they do it (1 to 5 jump
// to a column, j k h l move, Enter opens, G opens the pull request). What CI or an agent has to
// do first is no card: with nothing to do the page says so, and what goes on by itself.
//
// The host says what waits; the page asks it again every `EVERY` while it is shown, and at once
// when a person comes back to it.

import { For, Match, Show, Switch, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { Sketch } from "./draw/Sketch";
import { box } from "./draw/pencil";
import { type HomeState, readHome } from "./home";
import { type Column, asksLine, columns, from, keyOf, leadsTo, measureLine, gapLine, moveOf, moved, proving, pullOf, quietLine, tabTitle, titleOf } from "./needs";
import { LinkButton } from "./parts/Button";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { TitleFooter } from "./parts/TitleBlock";
import type { AskKind, Home, Waiting } from "./proof";
import { Frame, type Key } from "./shell/Frame";
import { paletteOpen, typing } from "./shell/Palette";
import "./needs.css";

/** How long a shown page keeps what the host said, in milliseconds. */
const EVERY = 20_000;
/** The same while the host still finds the person's repositories, a few each time it is asked. */
const FINDING = 3_000;
/** How many of those quick reads a page makes: enough to hear of every repository the host
 * considers. A GitHub that never answers is then asked as seldom as ever. */
const FINDS = 40;

/** What the host said of the signed in person: their home, or why it could not say. */
type Said = Exclude<HomeState, { kind: "signed-out" }>;

/** The overview, starting from what the host said `first`. */
export function NeedsPage(props: { first: Said }) {
  const [said, setSaid] = createSignal<Said>(props.first);
  // The last home the host gave: a read that fails keeps it, and the band says Offline.
  const [home, setHome] = createSignal(props.first.kind === "home" ? props.first.home : undefined);
  const [now, setNow] = createSignal(Date.now() / 1000);
  const [reads, setReads] = createSignal(0);
  let reading = false;
  const read = async () => {
    if (reading || document.visibilityState !== "visible") return;
    reading = true;
    const next = await readHome();
    reading = false;
    setReads((n) => n + 1);
    setNow(Date.now() / 1000);
    // Signed out elsewhere: the page opened again is what anyone sees.
    if (next.kind === "signed-out") return location.reload();
    setSaid(next);
    if (next.kind === "home") setHome(next.home);
  };
  onMount(() => {
    const back = () => void read();
    // A page the browser kept and shows again, as after Back.
    const kept = (e: PageTransitionEvent) => {
      if (e.persisted) back();
    };
    const every = createMemo(() => (home()?.finding && reads() < FINDS ? FINDING : EVERY));
    createEffect(() => {
      const again = setInterval(back, every());
      onCleanup(() => clearInterval(again));
    });
    document.addEventListener("visibilitychange", back);
    window.addEventListener("focus", back);
    window.addEventListener("pageshow", kept);
    onCleanup(() => {
      document.removeEventListener("visibilitychange", back);
      window.removeEventListener("focus", back);
      window.removeEventListener("pageshow", kept);
    });
  });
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
      <Show when={home()} fallback={<Unread why={why()} />}>
        {(known) => (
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
    <div class="ny-overview">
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
      <TitleFooter
        cells={[
          { label: "signed in", value: props.home.login },
          { label: "CI proves, of yours", value: String(proving(props.home.mine)) },
          { label: "repositories", value: String(props.home.repositories.length) },
          { label: "asks", value: String(asks().length) },
        ]}
      />
    </div>
  );
}

/** One ask: the change, where it comes from, what it asks and what a click does. The whole card
 * leads where its title does; its second link is the other place, the proof of a merge or the
 * pull request of anything else. */
function AskCard(props: { ask: Waiting; now: number; current: boolean }) {
  const to = () => leadsTo(props.ask);
  const tab = (away: boolean) => (away ? { target: "_blank", rel: "noopener noreferrer", "data-pull": "" } : {});
  return (
    <article class="ny-card" data-ask={keyOf(props.ask)} data-current={props.current ? "" : undefined} aria-current={props.current ? "true" : undefined}>
      <Show when={props.current}>
        <Sketch seed={`ask ${keyOf(props.ask)}`} pad={6} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 4, 1.1), width: 1.8, color: "var(--chalk)" }] }]} />
      </Show>
      <div class="over ny-card-in">
        <a class="ny-card-title" href={to().href} {...tab(to().away)} data-open>
          {titleOf(props.ask)}
        </a>
        <span class="ny-card-from">{from(props.ask, props.now)}</span>
        <span class="ny-card-ask">{props.ask.words}</span>
        <span class="ny-card-foot">
          <span class="ny-card-does">{to().does}</span>
          <a class="ny-link" href={to().away ? props.ask.path : pullOf(props.ask)} {...tab(!to().away)}>
            {to().away ? "Its proof" : "GitHub"}
          </a>
        </span>
      </div>
    </article>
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
    <div class="ny-alone" data-empty>
      <div class="bp-hatched ny-empty-cut">
        <div class="ny-empty">
          <h1 data-headline>Nothing needs you</h1>
          <p>{quietLine(props.home.mine)}</p>
          <LinkButton kind="outline" keyHint="R" href="/repositories">
            Your repositories
          </LinkButton>
        </div>
      </div>
    </div>
  );
}

/** The host has not found every repository of the person yet, and none it has asks for them. */
function Finding() {
  return (
    <div class="ny-alone" data-finding>
      <div class="ny-empty" role="status">
        <h1 data-headline>Finding your repositories</h1>
        <p>What waits for you shows here as they are found.</p>
      </div>
    </div>
  );
}

/** The host could not say what waits, which is not the same as nothing waiting. */
function Unread(props: { why: string }) {
  return (
    <div class="ny-alone" data-unread>
      <div class="ny-empty" role="alert">
        <h1 data-headline>Not known right now</h1>
        <p>{props.why} This page keeps asking.</p>
      </div>
    </div>
  );
}
