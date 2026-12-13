// The board: what all of a person's agents are doing, as one tree of efforts, live from their
// space on the host. Efforts nest (h and l fold them); each session's row says the agent's
// latest word and how it stands; sessions no effort holds come last. S on a session's row asks it
// for its status, and the answer opens under the row: asked and waiting, idle with its last
// word, ended, or what it reported itself. F on a session marked full send asks to turn the
// mark off. Enter opens an effort's page. The tree is the sidebar, which j and k move through.

import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup, onMount } from "solid-js";
import { post } from "./api";
import { readTree } from "./effort";
import { type Status, connect } from "./live";
import { isFullSend, sessionName, short } from "./needs";
import { Button } from "./parts/Button";
import { Card, Inner } from "./parts/Card";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { Sketch } from "./draw/Sketch";
import { box } from "./draw/pencil";
import { Frame } from "./shell/Frame";
import { paletteOpen, typing } from "./shell/Palette";
import { Sidebar } from "./shell/Sidebar";
import { type Board, BoardFeed, type Shown, agentName, keyOf } from "./space";
import type { StatusAnswer } from "./track";
import { type StatusShown, type TreeRow, effortMark, effortWord, sessionMark, statusNow, treeRows } from "./tree";
import "./space.css";

export function BoardPage() {
  const [status, setStatus] = createSignal<Status["kind"]>("connecting");
  const [gone, setGone] = createSignal("");
  const [board, setBoard] = createSignal<Board>();
  const [now, setNow] = createSignal(Date.now());
  const tick = setInterval(() => setNow(Date.now()), 30_000);
  let feed: BoardFeed | undefined;
  const stop = connect(
    "/board",
    // One feed for every connection, so a reconnect keeps the tree and the asks seen closing.
    () => (feed ??= new BoardFeed()),
    (next: Status<Board>) => {
      setStatus(next.kind);
      if (next.kind === "live") setBoard(next.state);
      if (next.kind === "gone") setGone(next.why);
    },
  );
  void readTree().then((tree) => {
    const shown = tree && feed?.withTree(tree);
    if (shown) setBoard(shown);
  });
  onCleanup(() => {
    stop();
    clearInterval(tick);
  });
  document.title = "Board · Fearlezz";

  const [folded, setFolded] = createSignal<ReadonlySet<string>>(new Set());
  const [statuses, setStatuses] = createSignal<ReadonlyMap<string, StatusShown>>(new Map());
  // The session whose full send mark the person is asked to turn off.
  const [ending, setEnding] = createSignal<string>();
  const [endError, setEndError] = createSignal("");
  const rows = createMemo(() => treeRows(board()?.tree, board()?.sessions ?? [], folded()));
  const keys = createMemo(() => rows().map((r) => r.key));
  const counts = createMemo(() => {
    const sessions = board()?.sessions ?? [];
    return {
      all: sessions.filter((s) => s.standing !== "ended").length,
      working: sessions.filter((s) => s.standing === "working").length,
      needs: sessions.filter((s) => s.standing === "needs_you").length,
    };
  });
  const shown = () => status() !== "gone" && (board()?.sessions.length ?? 0) + (board()?.tree?.efforts.length ?? 0) > 0;

  const fold = (key: string, shut: boolean) =>
    setFolded((f) => {
      const next = new Set(f);
      if (shut) next.add(key);
      else next.delete(key);
      return next;
    });
  const askStatus = async (s: Shown) => {
    const key = keyOf(s);
    const at = Date.now();
    setStatuses((m) => new Map(m).set(key, { kind: "asked", at }));
    const said = await post<StatusAnswer>("/api/track/v1/status", { session: s.key });
    const shownNow: StatusShown = !said.ok
      ? { kind: "failed", why: said.error }
      : said.answer.status === "delivered"
        ? { kind: "asked", at }
        : said.answer.status === "reported"
          ? { kind: "reported", words: said.answer.words, at: said.answer.at }
          : { kind: said.answer.status, last: said.answer.last_word };
    setStatuses((m) => new Map(m).set(key, shownNow));
  };
  const endFullSend = async (s: Shown) => {
    setEndError("");
    const said = await post("/api/track/v1/full-send", { session: s.key, approve: false });
    if (said.ok) setEnding(undefined);
    else setEndError(`Not turned off: ${said.error}.`);
  };
  const open = (row: TreeRow | undefined) => {
    if (!row) return;
    if (row.kind === "effort") location.assign(`/-/efforts/${row.row.effort.id}`);
    else if (row.kind === "loose") fold(row.key, !row.folded);
    else if (row.effort !== undefined) location.assign(`/-/efforts/${row.effort}`);
    else if (row.session.work) location.assign(row.session.work);
  };
  return (
    <Frame
      page="board"
      live={status() === "connecting" ? undefined : status() === "live"}
      asks={board()?.waits.length}
      keys={
        shown()
          ? [
              ["j k", "move"],
              ["h l", "fold"],
              ["S", "ask for status"],
              ["F", "full send off"],
              ["Enter", "open"],
            ]
          : []
      }
      head={
        <Show when={shown()}>
          <header class="b-head">
            <h1 data-headline>Board</h1>
            <Measure>
              {counts().all === 1 ? "1 agent" : `${counts().all} agents`} · {counts().working} working · {counts().needs === 1 ? "1 needs you" : `${counts().needs} need you`} · updated live
            </Measure>
          </header>
        </Show>
      }
      side={
        <Show when={shown() && board()}>
          {(b) => (
            <Sidebar label="Efforts and agent sessions" keys={keys()} onOpen={(at) => open(rows()[at])}>
              {(current, select) => (
                <div class="b-sheet">
                  <TreeKeys
                    row={() => rows()[current()]}
                    rows={rows}
                    select={select}
                    fold={fold}
                    ask={(s) => void askStatus(s)}
                    end={(s) => isFullSend(b().marks, s.key) && setEnding(keyOf(s))}
                  />
                  <h2 class="b-strip">
                    Efforts
                    <span>j k move · h l fold · S status · Enter open</span>
                  </h2>
                  <ol class="b-tree" aria-label="Efforts and agent sessions">
                    <For each={rows()}>
                      {(row, i) => (
                        <TreeLine
                          row={row}
                          board={b()}
                          now={now()}
                          at={i()}
                          current={i() === current()}
                          onSelect={select}
                          status={row.kind === "session" ? statuses().get(keyOf(row.session)) : undefined}
                          ending={row.kind === "session" && ending() === keyOf(row.session)}
                          onEnd={(s) => void endFullSend(s)}
                          endError={endError()}
                          onKeep={() => {
                            setEndError("");
                            setEnding(undefined);
                          }}
                        />
                      )}
                    </For>
                  </ol>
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
        <Match when={board() && !shown()}>
          <Empty />
        </Match>
        <Match when={!board()}>
          <Loader rows={3} label="Connecting" />
        </Match>
      </Switch>
    </Frame>
  );
}

/** The tree's own keys: h folds an effort or goes up to it, l unfolds, S asks a session for its
 * status, F asks to turn a session's full send off. */
function TreeKeys(props: {
  row: () => TreeRow | undefined;
  rows: () => TreeRow[];
  select: (at: number) => void;
  fold: (key: string, shut: boolean) => void;
  ask: (s: Shown) => void;
  end: (s: Shown) => void;
}) {
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      const row = props.row();
      if (!row) return;
      const folds = row.kind === "effort" || row.kind === "loose";
      if (e.key === "h" || e.key === "ArrowLeft") {
        if (folds && !row.folded) props.fold(row.key, true);
        else {
          // Up to the effort it is under.
          const list = props.rows();
          const at = list.indexOf(row);
          let up = at - 1;
          while (up >= 0 && (list[up]!.kind === "session" || list[up]!.depth >= row.depth)) up--;
          if (up >= 0) props.select(up);
        }
      } else if (e.key === "l" || e.key === "ArrowRight") {
        if (folds && row.folded) props.fold(row.key, false);
      } else if ((e.key === "s" || e.key === "S") && row.kind === "session") props.ask(row.session);
      else if ((e.key === "f" || e.key === "F") && row.kind === "session") props.end(row.session);
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  return null;
}

/** One row of the tree, and under a session's row what its status request answered. */
function TreeLine(props: {
  row: TreeRow;
  board: Board;
  now: number;
  at: number;
  current: boolean;
  onSelect: (at: number) => void;
  status: StatusShown | undefined;
  ending: boolean;
  endError: string;
  onEnd: (s: Shown) => void;
  onKeep: () => void;
}) {
  const r = () => props.row;
  const pad = () => ({ "--depth": String(r().depth) });
  // What opens under the current row (its status, or the full send prompt) is part of it, so
  // the row with it stays in view, the last row of the tree too. The sidebar keeps the row
  // itself in view as it moves; this only follows what opens, once it is drawn.
  let node!: HTMLLIElement;
  createEffect(
    on(
      [() => props.status, () => props.ending, () => props.endError],
      () => {
        if (props.current) requestAnimationFrame(() => props.current && node.scrollIntoView({ block: "nearest" }));
      },
      { defer: true },
    ),
  );
  return (
    <li class="b-node" ref={node} data-row={r().key} data-kind={r().kind}>
      <div
        class="b-line"
        classList={{ "b-faded": r().kind === "session" && (r() as { session: Shown }).session.standing === "ended" }}
        style={pad()}
        data-item={props.at}
        tabindex="-1"
        data-current={props.current ? "" : undefined}
        aria-current={props.current ? "true" : undefined}
        onClick={() => props.onSelect(props.at)}
      >
        <Show when={props.current}>
          <Sketch seed={r().key} pad={6} draw={({ w, h }, rng) => [{ strokes: [{ d: box(rng, 0, 0, w, h, 3, 1.1), width: 2, color: "var(--chalk)" }] }]} />
        </Show>
        <Switch>
          <Match when={r().kind === "effort" && (r() as Extract<TreeRow, { kind: "effort" }>)}>
            {(e) => (
              <>
                <span class="over b-name">
                  <span class="b-fold" aria-hidden="true">
                    {e().hasMore ? (e().folded ? "▸" : "▾") : "·"}
                  </span>
                  <a class="b-title" href={`/-/efforts/${e().row.effort.id}`} data-effort={e().row.effort.id}>
                    {e().row.effort.title}
                  </a>
                </span>
                <span class="over b-mark">
                  <Marked mark={effortMark(e().row)} />
                </span>
                <span class="over b-word">{effortWord(e().row)}</span>
              </>
            )}
          </Match>
          <Match when={r().kind === "loose" && (r() as Extract<TreeRow, { kind: "loose" }>)}>
            {(l) => (
              <>
                <span class="over b-name">
                  <span class="b-fold" aria-hidden="true">
                    {l().folded ? "▸" : "▾"}
                  </span>
                  <span class="b-title">Not in an effort</span>
                </span>
                <span class="over b-mark" />
                <span class="over b-word">{l().count === 1 ? "1 agent" : `${l().count} agents`}</span>
              </>
            )}
          </Match>
          <Match when={r().kind === "session" && (r() as Extract<TreeRow, { kind: "session" }>)}>
            {(row) => <SessionCells session={row().session} board={props.board} now={props.now} />}
          </Match>
        </Switch>
      </div>
      <Show when={r().kind === "session" && props.ending}>
        <FullSendOff session={(r() as Extract<TreeRow, { kind: "session" }>).session} depth={r().depth} error={props.endError} onEnd={props.onEnd} onKeep={props.onKeep} />
      </Show>
      <Show when={r().kind === "session" && props.status}>
        {(st) => <StatusLine status={statusNow(st(), (r() as Extract<TreeRow, { kind: "session" }>).session)} depth={r().depth} now={props.now} />}
      </Show>
    </li>
  );
}

/** A session's cells: its name and agent, how it stands (and full send), and its latest word. */
function SessionCells(props: { session: Shown; board: Board; now: number }) {
  const s = () => props.session;
  const work = () => s().work;
  return (
    <>
      <span class="over b-name">
        <span class="b-fold" aria-hidden="true">
          ·
        </span>
        <span class="b-title b-session">
          <Show when={work()} fallback={<span>{sessionName(s(), s().key)}</span>}>
            {(w) => (
              <a href={w()} data-work>
                {sessionName(s(), s().key)}
              </a>
            )}
          </Show>
          <span class="b-agent">{agentName(s().key.agent)}</span>
        </span>
      </span>
      <span class="over b-mark" data-session={s().key.id} data-standing={s().standing}>
        <Marked mark={sessionMark(s(), props.board.waits)} />
        <Show when={isFullSend(props.board.marks, s().key)}>
          <span data-full-send>
            <Mark level="quiet">full send</Mark>
          </span>
        </Show>
      </span>
      <span class="over b-word">
        <Show when={s().word} fallback={<span>{s().standing === "ended" ? "ended" : "no word yet"}</span>}>
          {(word) => (
            <>
              <q>{word().words}</q> {short(props.now - word().at)}
            </>
          )}
        </Show>
      </span>
    </>
  );
}

function Marked(props: { mark: ReturnType<typeof effortMark> }) {
  return (
    <Mark level={props.mark.level} {...(props.mark.tone ? { tone: props.mark.tone } : {})}>
      {props.mark.words}
    </Mark>
  );
}

/** What a status request answered, opened under the row it was asked of. */
function StatusLine(props: { status: StatusShown; depth: number; now: number }) {
  const said = () => {
    const st = props.status;
    switch (st.kind) {
      case "asked":
        return { head: props.now - st.at < 5000 ? "Status asked just now." : `Status asked ${short(props.now - st.at)} ago.`, more: "It answers after its current step." };
      case "reported":
        return { head: `Reported itself ${short(props.now - st.at)} ago:`, more: `“${st.words}”` };
      case "idle":
        return { head: "Idle: it can't answer until you write to it.", more: st.last ? `Its last word: “${st.last}”` : "It left no last word." };
      case "ended":
        return { head: "Ended, so it was not asked.", more: st.last ? `Its last word: “${st.last}”` : "It left no last word." };
      case "failed":
        return { head: "Not asked.", more: `${st.why}.` };
    }
  };
  return (
    <div class="b-status" style={{ "--depth": String(props.depth) }} role="status" data-status={props.status.kind}>
      <Sketch seed={`status ${props.status.kind}`} pad={2} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 0, 0.8), width: 1, color: "var(--soft)", opacity: 0.6 }] }]} />
      <span class="over">
        <b>{said().head}</b> <span class="b-soft">{said().more}</span>
      </span>
    </div>
  );
}

/** Asks to turn a session's full send off, in pen: it needs the person. */
function FullSendOff(props: { session: Shown; depth: number; error: string; onEnd: (s: Shown) => void; onKeep: () => void }) {
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || typing(e.target)) return;
      if (e.key === "Enter") props.onEnd(props.session);
      else if (e.key === "Escape") props.onKeep();
      else return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    document.addEventListener("keydown", keys, { capture: true });
    onCleanup(() => document.removeEventListener("keydown", keys, { capture: true }));
  });
  return (
    <div class="b-confirm" style={{ "--depth": String(props.depth) }} data-full-send-off>
      <Sketch seed="full send off" pad={10} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 7, 1.3), width: 1.8, color: "var(--pen)" }] }]} />
      <div class="over b-confirm-in">
        <span>
          <b>Turn off full send for {sessionName(props.session, props.session.key)}?</b> <span class="b-soft">Its asks wait for you again.</span>
        </span>
        <Button kind="filled" keyHint="Enter" onClick={() => props.onEnd(props.session)}>
          Turn off
        </Button>
        <Button kind="outline" keyHint="Esc" onClick={() => props.onKeep()}>
          Keep it
        </Button>
        <Show when={props.error}>
          <span class="b-soft" role="alert" data-full-send-error>
            {props.error}
          </span>
        </Show>
      </div>
    </div>
  );
}

/** No session and no effort yet: how to start. */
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

