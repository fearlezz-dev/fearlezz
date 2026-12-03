// The board: what all of a person's agents are doing now, live from their space on the host.
// Sessions that need the person come first, longest waiting first; then those at work, those
// gone quiet and those that ended today. Each row says the agent, where it works, how long it
// has stood there and how many turns it took, and leads to the work it is on. The board sits in
// the shell: its sessions are the sidebar, which j and k move through and Enter opens.

import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";
import { ago } from "./ago";
import { type Status, connect } from "./live";
import { Card, type CardLevel, Inner } from "./parts/Card";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { Sketch } from "./draw/Sketch";
import { box } from "./draw/pencil";
import { Frame } from "./shell/Frame";
import { Sidebar } from "./shell/Sidebar";
import { type Board, BoardFeed, type GroupKind, type Shown, agentName, grouped, keyOf, needsLine, parentOf, standingWord, startOfDay } from "./space";
import "./space.css";

/** What each group is called and how much attention its card asks. */
const GROUPS: Record<GroupKind, { title: string; level: CardLevel }> = {
  needs: { title: "Needs you", level: "needs" },
  working: { title: "Working", level: "normal" },
  quiet: { title: "Quiet", level: "quiet" },
  ended: { title: "Ended today", level: "quiet" },
};

export function BoardPage() {
  const [status, setStatus] = createSignal<Status["kind"]>("connecting");
  const [gone, setGone] = createSignal("");
  const [board, setBoard] = createSignal<Board>();
  // How long each session has stood where it stands moves on as time passes.
  const [now, setNow] = createSignal(Date.now());
  const tick = setInterval(() => setNow(Date.now()), 30_000);
  const stop = connect(location.pathname, () => new BoardFeed(), (next: Status<Board>) => {
    setStatus(next.kind);
    if (next.kind === "live") setBoard(next.state);
    if (next.kind === "gone") setGone(next.why);
  });
  onCleanup(() => {
    stop();
    clearInterval(tick);
  });
  document.title = "Board · Fearlezz";
  const groups = createMemo(() => grouped(board()?.sessions ?? [], startOfDay(now()), now()));
  const count = (kind: GroupKind) => groups().find((g) => g.kind === kind)?.sessions.length ?? 0;
  // Every row in the order the groups show them: the sidebar's items, by their keys.
  const rows = createMemo(() => groups().flatMap((g) => g.sessions));
  const keys = createMemo(() => rows().map(keyOf));
  const places = createMemo(() => new Map(keys().map((k, i) => [k, i])));
  const placeOf = (s: Shown) => places().get(keyOf(s)) ?? -1;
  const shown = () => status() !== "gone" && (board()?.sessions.length ?? 0) > 0;
  return (
    <Frame
      page="board"
      live={status() === "connecting" ? undefined : status() === "live"}
      keys={
        shown()
          ? [
              ["j k", "move"],
              ["Enter", "open its work"],
            ]
          : []
      }
      head={
        <Show when={shown()}>
          <header class="b-head">
            <h1 data-headline>{needsLine(count("needs"))}</h1>
            <p>{summary(count("working"), count("quiet"))}</p>
          </header>
        </Show>
      }
      side={
        <Show when={shown() && board()}>
          {(b) => (
            <Sidebar
              label="Agent sessions"
              keys={keys()}
              onOpen={(at) => {
                const work = rows()[at]?.work;
                if (work) location.assign(work);
              }}
            >
              {(current, select) => (
                <div class="b-groups">
                  <For each={groups()}>
                    {(group) => (
                      <div data-group={group.kind}>
                        <Card level={GROUPS[group.kind].level} title={GROUPS[group.kind].title} count={group.sessions.length}>
                          <ol class="b-rows" aria-label={GROUPS[group.kind].title}>
                            <For each={group.sessions}>
                              {(s) => (
                                <Row
                                  session={s}
                                  sessions={b().sessions}
                                  now={now()}
                                  at={placeOf(s)}
                                  current={placeOf(s) === current()}
                                  onSelect={select}
                                  placeOf={placeOf}
                                />
                              )}
                            </For>
                          </ol>
                        </Card>
                      </div>
                    )}
                  </For>
                </div>
              )}
            </Sidebar>
          )}
        </Show>
      }
    >
      <Switch>
        <Match when={shown()}>{null}</Match>
        <Match when={status() === "gone"}>
          <div class="b-alone">
            <h1 class="b-alone-title">The board is not here</h1>
            <Card level="normal" title="Why">
              <p class="b-note">{gone()}</p>
            </Card>
          </div>
        </Match>
        <Match when={board()?.sessions.length === 0}>
          <Empty />
        </Match>
        <Match when={!board()}>
          <Loader rows={3} label="Connecting" />
        </Match>
      </Switch>
    </Frame>
  );
}

/** How many work and went quiet, in one line. */
function summary(working: number, quiet: number): string {
  const parts = [working ? `${working} working` : "", quiet ? `${quiet} quiet` : ""].filter(Boolean);
  return parts.length ? `${parts.join(", ")}.` : "No agent at work.";
}

/** No session yet: how to start. */
function Empty() {
  return (
    <div class="b-alone" data-empty>
      <h1 class="b-alone-title">No agent sessions yet</h1>
      <Card level="normal" title="On each machine, once">
        <Inner>
          <code class="b-command">fearlezz-companion setup</code>
        </Inner>
        <p class="b-note">Your agents show up here as they work.</p>
      </Card>
    </div>
  );
}

/** One session: where it works, the agent and its turns, the session that started it, its
 * standing and how long it has stood there. It leads to its work when it has one. The current
 * row has a chalk box; a row that changes while the page is open flashes once. */
function Row(props: {
  session: Shown;
  sessions: Shown[];
  now: number;
  at: number;
  current: boolean;
  onSelect: (at: number) => void;
  placeOf: (s: Shown) => number;
}) {
  const s = () => props.session;
  const place = () => s().place;
  const parent = () => parentOf(s(), props.sessions);
  const [fresh, setFresh] = createSignal(false);
  let flash: ReturnType<typeof setTimeout> | undefined;
  createEffect(
    on(
      () => [s().standing, s().since, s().last],
      () => {
        setFresh(true);
        clearTimeout(flash);
        flash = setTimeout(() => setFresh(false), 1600);
      },
      { defer: true },
    ),
  );
  onCleanup(() => clearTimeout(flash));
  const needs = () => s().standing === "needs_you";
  return (
    <li
      class="b-row"
      classList={{ "b-fresh": fresh() }}
      id={`session-${keyOf(s())}`}
      data-item={props.at}
      tabindex="-1"
      data-current={props.current ? "" : undefined}
      aria-current={props.current ? "true" : undefined}
      data-session={s().key.id}
      data-standing={s().standing}
      onClick={() => props.onSelect(props.at)}
    >
      <Show when={props.current}>
        <Sketch seed={keyOf(s())} pad={6} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 3, 1.1), width: 2, color: "var(--chalk)" }] }]} />
      </Show>
      <span class="over b-what">
        <span class="b-where">
          <Show when={s().work} fallback={<Where session={s()} />}>
            {(work) => (
              <a class="b-work" href={work()} data-work>
                <Where session={s()} />
              </a>
            )}
          </Show>
        </span>
        <span class="b-sub">
          <span>{agentName(s().key.agent)}</span>
          <Show when={place().repository && place().branch}>
            <code class="b-branch">{place().branch}</code>
          </Show>
          <span>{s().turns === 1 ? "1 turn" : `${s().turns} turns`}</span>
          <Show when={s().parent}>
            <Show when={parent()} fallback={<span>Subagent</span>}>
              {(p) => (
                <a
                  class="b-parent"
                  href={`#session-${keyOf(p())}`}
                  data-parent
                  title="The session that started this one"
                  onClick={(e) => {
                    // The sidebar moves to it and keeps it in view; the page never jumps.
                    e.preventDefault();
                    e.stopPropagation();
                    // A parent that ended before today is not on the board.
                    const at = props.placeOf(p());
                    if (at >= 0) props.onSelect(at);
                  }}
                >
                  Subagent of {agentName(p().key.agent)} on {p().place.repository ?? p().place.folder ?? "its session"}
                </a>
              )}
            </Show>
          </Show>
        </span>
      </span>
      <span class="over b-word">
        <Show when={needs()} fallback={<span class={`b-standing is-${s().standing}`}>{standingWord(s())}</span>}>
          <Mark level="normal">{standingWord(s())}</Mark>
        </Show>
      </span>
      <span class="over b-ago" title={`Since ${new Date(s().since).toLocaleString()}`}>
        {ago(Math.max(0, props.now - s().since) / 1000)}
      </span>
    </li>
  );
}

/** Where a session works: its repository, its owner quieter, or its folder's name, or that the
 * companion could not tell. */
function Where(props: { session: Shown }) {
  const place = () => props.session.place;
  return (
    <Show when={place().repository} fallback={<code>{place().folder ?? "A folder"}</code>}>
      {(repository) => {
        const at = () => repository().indexOf("/");
        return (
          <span>
            <span class="b-owner">{repository().slice(0, at() + 1)}</span>
            {repository().slice(at() + 1)}
          </span>
        );
      }}
    </Show>
  );
}
