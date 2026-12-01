// The board: what all of a person's agents are doing now, live from their space on the host.
// Sessions that need the person come first, longest waiting first; then those at work, those
// gone quiet and those that ended today. Each row says the agent, where it works, how long it
// has stood there and how many turns it took, and leads to the work it is on.

import { For, Match, Show, Switch, createEffect, createSignal, on, onCleanup } from "solid-js";
import { ago } from "./ago";
import { Icon, type IconName } from "./icons";
import { type Status, connect } from "./live";
import { Group, RepoName } from "./Rows";
import { TopBar } from "./Shell";
import { type Board, BoardFeed, type GroupKind, type Shown, agentName, grouped, keyOf, needsLine, parentOf, standingWord, startOfDay } from "./space";
import "./space.css";

/** What each group is called, what it holds, and the colour of its mark. */
const GROUPS: Record<GroupKind, { title: string; ask: string; tone: "waits" | "running" | "none" | "closed" }> = {
  needs: { title: "Needs you", ask: "Permission, an answer or your turn. Longest waiting first.", tone: "waits" },
  working: { title: "Working", ask: "At work now.", tone: "running" },
  quiet: { title: "Quiet", ask: "No word for a while.", tone: "none" },
  ended: { title: "Ended today", ask: "Sessions that closed today.", tone: "closed" },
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
  const groups = () => grouped(board()?.sessions ?? [], startOfDay(now()), now());
  const count = (kind: GroupKind) => groups().find((g) => g.kind === kind)?.sessions.length ?? 0;
  return (
    <>
      <TopBar crumbs={[{ label: "Board" }]} status={status()} />
      <main class="board r-page">
        <Switch>
          <Match when={status() === "gone"}>
            <div class="empty">
              <Icon name="alert" size={22} />
              <p class="note">{gone()}</p>
            </div>
          </Match>
          <Match when={board()?.sessions.length === 0}>
            <Empty />
          </Match>
          <Match when={board()}>
            {(b) => (
              <>
                <header class="r-head r-home-head">
                  <div class="r-head-name">
                    <h1 data-headline>{needsLine(count("needs"))}</h1>
                    <p class="r-hello">{summary(count("working"), count("quiet"))}</p>
                  </div>
                </header>
                <For each={groups()}>
                  {(group) => (
                    <Group
                      title={GROUPS[group.kind].title}
                      tone={GROUPS[group.kind].tone}
                      count={group.sessions.length}
                      ask={GROUPS[group.kind].ask}
                      data={{ "data-group": group.kind }}
                    >
                      <ol class="r-list" aria-label={GROUPS[group.kind].title}>
                        <For each={group.sessions}>
                          {(s, i) => <Row session={s} sessions={b().sessions} now={now()} index={i()} />}
                        </For>
                      </ol>
                    </Group>
                  )}
                </For>
              </>
            )}
          </Match>
          <Match when={true}>
            <div class="placeholder" aria-busy="true" aria-label="Connecting">
              <For each={[0, 1, 2]}>{() => <span class="ph row" />}</For>
            </div>
          </Match>
        </Switch>
      </main>
    </>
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
    <div class="empty b-empty" data-empty>
      <Icon name="clock" size={22} />
      <p class="note">
        <b>No agent sessions yet.</b>
      </p>
      <p class="note">Install the companion once on each machine. Your agents show up here.</p>
      <code class="b-command">fearlezz-companion setup</code>
    </div>
  );
}

/** A session's standing as an icon on a disc of its colour. */
function StandingIcon(props: { session: Shown }) {
  const look = (): { icon: IconName; tone: string } => {
    const s = props.session;
    switch (s.standing) {
      case "needs_you":
        return { icon: s.why === "permission" ? "shield" : s.why === "input" ? "alert" : "eye", tone: "waits" };
      case "working":
        return { icon: "spinner", tone: "running" };
      case "quiet":
        return { icon: "clock", tone: "none" };
      case "ended":
        return { icon: "stop", tone: "closed" };
    }
  };
  return (
    <span class={`r-state is-${look().tone}`} role="img" aria-label={standingWord(props.session)} title={standingWord(props.session)}>
      <Icon name={look().icon} size={15} />
    </span>
  );
}

/** One session: its standing, where it works, the agent and its turns, the session that
 * started it, and how long it has stood there. It leads to its work when it has one. A row that
 * changes while the page is open glows once. */
function Row(props: { session: Shown; sessions: Shown[]; now: number; index: number }) {
  const s = () => props.session;
  const place = () => s().place;
  const parent = () => parentOf(s(), props.sessions);
  const [fresh, setFresh] = createSignal(false);
  let glow: ReturnType<typeof setTimeout> | undefined;
  createEffect(
    on(
      () => [s().standing, s().since, s().last],
      () => {
        setFresh(true);
        clearTimeout(glow);
        glow = setTimeout(() => setFresh(false), 1600);
      },
      { defer: true },
    ),
  );
  onCleanup(() => clearTimeout(glow));
  const needs = () => s().standing === "needs_you";
  return (
    <li
      class={`b-row ${fresh() ? "b-fresh" : ""}`}
      style={{ "--i": Math.min(props.index, 8) }}
      id={`session-${keyOf(s())}`}
      data-session={s().key.id}
      data-standing={s().standing}
    >
      <div class="b-in">
        <StandingIcon session={s()} />
        <span class="r-what">
          <span class="r-title">
            <Show when={s().work} fallback={<Where session={s()} />}>
              {(work) => (
                <a class="b-work" href={work()} data-work>
                  <Where session={s()} />
                </a>
              )}
            </Show>
          </span>
          <span class="r-sub">
            <span class="r-in">{agentName(s().key.agent)}</span>
            <Show when={place().repository && place().branch}>
              <span class="r-branch">
                <Icon name="branch" size={13} />
                {place().branch}
              </span>
            </Show>
            <span class="r-tag">{s().turns === 1 ? "1 turn" : `${s().turns} turns`}</span>
            <Show when={s().parent}>
              <Show when={parent()} fallback={<span class="r-tag">Subagent</span>}>
                {(p) => (
                  <a class="b-parent" href={`#session-${keyOf(p())}`} data-parent title="The session that started this one">
                    Subagent of {agentName(p().key.agent)} on {p().place.repository ?? p().place.folder ?? "its session"}
                  </a>
                )}
              </Show>
            </Show>
          </span>
        </span>
        <span class="r-asks">
          <span class={needs() ? "r-ask" : `r-word b-word is-${s().standing}`}>{standingWord(s())}</span>
        </span>
        <span class="r-ago" title={`Since ${new Date(s().since).toLocaleString()}`}>
          {ago(Math.max(0, props.now - s().since) / 1000)}
        </span>
      </div>
    </li>
  );
}

/** Where a session works: its repository, or its folder's name, or that the companion could not
 * tell. */
function Where(props: { session: Shown }) {
  const place = () => props.session.place;
  return (
    <Show when={place().repository} fallback={<span class="r-mono">{place().folder ?? "A folder"}</span>}>
      {(repository) => <RepoName repository={repository()} avatar={18} />}
    </Show>
  );
}
