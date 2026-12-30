// The page of a work, in the shell under Repositories: its title with where it stands, then two
// columns. The left one goes by attention: what needs the person now, each failed check with
// why, what the change weakens, what it is for, what its proof does not show, and its pictures.
// The right one is the work's runs as a revision
// table and the checks of the run picked. On a phone the two are one column in that order.
// Everything updates live.

import { type JSX, Match, Show, Switch, batch, createEffect, createMemo, createSignal, mergeProps, on, onCleanup } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { questionOpen } from "./AcceptQuestion";
import { agoShort, span } from "./admin";
import { failedOf } from "./failed";
import { Failures } from "./Failures";
import { hoped, seen } from "./hopes";
import { limitsOf } from "./limits";
import { GATHER_MS, Feed, type Status, connect } from "./live";
import { same } from "./notes";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { Loader } from "./parts/Loader";
import { TitleFooter } from "./parts/TitleBlock";
import { PictureReview, reviewDoor } from "./PicturesPanel";
import { pageOf } from "./place";
import type { PictureVerdict, Review, Run, Snapshot, Viewer } from "./proof";
import { LOOK_MS, type Looker, canSay, askViewer, opening, standingOf, viewerOf } from "./review";
import { ShareControl } from "./ShareControl";
import { stuckShown } from "./StuckSheet";
import { short } from "./short";
import { Frame, type Key } from "./shell/Frame";
import { type Looks, looksOf, roundOf } from "./rounds";
import { type Headline, conflictBeside, conflictLine, headline } from "./standing";
import { Unshown } from "./Unshown";
import { Now } from "./WorkNow";
import { WhatFor } from "./WhatFor";
import { First, Rest, firstOf } from "./WorkPictures";
import { Checks, Runs } from "./WorkRuns";
import { Weakenings } from "./Weakenings";
import { lastOf, webAddress } from "./work";
import "./parts/drawing.css";
import "./work.css";

/** A work's page; through a share link (`shared`, its token) it only views. */
export function App(props: { shared?: string | undefined }) {
  const [status, setStatus] = createSignal<Status["kind"]>("connecting");
  const [gone, setGone] = createSignal("");
  const [work, setWork] = createStore<{ state?: Snapshot }>({});
  // The verdicts stay as they came, out of the store: every picture asks for its own, and a list
  // the store changes in place could not be sorted by picture once (see `review.ts`). A list that
  // says the same, as each event of a work nobody judged brings, draws nothing again.
  const [verdicts, setVerdicts] = createSignal<PictureVerdict[]>([], { equals: same });
  // The run a person picked; until then the one `opening` names, so a new run shows as it opens.
  const [picked, setPicked] = createSignal<string | null>(null);
  // Running checks show their time as it passes.
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 1000);
  const stop = connect(location.pathname, () => new Feed(), (next: Status) => {
    setStatus(next.kind);
    if (next.kind === "live") {
      const { state } = next;
      batch(() => {
        setVerdicts(state.verdicts ?? []);
        setWork("state", reconcile({ ...state, verdicts: [] }, { key: "id" }));
        seen();
      });
    }
    if (next.kind === "gone") setGone(next.why);
  }, GATHER_MS);
  onCleanup(() => {
    stop();
    clearInterval(tick);
  });
  // The work with what this person said that the host has not settled yet, for the pictures.
  const whole = mergeProps(() => work.state, {
    get verdicts() {
      return verdicts();
    },
  }) as Snapshot;
  const said = createMemo(() => work.state && hoped(whole));
  const shown = createMemo(() => {
    const runs = work.state?.runs ?? [];
    return runs.find((r) => r.id === picked()) ?? opening(runs);
  });
  // Who looks, asked once the work says its repository.
  const [viewer, setViewer] = createSignal<Looker>();
  // Each time the host is asked is counted: an answer that comes after that of a later one is old
  // and says nothing.
  let asks = 0;
  let heard = 0;
  const hear = (ask: number, found: Viewer) => {
    if (ask < heard) return;
    heard = ask;
    setViewer((was) => (same(was, found) ? was : found));
  };
  const repository = createMemo(() => work.state?.work.repository);
  // Through a share link the page only views, whoever looks: the host is not asked.
  createEffect(
    on(
      repository,
      (repo) => {
        if (props.shared) setViewer("shared");
        else if (repo) {
          const ask = ++asks;
          void viewerOf(repo).then((found) => hear(ask, found));
        }
      },
      { defer: false },
    ),
  );
  // Who looks may have signed out or lost a role since: asked again before they decide something.
  // Whether the host said it, to this or meanwhile to a later one.
  const lookAgain = async () => {
    const repo = repository();
    if (!repo) return false;
    const ask = ++asks;
    const found = await askViewer(repo, AbortSignal.timeout(LOOK_MS));
    if (found) hear(ask, found);
    return !!found || heard > ask;
  };
  createEffect(() => {
    const w = work.state?.work;
    if (w) document.title = `${w.pull?.title || w.branch} · Fearlezz`;
  });
  // The review, when it is of the head of the run shown.
  const review = createMemo(() => {
    const r = work.state?.review;
    return r && r.head === shown()?.head ? r : undefined;
  });
  const stuck = () => (props.shared ? undefined : stuckShown(work.state?.review, now()));
  const door = reviewDoor();
  // Review opens on the large picture while it waits, else on what waits.
  const first = createMemo(() => {
    const run = shown();
    return run && work.state ? firstOf(run, work.state) : undefined;
  });
  // Each event makes the pictures anew; the large one stays on the page and only takes what changed.
  const hasFirst = createMemo(() => !!first());
  const opensOn = (run: Run) => {
    const large = first();
    return large && standingOf(said() ?? work.state!, run, large) === "none" ? large.key : undefined;
  };
  // What waits for a look in any run, and the way there: its run shown, the review on its first.
  const looks = createMemo(() => (work.state ? looksOf(said() ?? work.state) : []));
  const look = (l: Looks) =>
    batch(() => {
      setPicked(l.run.id);
      door.show(true, l.pictures[0]!.key);
    });
  // Until CI starts on the commit the parts of what was asked are about, none stands anywhere: a
  // local run is the agent's word, and CI of an older commit says nothing of this one.
  const ciStarted = createMemo(() => !!work.state?.runs.some((r) => r.source.kind === "ci" && r.head === work.state?.what_for?.head));
  const pictured = () => !!shown()?.checks.some((c) => c.look);
  const keys = (): Key[] => {
    const k: Key[] = [];
    if (stuck() && canSay(viewer())) k.push(["R", "check again"]);
    else if (pictured()) k.push(["R", "review"]);
    if (!props.shared && canSay(viewer())) k.push(["S", "share"]);
    return k;
  };

  return (
    <Frame page="repository" shared={!!props.shared} live={status() === "connecting" ? undefined : status() === "live"} keys={keys()} esc={questionOpen() ? "cancel" : undefined}>
      <Switch>
        <Match when={status() === "gone"}>
          <div class="wk-alone" data-gone>
            <section class="wk-sheet">
              <h2 class="wk-strip">Why this page is not here</h2>
              <p class="wk-in">{gone()}</p>
            </section>
          </div>
        </Match>
        <Match when={work.state}>
          {(state) => (
            <div class="wk-page">
              <Head state={state()} run={shown()} review={review()} viewer={viewer()} shared={props.shared} now={now()} />
              <Show
                when={state().runs.length > 0}
                fallback={
                  <>
                    <div class="bp-hatched wk-quiet" data-empty>
                      <section class="wk-sheet wk-in">
                        <p class="wk-big">No runs yet.</p>
                        <p class="wk-soft">The page fills as CI proves the work.</p>
                      </section>
                    </div>
                    <Show when={state().what_for}>{(asked) => <WhatFor asked={asked()} />}</Show>
                  </>
                }
              >
                <div class="wk-cols">
                  <div class="wk-main">
                    <Show when={shown()} keyed>
                      {(run) => (
                        <>
                          <Now
                            state={said() ?? state()}
                            run={run}
                            review={review()}
                            line={lineOf(state(), run, review(), viewer())}
                            viewer={viewer()}
                            onLookAgain={lookAgain}
                            live={status() === "live"}
                            shared={props.shared}
                            now={now()}
                            onReview={() => door.show(true, opensOn(run))}
                            looks={looks()}
                            onLook={look}
                            first={
                              hasFirst()
                                ? () => <Show when={first()}>{(shown) => <First shown={shown()} run={run} onOpen={(key) => door.show(true, key)} />}</Show>
                                : undefined
                            }
                          />
                          <Show when={failedOf(run).length}>
                            <Failures checks={failedOf(run)} />
                          </Show>
                          <Show when={review()?.weakened.length ? review() : undefined}>{(r) => <Weakenings review={r()} />}</Show>
                          <Show when={state().what_for}>{(asked) => <WhatFor asked={asked()} run={ciStarted() ? run : undefined} mine={!props.shared && !state().work.closed && canSay(viewer())} onOpen={(key) => door.show(true, key)} />}</Show>
                          <Show when={limitsOf(run, state().runs).length}>
                            <Unshown items={limitsOf(run, state().runs)} />
                          </Show>
                          <Rest run={run} state={said() ?? state()} first={first()} onReview={(picture) => door.show(true, picture)} />
                          <Show when={pictured()}>
                            <PictureReview run={run} state={said() ?? state()} viewer={viewer()} door={{ ...door, show: (on, picture) => door.show(on, picture ?? (on ? opensOn(run) : undefined)) }} />
                          </Show>
                        </>
                      )}
                    </Show>
                  </div>
                  <aside class="wk-side" aria-label="Runs and checks">
                    <Runs state={said() ?? state()} looks={looks()} shown={shown()} now={now()} onShow={setPicked} onLook={look} />
                    <Show when={shown()}>{(run) => <Checks run={run()} round={roundOf(state().runs, run().head)} now={now()} />}</Show>
                  </aside>
                </div>
              </Show>
              <TitleFooter
                cells={[
                  { label: "repository", value: state().work.repository },
                  { label: state().work.pull ? "pull" : "branch", value: state().work.pull ? `#${state().work.pull!.number}` : state().work.branch },
                  { label: "rounds", value: String(roundOf(state().runs, state().runs[0]?.head ?? "")) },
                  { label: "updated", value: status() === "live" ? "live" : "connecting", ok: status() === "live" },
                ]}
              />
            </div>
          )}
        </Match>
        <Match when={true}>
          <div class="wk-page">
            <Loader rows={5} label="Connecting" />
          </div>
        </Match>
      </Switch>
    </Frame>
  );
}

/** Where the work stands: the conflict GitHub says, else the run shown as `headline` words it. */
function lineOf(state: Snapshot, run: Run, review: Review | undefined, viewer: Looker | undefined): Headline {
  return conflictLine(state.review, viewer) ?? headline(run, review, viewer);
}

/** The headline's word as a mark beside the title: pen filled for what needs a person or failed,
 * ok filled when proved, quiet while it proves or for a local run. */
function StateMark(props: { line: Headline | undefined; stuck: boolean; running: boolean }) {
  const lower = (w: string) => w.charAt(0).toLowerCase() + w.slice(1);
  const mark = (): { level: "quiet" | "strong"; tone: "pen" | "ok"; word: string } | undefined => {
    if (props.stuck) return { level: "strong", tone: "pen", word: "stuck" };
    const l = props.line;
    if (!l) return undefined;
    if (l.tone === "local") return { level: "quiet", tone: "pen", word: "local run" };
    if (l.tone === "run") return { level: "quiet", tone: "pen", word: props.running ? "proving" : lower(l.word) };
    return { level: "strong", tone: l.tone === "ok" ? "ok" : "pen", word: lower(l.word) };
  };
  return (
    <Show when={mark()}>
      {(m) => (
        <span class="wk-state" data-state-mark={props.stuck ? "stuck" : props.line?.tone} title={props.line?.title}>
          <Mark level={m().level} tone={m().tone} seed="state">
            {m().word}
          </Mark>
        </span>
      )}
    </Show>
  );
}

/** The work's head: where it is, its title and state, how long it has stood so, and its title
 * block cells (branch, head, pull, preview, share). */
function Head(props: { state: Snapshot; run: Run | undefined; review: Review | undefined; viewer: Looker | undefined; shared: string | undefined; now: number }) {
  const w = () => props.state.work;
  const stuck = () => (props.shared ? undefined : stuckShown(props.state.review, props.now));
  const line = () => props.run && lineOf(props.state, props.run, props.review, props.viewer);
  const age = () => {
    const s = stuck();
    if (s) return `stuck for ${span(props.now - s.since)}`;
    const run = props.run;
    if (!run) return "no runs yet";
    if (run.state === "running") return `proving since ${span(props.now - run.opened)}`;
    return `updated ${agoShort(props.now - lastOf(run))}`;
  };
  const where = () => `${w().repository} · ${w().pull ? `pull ${w().pull!.number}` : w().branch}`;
  return (
    <header class="wk-head">
      <Show when={!props.shared} fallback={<span class="wk-crumb">{where()}</span>}>
        <a class="wk-crumb" href={`/${w().repository}`} data-repository>
          {where()}
        </a>
      </Show>
      <div class="wk-title">
        {/* Takes the focus when the card that had it goes away. */}
        <h1 data-title tabindex="-1">{w().pull?.title || w().branch}</h1>
        <StateMark line={line()} stuck={!!stuck()} running={props.run?.state === "running"} />
        <Show when={conflictBeside(props.state.review, w().closed)}>
          {(base) => (
            <span class="wk-state" data-conflict-mark title={`GitHub cannot merge it into ${base()} until a push resolves the conflict`}>
              <Mark level="strong" seed="conflict">
                conflicts with {base()}
              </Mark>
            </span>
          )}
        </Show>
      </div>
      <div class="wk-age" data-age>
        <Measure>
          {age()}
          <Show when={props.run}>{(run) => <> · round {roundOf(props.state.runs, run().head)}</>}</Show>
        </Measure>
      </div>
      <div class="wk-cells">
        <Cell label="branch">
          <code class="branch">{w().branch}</code>
        </Cell>
        <Show when={props.run}>
          {(run) => (
            <Cell label="head" title="The commit the run shown proves">
              <code class="head">{short(run().head)}</code>
            </Cell>
          )}
        </Show>
        <Show when={w().pull}>
          {(pull) => (
            <Cell label="pull">
              <Show when={pull().url} fallback={<>#{pull().number}</>}>
                {(url) => (
                  <a href={url()} target="_blank" rel="noopener noreferrer" data-pull>
                    #{pull().number}
                  </a>
                )}
              </Show>
            </Cell>
          )}
        </Show>
        {/* The deploy its proof made of this head, which a person can open and try. */}
        <Show when={props.review?.head === props.run?.head && webAddress(props.review?.preview)}>
          {(url) => (
            <Cell label="preview">
              <a data-preview href={url()} target="_blank" rel="noopener noreferrer">
                open
              </a>
            </Cell>
          )}
        </Show>
        <Show when={!props.shared && canSay(props.viewer)}>
          <ShareControl work={w()} />
        </Show>
      </div>
      <Show when={props.shared}>
        {/* Said once: a share only looks, and review is on the work's own page. */}
        <p class="wk-shared" data-shared>
          You can look, not review.
          <a href={`/login?next=${encodeURIComponent(pageOf(w()))}`} data-sign-in>
            Sign in to review
          </a>
        </p>
      </Show>
    </header>
  );
}

/** A title block cell on the band: its label small, its value under it. */
export function Cell(props: { label: string; title?: string; children: JSX.Element }) {
  return (
    <div class="wk-cell" title={props.title}>
      <span class="wk-cell-label">{props.label}</span>
      <span class="wk-cell-value">{props.children}</span>
    </div>
  );
}
