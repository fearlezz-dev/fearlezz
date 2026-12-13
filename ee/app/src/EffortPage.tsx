// An effort's page: its parts on the left, each with its links as small lines under it (j and k
// move, the sidebar is the one region that scrolls), and the part picked on the right: its pull
// request and proof, its agent and how it stands, its latest status, and what happened as a
// revision table. Sessions attached to the effort itself are parts too. Live from the board's
// connection: the effort is read again whenever the tree or a wait changes.

import { For, Match, Show, Switch, createEffect, createMemo, createResource, createSignal, on, onCleanup } from "solid-js";
import { type Detail, type Read, type Worked, eventRevisions, picturesLine, readDetail, readTree, runFacts, workOf } from "./effort";
import { fileUrl } from "./grant";
import { type Status, connect } from "./live";
import { githubPull, isFullSend, pullOf, sessionName, short } from "./needs";
import { Card } from "./parts/Card";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { RevisionTable } from "./parts/Revision";
import { Sketch } from "./draw/Sketch";
import { box } from "./draw/pencil";
import { Frame } from "./shell/Frame";
import { Sidebar } from "./shell/Sidebar";
import { type Board, BoardFeed, type Shown, agentName, keyOf, keyString } from "./space";
import { homeOnce } from "./shell/Palette";
import type { Event, Row } from "./track";
import { type Marked, effortMark, effortWord, linkLines, sessionMark, titlesOf } from "./tree";
import "./effort.css";

/** A part on the left: a part effort, or a session attached to the effort itself. */
type Part = { kind: "effort"; key: string; row: Row } | { kind: "session"; key: string; session: Shown };

export function EffortPage(props: { id: number }) {
  const [status, setStatus] = createSignal<Status["kind"]>("connecting");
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
  // Read again whenever the tree or the open waits change.
  const [read, { refetch }] = createResource(() => props.id, readDetail);
  createEffect(on(() => [board()?.tree, board()?.waits.map((w) => w.id).join(" ")], () => void refetch(), { defer: true }));
  // The last effort read stays when a later read fails, so a passing failure never empties the page.
  let good: Detail | undefined;
  const detail = () => {
    const r: Read | undefined = read.latest;
    if (r?.kind === "effort") good = r.detail;
    return r?.kind === "missing" ? undefined : good;
  };
  createEffect(() => {
    document.title = `${detail()?.row.effort.title ?? "Effort"} · Fearlezz`;
  });
  const sessionNow = (s: Shown) => board()?.sessions.find((b) => keyOf(b) === keyOf(s)) ?? s;
  const parts = createMemo((): Part[] => {
    const d = detail();
    if (!d) return [];
    return [
      ...d.row.parts.map((row): Part => ({ kind: "effort", key: `e${row.effort.id}`, row })),
      ...d.row.sessions.map((m): Part => ({ kind: "session", key: `s${keyOf(m.session)}`, session: sessionNow(m.session as Shown) })),
    ];
  });
  // Each part effort read in full, for its links and its history.
  const [partDetails] = createResource(
    () => parts().flatMap((p) => (p.kind === "effort" ? [p.row.effort.id] : [])).join(","),
    async (ids) => {
      const read = await Promise.all(ids.split(",").filter(Boolean).map(async (id) => [Number(id), await readDetail(Number(id))] as const));
      return new Map(read.flatMap(([id, r]) => (r.kind === "effort" ? [[id, r.detail] as const] : [])));
    },
  );
  const titles = createMemo(() => titlesOf(board()?.tree));
  const [picked, setPicked] = createSignal(0);
  return (
    <Frame
      page="board"
      live={status() === "connecting" ? undefined : status() === "live"}
      keys={detail() ? [["j k", "pick a part"], ["Enter", "open its work"]] : []}
      head={<Show when={detail()}>{(d) => <Head detail={d()} board={board()} now={now()} />}</Show>}
      side={
        <Show when={detail() && parts().length > 0}>
          <Sidebar
            label="Parts"
            keys={parts().map((p) => p.key)}
            onOpen={(at) => {
              const work = sessionsOf(parts()[at])[0]?.work;
              if (work) location.assign(work);
            }}
          >
            {(current, select) => {
              createEffect(() => setPicked(current()));
              return (
                <div class="ef-sheet">
                  <h2 class="ef-strip">Parts</h2>
                  <ol class="ef-parts" aria-label="Parts">
                    <For each={parts()}>
                      {(part, i) => (
                        <PartLine
                          part={part}
                          board={board()}
                          links={part.kind === "effort" ? linkLines(part.row.effort.id, partDetails()?.get(part.row.effort.id)?.links ?? [], titles()) : []}
                          at={i()}
                          current={i() === current()}
                          onSelect={select}
                        />
                      )}
                    </For>
                  </ol>
                </div>
              );
            }}
          </Sidebar>
        </Show>
      }
    >
      <Switch>
        <Match when={read.latest?.kind === "missing"}>
          <div class="ef-alone">
            <Card level="normal" title="This effort is not here">
              <p class="ef-note">It was never made in your space, or it was made by someone else.</p>
            </Card>
          </div>
        </Match>
        <Match when={read.latest?.kind === "failed" && !detail() && (read.latest as { why: string })}>
          {(failed) => (
            <div class="ef-alone">
              <Card level="normal" title="The effort could not be read">
                <p class="ef-note">{failed().why}</p>
              </Card>
            </div>
          )}
        </Match>
        <Match when={!detail()}>
          <Loader rows={3} label="Reading the effort" />
        </Match>
        <Match when={parts().length === 0}>
          <div class="ef-alone">
            <Card level="normal" title="Nothing attached yet">
              <p class="ef-note">An agent that says it works on this effort, or a part you make of it, shows here.</p>
            </Card>
          </div>
        </Match>
        <Match when={parts()[picked()]}>
          {(part) => (
            <Picked
              part={part()}
              board={board()}
              detail={part().kind === "effort" ? partDetails()?.get((part() as { row: Row }).row.effort.id) : detail()}
              now={now()}
            />
          )}
        </Match>
      </Switch>
    </Frame>
  );
}

/** The sessions a part holds, newest activity first. */
const sessionsOf = (part: Part | undefined): Shown[] => {
  if (!part) return [];
  if (part.kind === "session") return [part.session];
  const all: Shown[] = [];
  const visit = (r: Row) => {
    for (const m of r.sessions) all.push(m.session as Shown);
    r.parts.forEach(visit);
  };
  visit(part.row);
  return all.sort((a, b) => b.last - a.last);
};

/** The headline: the effort's title and how it stands, what it is part of, since when, and how
 * many of its parts are done. */
function Head(props: { detail: Detail; board: Board | undefined; now: number }) {
  const row = () => props.detail.row;
  const needs = () => {
    const keys = new Set(sessionsOf({ kind: "effort", key: "", row: row() }).map(keyOf));
    return (props.board?.waits ?? []).filter((w) => keys.has(keyString(w.session))).length;
  };
  const parent = () => {
    const id = row().effort.parent;
    return id == null ? undefined : titlesOf(props.board?.tree).get(id);
  };
  const doneParts = () => row().parts.filter((p) => p.standing === "ended").length;
  return (
    <header class="ef-head">
      <div class="ef-title">
        <h1 data-headline>{row().effort.title}</h1>
        <Show when={needs()} fallback={<MarkOf mark={effortMark(row())} />}>
          {(n) => <Mark level="normal">{`${n()} needs you`}</Mark>}
        </Show>
      </div>
      <Measure>
        {[
          parent() ? `part of ${parent()!.title}` : undefined,
          `since ${short(props.now - row().effort.made)}`,
          row().parts.length ? `${doneParts()} of ${row().parts.length} parts done` : effortWord(row()),
        ]
          .filter(Boolean)
          .join(" · ")}
      </Measure>
    </header>
  );
}

function MarkOf(props: { mark: Marked }) {
  return (
    <Mark level={props.mark.level} {...(props.mark.tone ? { tone: props.mark.tone } : {})}>
      {props.mark.words}
    </Mark>
  );
}

/** One part on the left: its mark and title, its links as small lines under it. */
function PartLine(props: { part: Part; board: Board | undefined; links: string[]; at: number; current: boolean; onSelect: (at: number) => void }) {
  const mark = (): Marked => (props.part.kind === "effort" ? effortMark(props.part.row) : sessionMark(props.part.session, props.board?.waits ?? []));
  const title = () => (props.part.kind === "effort" ? props.part.row.effort.title : sessionName(props.part.session, props.part.session.key));
  return (
    <li
      class="ef-part"
      data-item={props.at}
      data-part={props.part.key}
      tabindex="-1"
      data-current={props.current ? "" : undefined}
      aria-current={props.current ? "true" : undefined}
      onClick={() => props.onSelect(props.at)}
    >
      <Show when={props.current}>
        <Sketch seed={props.part.key} pad={6} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 3, 1.1), width: 2, color: "var(--chalk)" }] }]} />
      </Show>
      <span class="over ef-part-line">
        <MarkOf mark={mark()} />
        <span class="ef-part-title">{title()}</span>
      </span>
      <For each={props.links}>{(line) => <span class="over ef-link">{line}</span>}</For>
    </li>
  );
}

/** How a run stands, as a mark: passed is good news, failed needs a person, the rest is quiet. */
const runMark = (state: NonNullable<Worked["run"]>["state"]): Marked =>
  state === "passed" ? { level: "normal", tone: "ok", words: "passed" } : state === "failed" ? { level: "normal", words: "failed" } : { level: "quiet", words: state };

/** Why a part shows no proof: no agent, a session the host knows no work of, or none of its
 * repository and branch. */
function noWork(session: Shown | undefined): string {
  if (!session) return "No agent attached.";
  if (!session.place.repository || !session.place.branch) return "Its session names no repository and branch, so the host holds no proof of it.";
  return "No proof on the host yet: no run of its branch has reached it.";
}

/** A pull request the session's work names when the host joined no work: a link to it on
 * GitHub, or a quiet line. */
function PullOf(props: { session: Shown | undefined }) {
  const pull = () => pullOf(props.session);
  return (
    <Show when={githubPull(props.session)} fallback={<span class="ef-soft">No pull request yet.</span>}>
      {(url) => (
        <a class="ef-link-out" href={url()} target="_blank" rel="noopener noreferrer">
          {pull()!.repository} pull {pull()!.number}
        </a>
      )}
    </Show>
  );
}

/** The part picked: its pull request, proof, agent, latest status and what happened. */
function Picked(props: { part: Part; board: Board | undefined; detail: Detail | undefined; now: number }) {
  const sessions = () => sessionsOf(props.part).map((s) => props.board?.sessions.find((b) => keyOf(b) === keyOf(s)) ?? s);
  const lead = () => sessions()[0];
  const title = () => (props.part.kind === "effort" ? props.part.row.effort.title : sessionName(props.part.session, props.part.session.key));
  const work = (): Worked | undefined => workOf(props.detail?.works, lead());
  const pull = () => pullOf(lead());
  const [home] = createResource(homeOnce);
  const word = () =>
    sessions()
      .flatMap((s) => (s.word ? [s.word] : []))
      .sort((a, b) => b.at - a.at)[0];
  const events = (): Event[] => {
    const all = props.detail?.events ?? [];
    if (props.part.kind === "effort") return all;
    const key = keyOf(props.part.session);
    return all.filter((e) => {
      const session = e.what === "attached" ? e.attachment.session : e.what === "reported" ? e.report.session : e.what === "waited" ? e.wait.session : undefined;
      return session && keyString(session) === key;
    });
  };
  return (
    <div class="ef-picked" data-picked={props.part.key}>
      <div class="ef-sheet">
        <h2 class="ef-strip">
          {title()}
          <span>{[work()?.pull ? `pull ${work()!.pull!.number}` : pull() ? `pull ${pull()!.number}` : undefined, lead() ? agentName(lead()!.key.agent) : undefined].filter(Boolean).join(" · ")}</span>
        </h2>
        <dl class="ef-rows">
          <dt>Pull</dt>
          <dd>
            <Show when={work()?.pull} fallback={<PullOf session={lead()} />}>
              {(p) => (
                <span class="ef-facts">
                  <Mark level="quiet">{p().open ? "open" : "closed"}</Mark>
                  <Show when={p().url} fallback={<span>{p().title ?? `Pull request ${p().number}`}</span>}>
                    {(url) => (
                      <a class="ef-link-out" href={url()} target="_blank" rel="noopener noreferrer">
                        {p().title ?? `Pull request ${p().number}`}
                      </a>
                    )}
                  </Show>
                  <span class="ef-soft">#{p().number}</span>
                </span>
              )}
            </Show>
          </dd>
          <dt>Proof</dt>
          <dd data-proof>
            <Show when={work()} fallback={<span class="ef-soft">{noWork(lead())}</span>}>
              {(w) => (
                <Show when={w().run} fallback={<span class="ef-soft">Its work is on the host, with no run yet.</span>}>
                  {(run) => (
                    <span class="ef-facts">
                      <MarkOf mark={runMark(run().state)} />
                      <a class="ef-link-out" href={w().page}>
                        {runFacts(w())}
                      </a>
                    </span>
                  )}
                </Show>
              )}
            </Show>
          </dd>
          <dt>Pictures</dt>
          <dd data-pictures>
            <Show when={work()} fallback={<span class="ef-soft">{noWork(lead())}</span>}>
              {(w) => (
                <Show when={w().pictures} fallback={<span class="ef-soft">{w().run ? "Its newest run took no pictures." : "No run, so no pictures yet."}</span>}>
                  {(pics) => (
                    <span class="ef-pictures">
                      <Show when={pics().files && pics().thumbs.length}>
                        <a class="ef-thumbs" href={w().page} aria-label="Its pictures">
                          <For each={pics().thumbs}>{(path) => <img src={fileUrl(pics().files!, path)} alt="" loading="lazy" decoding="async" />}</For>
                        </a>
                      </Show>
                      <span class="ef-soft">{picturesLine(pics(), home()?.login, props.now)}</span>
                    </span>
                  )}
                </Show>
              )}
            </Show>
          </dd>
          <dt>Agent</dt>
          <dd class="ef-agent">
            <Show when={lead()} fallback={<span class="ef-soft">No agent attached.</span>}>
              {(s) => (
                <>
                  <MarkOf mark={sessionMark(s(), props.board?.waits ?? [])} />
                  <Show when={isFullSend(props.board?.marks ?? [], s().key)}>
                    <Mark level="quiet">full send</Mark>
                  </Show>
                  <span>
                    {agentName(s().key.agent)}
                    <Show when={s().place.branch}>
                      {(b) => (
                        <>
                          {" on "}
                          <code>{b()}</code>
                        </>
                      )}
                    </Show>
                    <Show when={sessions().length > 1}>{`, and ${sessions().length - 1} more`}</Show>
                  </span>
                </>
              )}
            </Show>
          </dd>
          <dt>Status</dt>
          <dd>
            <Show when={word()} fallback={<span class="ef-soft">No word yet.</span>}>
              {(w) => (
                <>
                  <q>{w().words}</q> <span class="ef-soft">{short(props.now - w().at)}</span>
                </>
              )}
            </Show>
          </dd>
        </dl>
      </div>
      <div class="ef-sheet">
        <h2 class="ef-strip">What happened</h2>
        <Show when={events().length} fallback={<p class="ef-note">Nothing recorded yet.</p>}>
          <RevisionTable revisions={eventRevisions(events(), props.now, titlesOf(props.board?.tree))} />
        </Show>
      </div>
    </div>
  );
}
