// What needs you: the overview every page's Esc returns to, and the focus where a person decides
// one ask at a time. The overview has one column per kind of ask, oldest first (1 to 7 jump to a
// column, j and k move, Enter opens the focus); with nothing open it says what is running and
// when the last ask was answered, never blank. The focus puts the decision first in the pen
// frame, set apart; then the agent's last message before it asked, as it is, and the context;
// what happened folded at the end (Space unfolds). Acting moves to the next ask, and after the
// last back to the overview; Esc returns to it at any time. An answer someone gave first is said,
// with who and where, and the focus moves on.

import { For, type JSX, Match, Show, Switch, createEffect, createMemo, createResource, createSignal, on, onCleanup, onMount } from "solid-js";
import { type Status, connect } from "./live";
import {
  type Column,
  KIND_WORDS,
  type Sending,
  answerKey,
  asksLine,
  columns,
  conflictLine,
  effortOf,
  from,
  askPull,
  askWork,
  askedBy,
  askerKey,
  askerName,
  askerTool,
  heading,
  isFullSend,
  nextAfter,
  overviewMeasure,
  quietLine,
  sendAnswer,
  sendFullSend,
  sessionFor,
  short,
  walk,
} from "./needs";
import { BreakLine } from "./parts/BreakLine";
import { Button, LinkButton } from "./parts/Button";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { type Revision, RevisionTable } from "./parts/Revision";
import { TitleFooter } from "./parts/TitleBlock";
import { Sketch } from "./draw/Sketch";
import { box } from "./draw/pencil";
import { Frame } from "./shell/Frame";
import { paletteOpen, typing } from "./shell/Palette";
import { type Board, BoardFeed, agentName } from "./space";
import type { Answer, Detail, Effort, Wait } from "./track";
import { eventRevisions, readEffort, readTree } from "./effort";
import { linkLines, sessionMark, titlesOf } from "./tree";
import "./needs.css";

/** Where the page is: the overview with its current card, or the focus on one ask. */
type View = { mode: "overview"; at?: number | undefined } | { mode: "focus"; id: number };

export function NeedsPage() {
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
  // The tree says which effort each ask is for; read once, then kept by the live connection.
  void readTree().then((tree) => {
    const shown = tree && feed?.withTree(tree);
    if (shown) setBoard(shown);
  });
  onCleanup(() => {
    stop();
    clearInterval(tick);
  });
  document.title = "Needs you · Fearlezz";

  // Asks this page settled itself, hidden at once rather than when the host's word comes back.
  const [done, setDone] = createSignal<ReadonlySet<number>>(new Set());
  const [later, setLater] = createSignal<ReadonlySet<number>>(new Set());
  // What became of the last answer when it was not taken as sent.
  const [note, setNote] = createSignal("");
  // Asks this page is answering right now: when the host's word that one closed comes before the
  // answer's own response, it is this page's answer, not one given elsewhere.
  const [sending, setSending] = createSignal<ReadonlySet<number>>(new Set());
  const open = createMemo(() => (board()?.waits ?? []).filter((w) => !done().has(w.id)));
  const cols = createMemo(() => columns(open()));
  const order = createMemo(() => walk(cols()));
  // A push's Open comes as `/?ask=<id>`: the page opens on that ask's focus and drops the id from
  // the address, so a reload shows the overview. An ask no longer open moves on as one that
  // closed while in focus does.
  const query = new URLSearchParams(location.search);
  const asked = Number(query.get("ask"));
  if (query.has("ask")) {
    query.delete("ask");
    const rest = query.toString();
    history.replaceState(history.state, "", location.pathname + (rest ? `?${rest}` : "") + location.hash);
  }
  const [view, setView] = createSignal<View>(Number.isSafeInteger(asked) && asked > 0 ? { mode: "focus", id: asked } : { mode: "overview" });

  const focused = createMemo(() => {
    const v = view();
    return v.mode === "focus" ? (board()?.waits.find((w) => w.id === v.id) ?? undefined) : undefined;
  });

  // The order as it was while the focused ask was in it, so an ask that closed elsewhere still
  // moves the focus to the one after it.
  let walked: readonly Wait[] = [];
  createEffect(() => {
    const v = view();
    if (v.mode === "focus" && order().some((w) => w.id === v.id)) walked = order();
  });

  /** Moves on from `id`: to the next ask in the order as it was, or back to the overview after
   * the last. */
  const moveOn = (id: number, settled: boolean) => {
    const was = order().some((w) => w.id === id) ? order() : walked.filter((w) => w.id === id || open().some((o) => o.id === w.id));
    const next = nextAfter(was, id, later());
    if (settled) setDone((d) => new Set([...d, id]));
    else setLater((l) => new Set([...l, id]));
    setView(next ? { mode: "focus", id: next.id } : { mode: "overview" });
  };
  const settle = (w: Pick<Wait, "id">) => moveOn(w.id, true);
  const putOff = (w: Wait) => {
    setNote("");
    moveOn(w.id, false);
  };

  // An ask in focus that closed elsewhere (answered in the agent's tool, or the agent moved on)
  // says so, and the focus moves on.
  createEffect(
    on(
      () => [view(), board()] as const,
      ([v, b]) => {
        if (v.mode !== "focus" || !b) return;
        if (b.waits.some((w) => w.id === v.id)) return;
        const closed = b.closed.find((w) => w.id === v.id);
        if (closed && !done().has(v.id) && !sending().has(v.id)) setNote(conflictLine(closed, heading(closed, sessionFor(b, closed))));
        settle({ id: v.id });
      },
    ),
  );

  // A new focus, or the overview again, starts at the top of the page's region.
  createEffect(
    on(
      () => (view().mode === "focus" ? (view() as { id: number }).id : -1),
      (id) => {
        if (id >= 0) document.querySelector(".bp-shell-content")?.scrollTo(0, 0);
      },
      { defer: true },
    ),
  );

  const toOverview = () => {
    const v = view();
    setView({ mode: "overview", at: v.mode === "focus" ? v.id : undefined });
  };

  const live = () => (status() === "connecting" ? undefined : status() === "live");
  const keys = (): [string, string][] => {
    const v = view();
    if (v.mode === "focus") return [["L", "later"], ["Space", "what happened"]];
    return open().length ? [["1 to 7", "jump to a column"], ["j k", "move"], ["Enter", "decide"]] : [["B", "the board"]];
  };
  return (
    <Frame page="overview" live={live()} asks={board() ? open().length : undefined} keys={keys()}>
      <Switch>
        <Match when={status() === "gone"}>
          <div class="ny-alone">
            <div class="ny-sheet">
              <h2 class="ny-strip">Not here</h2>
              <p class="ny-in">{gone()}</p>
            </div>
          </div>
        </Match>
        <Match when={!board()}>
          <Loader rows={3} label="Connecting" />
        </Match>
        {/* A focus of its own per ask, so nothing said or picked for one carries to the next. */}
        <Match when={view().mode === "focus" ? focused()?.id : undefined} keyed>
          {(_id: number) => (
            <Focus
              wait={focused()!}
              board={board()!}
              now={now()}
              place={order().findIndex((o) => o.id === focused()!.id) + 1}
              total={order().length}
              note={note()}
              onSending={(id, on) => setSending((s) => (on ? new Set([...s, id]) : new Set([...s].filter((x) => x !== id))))}
              onSettled={(sent, conflict) => {
                setNote(conflict ?? "");
                settle(sent);
              }}
              onLater={() => putOff(focused()!)}
              onBack={toOverview}
              onNote={setNote}
            />
          )}
        </Match>
        <Match when={open().length === 0}>
          <Empty board={board()!} now={now()} note={note()} />
        </Match>
        <Match when={true}>
          <Overview
            cols={cols()}
            board={board()!}
            now={now()}
            at={(view() as { at?: number }).at}
            note={note()}
            onOpen={(id) => {
              setNote("");
              setLater(new Set<number>());
              setView({ mode: "focus", id });
            }}
          />
        </Match>
      </Switch>
    </Frame>
  );
}

/** The overview: a column per kind of ask, oldest first, with a card per ask. */
function Overview(props: { cols: Column[]; board: Board; now: number; at: number | undefined; note: string; onOpen: (id: number) => void }) {
  const order = () => walk(props.cols);
  const [current, setCurrent] = createSignal(props.at ?? order()[0]?.id);
  // The current card stays an ask that is open; one that left hands its place to the first.
  const shown = () => (order().some((w) => w.id === current()) ? current() : order()[0]?.id);
  const colOf = (id: number | undefined) => props.cols.findIndex((c) => c.waits.some((w) => w.id === id));
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      const list = order();
      const at = list.findIndex((w) => w.id === shown());
      const col = colOf(shown());
      if (/^[1-7]$/.test(e.key)) {
        const c = props.cols[Number(e.key) - 1];
        if (!c) return;
        setCurrent(c.waits[0]!.id);
      } else if (e.key === "j" || e.key === "ArrowDown") setCurrent(list[Math.min(list.length - 1, at + 1)]?.id);
      else if (e.key === "k" || e.key === "ArrowUp") setCurrent(list[Math.max(0, at - 1)]?.id);
      else if (e.key === "h" || e.key === "ArrowLeft" || e.key === "l" || e.key === "ArrowRight") {
        const by = e.key === "h" || e.key === "ArrowLeft" ? -1 : 1;
        const to = props.cols[Math.min(props.cols.length - 1, Math.max(0, col + by))];
        const row = props.cols[col]?.waits.findIndex((w) => w.id === shown()) ?? 0;
        if (to) setCurrent(to.waits[Math.min(to.waits.length - 1, row)]!.id);
      } else if (e.key === "Enter") {
        const id = shown();
        if (id === undefined || (e.target instanceof Element && e.target.closest("a, button"))) return;
        props.onOpen(id);
      } else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  // The current card is kept in view as keys move it.
  createEffect(() => {
    const id = shown();
    document.querySelector(`[data-ask="${id}"]`)?.scrollIntoView({ block: "nearest" });
  });
  const total = () => order().length;
  const working = () => props.board.sessions.filter((s) => s.standing === "working").length;
  return (
    <div class="ny-overview">
      <header class="ny-head">
        <div class="ny-title">
          <h1 data-headline>Needs you</h1>
          <Mark level="strong">{asksLine(total())}</Mark>
        </div>
        <Measure>{overviewMeasure(order(), props.board, props.now)}</Measure>
      </header>
      <Show when={props.note}>
        <p class="ny-note" role="status" data-conflict>
          {props.note}
        </p>
      </Show>
      <div class="ny-cols" style={{ "--cols": String(props.cols.length) }}>
        <For each={props.cols}>
          {(col, i) => (
            <section class="ny-col" data-kind={col.kind} aria-label={KIND_WORDS[col.kind]}>
              <h2 class="ny-col-head">
                <kbd>{i() + 1}</kbd>
                {KIND_WORDS[col.kind]}
                <span class="ny-n">{col.waits.length}</span>
              </h2>
              <For each={col.waits}>{(w) => <AskCard wait={w} board={props.board} now={props.now} current={w.id === shown()} onOpen={() => props.onOpen(w.id)} />}</For>
            </section>
          )}
        </For>
      </div>
      <TitleFooter
        cells={[
          { label: "space", value: "yours" },
          { label: "updated", value: "live", ok: true },
          { label: "working", value: working() === 1 ? "1 agent" : `${working()} agents` },
          { label: "asks", value: String(total()) },
        ]}
      />
    </div>
  );
}

/** One ask on the overview: what it is for, where it comes from, and what it asks. */
function AskCard(props: { wait: Wait; board: Board; now: number; current: boolean; onOpen: () => void }) {
  const s = () => sessionFor(props.board, props.wait);
  const title = () => askerName(props.wait, s());
  const words = () => (props.wait.kind === "full_send" ? heading(props.wait, s()) : props.wait.ask.words);
  return (
    <button type="button" class="ny-card" data-ask={props.wait.id} data-current={props.current ? "" : undefined} aria-current={props.current ? "true" : undefined} onClick={() => props.onOpen()}>
      <Show when={props.current}>
        <Sketch seed={`ask ${props.wait.id}`} pad={6} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 4, 1.1), width: 1.8, color: "var(--chalk)" }] }]} />
      </Show>
      <span class="over ny-card-in">
        <b class="ny-card-title">{title()}</b>
        <span class="ny-card-from">{from(props.wait, s(), props.now)}</span>
        <span class="ny-card-ask">{props.wait.kind === "question" ? `“${words()}”` : words()}</span>
      </span>
    </button>
  );
}

/** Nothing open: what is running, when the last ask was answered, and the way to the board. */
function Empty(props: { board: Board; now: number; note: string }) {
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      if (e.key !== "b" && e.key !== "B") return;
      e.preventDefault();
      location.assign("/board");
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  return (
    <div class="ny-alone" data-empty>
      <Show when={props.note}>
        <p class="ny-note" role="status" data-conflict>
          {props.note}
        </p>
      </Show>
      <div class="bp-hatched ny-empty-cut">
        <div class="ny-empty">
          <h1 data-headline>Nothing needs you</h1>
          <p>{quietLine(props.board, props.now)}</p>
          <LinkButton kind="outline" keyHint="B" href="/board">
            Open the board
          </LinkButton>
        </div>
      </div>
    </div>
  );
}

/** The focus on one ask, layout C: decide first in the pen frame, then the agent's last message
 * and the context, and what happened folded at the end. */
function Focus(props: {
  wait: Wait;
  board: Board;
  now: number;
  place: number;
  total: number;
  note: string;
  onSettled: (w: Wait, conflict?: string) => void;
  onSending: (id: number, on: boolean) => void;
  onLater: () => void;
  onBack: () => void;
  onNote: (note: string) => void;
}) {
  const w = () => props.wait;
  const s = () => sessionFor(props.board, w());
  const title = () => heading(w(), s());
  const effort = () => {
    const session = s();
    return session ? effortOf(props.board.tree, session.key) : undefined;
  };
  const [detail] = createResource(() => effort()?.row.effort.id, readEffort);
  const [unfolded, setUnfolded] = createSignal(false);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  // One key per answer, kept across a retry of the same answer to the same version.
  let sending: Sending | undefined;
  // Once the focus left this ask (it closed meanwhile, or the person moved on), what comes back
  // for it moves nothing.
  let here = true;
  onCleanup(() => {
    here = false;
  });
  /** Sends for the ask in focus now, and settles that ask, not whichever is focused when the
   * host answers. */
  const sendFor = async <T,>(go: (wait: Wait) => Promise<T>, after: (wait: Wait, title: string, said: T) => void) => {
    if (busy()) return;
    const wait = w();
    const named = title();
    setBusy(true);
    setError("");
    props.onSending(wait.id, true);
    const said = await go(wait);
    props.onSending(wait.id, false);
    if (!here) return;
    setBusy(false);
    after(wait, named, said);
  };
  const answer = (a: Answer) =>
    sendFor(
      (wait) => {
        const same = sending && JSON.stringify(sending.answer) === JSON.stringify(a) && sending.version === wait.version;
        sending = same ? sending : { answer: a, version: wait.version, key: answerKey(wait) };
        return sendAnswer(wait.id, sending!);
      },
      (wait, named, sent) => {
        if (sent.kind === "taken") props.onSettled(wait);
        else if (sent.kind === "conflict" && sent.wait.closed) props.onSettled(wait, conflictLine(sent.wait, named));
        else if (sent.kind === "conflict") props.onNote(conflictLine(sent.wait, named));
        else setError(`Not sent: ${sent.why}.`);
      },
    );
  const fullSend = (approve: boolean) =>
    sendFor(
      (wait) => {
        // Only a session asks for full send.
        const key = askedBy(wait);
        return key ? sendFullSend(key, approve) : Promise.resolve({ ok: false as const, error: "no session asked this" });
      },
      (wait, _named, said) => {
        if (said.ok) props.onSettled(wait);
        else setError(`Not sent: ${said.error}.`);
      },
    );
  // The keys of the focus; an answer's own field takes its keys first.
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
      // Esc in an answer's field only leaves the field, so what was written stays.
      if (e.key === "Escape" && !typing(e.target)) {
        e.preventDefault();
        props.onBack();
        return;
      }
      if (typing(e.target)) return;
      if ((e.key === "l" || e.key === "L") && !busy()) props.onLater();
      else if (e.key === " ") setUnfolded((u) => !u);
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  return (
    <div class="ny-focus" data-focus={w().kind} data-wait={w().id}>
      <header class="ny-head">
        <div class="ny-title">
          <h1 data-headline>{title()}</h1>
          <Mark level="normal">{KIND_WORDS[w().kind].toLowerCase()}</Mark>
          <span class="ny-where">
            {props.place} of {props.total} · <kbd>Esc</kbd> overview
          </span>
        </div>
        <Measure>
          asked {short(props.now - w().since)} ago · {askerTool(w(), s())} · {effort()?.row.effort.title ?? askerName(w(), s())}
        </Measure>
      </header>
      <Show when={props.note}>
        <p class="ny-note" role="status" data-conflict>
          {props.note}
        </p>
      </Show>
      <section class="ny-decide" aria-label="Decide">
        <Sketch seed={`decide ${w().id}`} pad={12} draw={({ w: width, h }, r) => [{ strokes: [{ d: box(r, 0, 0, width, h, 9, 1.4), width: 2, color: "var(--pen)" }] }]} />
        <div class="over ny-decide-in">
          <Decide wait={w()} pull={askPull(w(), s())} work={askWork(w(), s())} busy={busy()} onAnswer={(a) => void answer(a)} onFullSend={(a) => void fullSend(a)} onLater={() => !busy() && props.onLater()} onSettled={() => props.onSettled(w())} />
          <Show when={error()}>
            <p class="ny-error" role="alert">
              {error()}
            </p>
          </Show>
          <Show when={!error() && w().refused}>
            {(why) => (
              <p class="ny-error" role="alert" data-refused>
                GitHub refused it: {why()}
              </p>
            )}
          </Show>
        </div>
      </section>
      <div class="ny-two">
        <div class="ny-sheet">
          <Show
            when={w().by === "session"}
            fallback={
              // A work asks, not an agent: what the agent on its branch said last, when one is.
              <>
                <h2 class="ny-strip">
                  The agent's last word
                  <Show when={s()}>{(session) => <span class="ny-strip-sum">{agentName(session().key.agent)}</span>}</Show>
                </h2>
                <div class="ny-in ny-message" data-message>
                  <Show when={s()?.word?.words} fallback={<span class="ny-soft">No agent said anything on its branch.</span>}>
                    {(m) => m()}
                  </Show>
                </div>
              </>
            }
          >
            <h2 class="ny-strip">
              The agent, just before it asked
              <span class="ny-strip-sum">
                {askerTool(w(), s())} · {short(props.now - w().since)} ago
              </span>
            </h2>
            <div class="ny-in ny-message" data-message>
              <Show when={w().last_message} fallback={<span class="ny-soft">It said nothing before it asked.</span>}>
                {(m) => m()}
              </Show>
            </div>
          </Show>
        </div>
        <Context wait={w()} board={props.board} detail={detail()} now={props.now} />
      </div>
      <Happened wait={w()} detail={detail()} titles={titlesOf(props.board.tree)} now={props.now} unfolded={unfolded()} onToggle={() => setUnfolded((u) => !u)} />
    </div>
  );
}

/** The decision of an ask, by its kind; a kind the page does not know yet is answered yes or no. */
function Decide(props: {
  wait: Wait;
  /** The ask's pull request on GitHub, and its work's page on the host. */
  pull: string | undefined;
  work: string | undefined;
  busy: boolean;
  onAnswer: (a: Answer) => void;
  onFullSend: (approve: boolean) => void;
  onLater: () => void;
  onSettled: () => void;
}) {
  const later = (
    <Button kind="outline" keyHint="L" onClick={() => props.onLater()} data-later>
      Later
    </Button>
  );
  // A yes the host took waits for GitHub to carry it out.
  const taken = () => !!props.wait.taken;
  const yesNo = (yes: string, no: string | undefined, about?: JSX.Element) => (
    <KeyedRow
      keys={{ Enter: () => props.onAnswer({ answer: "yes" }), ...(no ? { n: () => props.onAnswer({ answer: "no" }) } : {}) }}
    >
      <Button kind="filled" keyHint="Enter" disabled={props.busy} onClick={() => props.onAnswer({ answer: "yes" })} data-yes>
        {yes}
      </Button>
      <Show when={no}>
        <Button kind="outline" keyHint="N" disabled={props.busy} onClick={() => props.onAnswer({ answer: "no" })} data-no>
          {no}
        </Button>
      </Show>
      {later}
      <Show when={about}>
        <span class="ny-about">{about}</span>
      </Show>
    </KeyedRow>
  );
  return (
    <Switch fallback={yesNo("Yes", "No")}>
      <Match when={props.wait.kind === "question"}>
        <Choose wait={props.wait} busy={props.busy} onAnswer={props.onAnswer} later={later} />
      </Match>
      <Match when={props.wait.kind === "permission"}>{yesNo("Allow", "Deny", "The agent waits in its tool until you answer, here or there.")}</Match>
      <Match when={props.wait.kind === "merge"}>
        {/* The host squash merges exactly the head the ask names, through its outbox; the ask
            closes once GitHub merged it. */}
        <KeyedRow
          keys={{
            Enter: () => !taken() && props.onAnswer({ answer: "yes" }),
            g: () => props.pull && window.open(props.pull, "_blank", "noopener"),
          }}
        >
          <Button kind="filled" keyHint="Enter" disabled={props.busy || taken()} onClick={() => props.onAnswer({ answer: "yes" })} data-merge>
            {taken() ? "Merging" : "Merge"}
          </Button>
          {later}
          <Show when={props.pull}>
            {(url) => (
              <LinkButton kind="text" keyHint="G" href={url()} target="_blank" rel="noopener noreferrer">
                Open on GitHub
              </LinkButton>
            )}
          </Show>
          <span class="ny-about">{taken() ? "Sent: it closes once GitHub merged it." : "Squash: the title becomes the commit."}</span>
        </KeyedRow>
      </Match>
      <Match when={props.wait.kind === "accept"}>{yesNo("Accept", "Refuse", "Accept only if it still proves as much as before.")}</Match>
      <Match when={props.wait.kind === "by_hand"}>{yesNo("Done", undefined, "Say done once you did it; the agent goes on from there.")}</Match>
      <Match when={props.wait.kind === "look"}>
        <KeyedRow keys={{ Enter: () => props.work && location.assign(props.work) }}>
          <Show when={props.work} fallback={<Button kind="filled" disabled title="The host holds no work for this session yet">Look now</Button>}>
            {(work) => (
              <LinkButton kind="filled" keyHint="Enter" href={work()} data-look>
                Look now
              </LinkButton>
            )}
          </Show>
          {later}
          <span class="ny-about">The pictures open in review; Esc there comes back here.</span>
        </KeyedRow>
      </Match>
      <Match when={props.wait.kind === "full_send"}>
        <KeyedRow keys={{ Enter: () => props.onFullSend(true), n: () => props.onFullSend(false) }}>
          <Button kind="filled" keyHint="Enter" disabled={props.busy} onClick={() => props.onFullSend(true)} data-allow>
            Allow
          </Button>
          <Button kind="outline" keyHint="N" disabled={props.busy} onClick={() => props.onFullSend(false)} data-not-now>
            Not now
          </Button>
          {later}
          <span class="ny-about">Everything for this session gets approved by itself, until you turn it off.</span>
        </KeyedRow>
      </Match>
    </Switch>
  );
}

/** A row of buttons whose keys work anywhere on the page but in a field. */
function KeyedRow(props: { keys: Record<string, () => void>; children: JSX.Element }) {
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      // A focused button or link presses on its own Enter.
      if (e.key === "Enter" && e.target instanceof Element && e.target.closest("a, button")) return;
      const run = props.keys[e.key] ?? props.keys[e.key.toLowerCase()];
      if (!run) return;
      e.preventDefault();
      run();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  return <div class="ny-buttons">{props.children}</div>;
}

/** A question: its own options with keys 1 to 9, the recommended one marked, or words of the
 * person's own; Enter sends what is picked or written. */
function Choose(props: { wait: Wait; busy: boolean; onAnswer: (a: Answer) => void; later: JSX.Element }) {
  const options = () => props.wait.ask.options ?? [];
  const [picked, setPicked] = createSignal<number>();
  const [words, setWords] = createSignal("");
  const send = () => {
    const said = words().trim();
    if (said) props.onAnswer({ answer: "words", words: said });
    else if (picked() !== undefined) props.onAnswer({ answer: "option", index: picked()! });
  };
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      if (/^[1-9]$/.test(e.key) && Number(e.key) <= options().length) setPicked(Number(e.key) - 1);
      else if (e.key === "Enter" && !(e.target instanceof Element && e.target.closest("a, button"))) send();
      else return;
      e.preventDefault();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  return (
    <div class="ny-choose">
      <Show when={options().length}>
        <div class="ny-options" role="radiogroup" aria-label="Its options">
          <For each={options().slice(0, 9)}>
            {(o, i) => (
              <span class="ny-option">
                <Button
                  kind={picked() === i() ? "filled" : "outline"}
                  keyHint={String(i() + 1)}
                  role="radio"
                  aria-checked={picked() === i()}
                  title={o.about ?? undefined}
                  onClick={() => setPicked(i())}
                  data-option={i()}
                >
                  {o.label}
                </Button>
                <Show when={props.wait.ask.recommended === i()}>
                  <Mark level="quiet">recommended</Mark>
                </Show>
              </span>
            )}
          </For>
        </div>
      </Show>
      <label class="ny-field">
        <span class="ny-visually-hidden">Or write your own answer</span>
        <textarea
          rows={2}
          placeholder={options().length ? "Or write your own answer…" : "Write your answer…"}
          value={words()}
          onInput={(e) => setWords(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            } else if (e.key === "Escape") {
              e.currentTarget.blur();
            }
          }}
          data-words
        />
      </label>
      <div class="ny-buttons">
        <Button kind="filled" keyHint="Enter" disabled={props.busy || (!words().trim() && picked() === undefined)} onClick={send} data-send>
          Send
        </Button>
        {props.later}
        <span class="ny-about">The answer goes straight back to the agent; Shift Enter starts a new line.</span>
      </div>
    </div>
  );
}

/** What an ask is for and linked to, where it works and how its agent stands. */
function Context(props: { wait: Wait; board: Board; detail: Detail | undefined; now: number }) {
  const s = () => sessionFor(props.board, props.wait);
  const effort = () => {
    const session = s();
    return session ? effortOf(props.board.tree, session.key) : undefined;
  };
  const path = () => {
    const e = effort();
    return e ? [...e.path, e.row.effort].map((x) => x.title).join(" › ") : undefined;
  };
  const links = () => {
    const d = props.detail;
    const e = effort();
    if (!d || !e) return [];
    return linkLines(e.row.effort.id, d.links, titlesOf(props.board.tree));
  };
  const marked = () => {
    const key = s()?.key ?? askedBy(props.wait);
    return !!key && isFullSend(props.board.marks, key);
  };
  const standing = () => {
    const session = s();
    return session ? sessionMark(session, props.board.waits) : undefined;
  };
  const asker = () => askerKey(props.wait, s());
  const otherAsks = () => props.board.waits.filter((o) => o.id !== props.wait.id && askerKey(o, sessionFor(props.board, o)) === asker()).length;
  const repository = () => s()?.place.repository ?? (props.wait.by === "work" ? props.wait.work.repository : undefined) ?? s()?.place.folder;
  const branch = () => s()?.place.branch ?? (props.wait.by === "work" ? props.wait.work.branch : undefined);
  const work = () => askWork(props.wait, s());
  const pull = () => askPull(props.wait, s());
  return (
    <div class="ny-sheet" data-context>
      <h2 class="ny-strip">Context</h2>
      <dl class="ny-in ny-rows">
        <Show when={path()}>
          {(p) => (
            <>
              <dt>For</dt>
              <dd>{p()}</dd>
            </>
          )}
        </Show>
        <Show when={effort()}>
          <dt>Linked</dt>
          <dd>{links().length ? links().join(" · ") : "nothing yet"}</dd>
        </Show>
        <Show when={repository()}>
          {(where) => (
            <>
              <dt>Where</dt>
              <dd>
                {where()}
                <Show when={branch()}>
                  {(branch) => (
                    <>
                      {" "}
                      <code class="ny-branch">{branch()}</code>
                    </>
                  )}
                </Show>
              </dd>
            </>
          )}
        </Show>
        <Show when={work()}>
          {(work) => (
            <>
              <dt>Proof</dt>
              <dd>
                <a class="ny-link" href={work()}>
                  Its work and pictures
                </a>
                <Show when={pull()}>
                  {(url) => (
                    <>
                      {" · "}
                      <a class="ny-link" href={url()} target="_blank" rel="noopener noreferrer">
                        pull {/\d+$/.exec(url())?.[0]}
                      </a>
                    </>
                  )}
                </Show>
              </dd>
            </>
          )}
        </Show>
        <dt>Agent</dt>
        <dd class="ny-agent">
          <Show when={standing()}>{(m) => <Mark level={m().level} {...(m().tone ? { tone: m().tone } : {})}>{m().words}</Mark>}</Show>
          <Show when={marked()}>
            <Mark level="quiet">full send</Mark>
          </Show>
          <Show when={s() || props.wait.by === "session"} fallback={<span>No agent works on its branch now.</span>}>
            <span>
              {askerTool(props.wait, s())}, waiting {short(props.now - props.wait.since)}
              {otherAsks() ? `, ${otherAsks()} more ${otherAsks() === 1 ? "ask" : "asks"}` : ", nothing else asked"}
            </span>
          </Show>
        </dd>
      </dl>
    </div>
  );
}

/** What happened in the session's effort, folded behind a break line; Space unfolds it. */
function Happened(props: { wait: Wait; detail: Detail | undefined; titles: ReadonlyMap<number, Effort>; now: number; unfolded: boolean; onToggle: () => void }) {
  const revisions = (): Revision[] => eventRevisions(props.detail?.events ?? [], props.now, props.titles);
  const steps = () => revisions().length;
  return (
    <section class="ny-happened" aria-label="What happened">
      <button type="button" class="ny-fold" aria-expanded={props.unfolded} onClick={() => props.onToggle()} data-happened>
        <BreakLine seed={`happened ${props.wait.id}`}>
          What happened · {steps() === 0 ? "nothing recorded yet" : steps() === 1 ? "1 step" : `${steps()} steps`}
          <span class="ny-fold-key">
            {" "}
            · <kbd>Space</kbd> {props.unfolded ? "folds" : "unfolds"}
          </span>
        </BreakLine>
      </button>
      <Show when={props.unfolded && steps()}>
        <RevisionTable revisions={revisions()} />
      </Show>
    </section>
  );
}
