// What the work needs now, first on its page, as one card drawn by how much it asks of the person
// looking: the pencil frame only when it needs them (pictures wait for their look, review is
// stuck, a weaker proof waits for their accept, it is ready for their merge), a title strip when something is to be fixed or
// waits for someone else, and a hatched margin while it proves or when all is well.

import { For, type JSX, Match, Show, Switch, createComputed, createSignal, onCleanup } from "solid-js";
import { unwrap } from "solid-js/store";
import { AcceptQuestion } from "./AcceptQuestion";
import { bare } from "./admin";
import { dur } from "./repository";
import { failedOf } from "./failed";
import { nextOf } from "./guide";
import { Button, LinkButton } from "./parts/Button";
import { Card } from "./parts/Card";
import { Mark } from "./parts/Mark";
import type { Merging, Review, Run, Snapshot } from "./proof";
import { whileSeen } from "./reading";
import { type Looker, NO_ACCEPT, type Weakened, accept, canAccept, canSay, localBy, maySignIn, merge, signIn, signedIn } from "./review";
import { short } from "./short";
import type { Looks } from "./rounds";
import { type Headline, conflictBeside, draftHeld, headline } from "./standing";
import { StuckSheet, stuckShown } from "./StuckSheet";
import { LookList, looksSaid } from "./WorkLooks";
import { lastOf, webAddress } from "./work";
import { list, sentence, stopped } from "./words";

/** How often an open question to accept asks the host again who looks, in milliseconds. */
const ASK_AGAIN = 20_000;

type Kind = "conflict" | "running" | "accept" | "look" | "failed" | "local" | "draft" | "merge" | "calm";

/** The newest finished CI run of the head `review` is of: what a merge is asked on,
 * since a local run proves nothing. */
const provenRun = (runs: Run[], review: Review): Run | undefined => runs.find((r) => r.head === review.head && r.state === "done" && r.source.kind === "ci");

export function Now(props: {
  state: Snapshot;
  run: Run;
  review: Review | undefined;
  line: Headline;
  viewer: Looker | undefined;
  /** Asks the host again who looks; whether it said. */
  onLookAgain: () => Promise<boolean>;
  /** Whether what is shown is what the host says now. */
  live: boolean;
  shared: string | undefined;
  now: number;
  onReview: () => void;
  /** Every picture that waits for a look, by the run that shows it. */
  looks: Looks[];
  onLook: (looks: Looks) => void;
  /** The first changed picture, large. */
  first: (() => JSX.Element) | undefined;
}) {
  const stuck = () => (props.shared ? undefined : stuckShown(props.state.review, props.now));
  // The run a merge is asked on, whichever run of the head the page shows: a newer local run
  // never hides it.
  const toMerge = () => {
    const r = props.review;
    if (!r?.merging) return undefined;
    const may = r.merging.kind === "merged" || (!props.state.work.closed && canSay(props.viewer));
    return may ? provenRun(props.state.runs, r) : undefined;
  };
  const kind = (): Kind => {
    if (props.state.review?.state === "conflict") return "conflict";
    if (draftHeld(props.review, props.state.work.closed)) return "draft";
    if (toMerge()) return "merge";
    if (props.run.state === "running") return "running";
    const r = props.review;
    if (r?.weakened.length && !r.accept) return "accept";
    if (props.line.tone === "local") return "local";
    // The pictures of a head pushed over changed, and nobody is asked about them any more.
    if (props.line.tone === "look") return props.review || !props.state.review ? "look" : "calm";
    if (props.line.tone === "bad") return "failed";
    return "calm";
  };
  const pictured = () => props.run.checks.some((c) => c.look);
  // Pictures wait in a run the page does not show: each run with some is listed, so none is
  // looked for run by run.
  const elsewhere = () => props.looks.some((l) => l.run.id !== props.run.id);
  const here = () => props.looks.some((l) => l.run.id === props.run.id);
  const lookList = () => <LookList looks={props.looks} runs={props.state.runs} onLook={props.onLook} />;
  const preview = () => (props.review?.head === props.run.head ? webAddress(props.review?.preview) : undefined);
  const review = (kind: "filled" | "outline") => (
    <Show when={pictured()}>
      <Button kind={kind} keyHint="R" onClick={() => props.onReview()} data-open-review>
        Review
      </Button>
    </Show>
  );
  return (
    <div class="wk-now" data-now={stuck() ? "stuck" : kind()}>
      <Show when={!props.shared}>
        <StuckSheet work={props.state.work} review={props.state.review} runs={props.state.runs} viewer={props.viewer} now={props.now} />
      </Show>
      <Show when={conflictBeside(props.state.review, props.state.work.closed)}>
        {(base) => <Conflict base={base()} review={props.state.review!} />}
      </Show>
      <Show when={!props.state.work.closed && props.state.review?.merge_withdrawn}>
        {(why) => (
          <Sheet title="Merge withdrawn">
            <p class="wk-soft" role="status" data-merge-withdrawn>
              {why()}
            </p>
          </Sheet>
        )}
      </Show>
      <Show when={elsewhere() && (stuck() || kind() !== "look")}>
        <Show
          when={canSay(props.viewer)}
          fallback={
            <Sheet title="Waits for a look">
              <p class="wk-big">{looksSaid(props.looks)}.</p>
              {lookList()}
            </Sheet>
          }
        >
          <Card level="needs" title="Waits for you" seed="looks">
            <div class="wk-in">
              <p class="wk-big">{looksSaid(props.looks)}.</p>
              {lookList()}
            </div>
          </Card>
        </Show>
      </Show>
      <Show when={!stuck()}>
        <div data-standing={props.line.tone} title={props.line.title} role="status">
          <Switch>
            <Match when={kind() === "conflict"}>
              <Sheet title="Now" end="the agent's to fix">
                <p class="wk-big">{sentence(props.line.detail)}</p>
                <p class="wk-soft">{props.line.title || "Rebase on the base branch or merge it in; the proof runs again on the next push."}</p>
              </Sheet>
            </Match>
            <Match when={kind() === "running"}>
              <Proving run={props.run} state={props.state} line={props.line} now={props.now} />
            </Match>
            <Match when={kind() === "accept"}>
              <Accept review={props.review!} run={props.run} runs={props.state.runs} viewer={props.viewer} onLookAgain={props.onLookAgain} live={props.live} repository={props.state.work.repository} />
            </Match>
            <Match when={kind() === "look" && canSay(props.viewer)}>
              <Card level="needs" title="Waits for you" seed="now">
                <div class="wk-in">
                  <div class="wk-ask">
                    <div>
                      <p class="wk-big">{sentence(props.line.detail)}</p>
                      <p class="wk-soft">After that, the proof is done.</p>
                    </div>
                    <div class="wk-act">
                      <Show when={preview()}>
                        {(url) => (
                          <LinkButton kind="text" href={url()} target="_blank" rel="noopener noreferrer">
                            Open the preview
                          </LinkButton>
                        )}
                      </Show>
                      <Show when={here() || !elsewhere()}>{review("filled")}</Show>
                    </div>
                  </div>
                  <Show when={elsewhere()}>{lookList()}</Show>
                  {props.first?.()}
                </div>
              </Card>
            </Match>
            <Match when={kind() === "look"}>
              <Sheet title="Now" end={signedIn(props.viewer) || props.shared ? "waits for a look" : undefined}>
                <p class="wk-big">{sentence(props.line.detail)}</p>
                <p class="wk-soft">
                  {props.shared ? "A person with write access looks at them on the work's own page." : maySignIn(props.viewer) ? "Sign in with write access to say how they look." : "Saying how they look needs write access on GitHub."}
                </p>
                <Show when={elsewhere()}>{lookList()}</Show>
                <div class="wk-act">
                  <Show when={here() || !elsewhere()}>{review("outline")}</Show>
                  <Show when={maySignIn(props.viewer)}>
                    <LinkButton kind="text" href={signIn()} data-sign-in>
                      Sign in to review
                    </LinkButton>
                  </Show>
                </div>
              </Sheet>
            </Match>
            <Match when={kind() === "failed"}>
              <Sheet title="Now" end="the agent's to fix">
                <Show
                  when={failedOf(props.run).length}
                  fallback={
                    <>
                      <p class="wk-big">{sentence(props.line.detail)}</p>
                      <p class="wk-soft" data-next>
                        {nextOf(props.run, props.state)}
                      </p>
                      <div class="wk-act">{review("outline")}</div>
                    </>
                  }
                >
                  <p class="wk-big">
                    {list(failedOf(props.run).map((c) => c.id))} failed on {short(props.run.head)}.
                  </p>
                  <p class="wk-soft">Why each failed is below. The proof runs again on the agent's next push.</p>
                </Show>
              </Sheet>
            </Match>
            <Match when={kind() === "local"}>
              <Sheet
                title="Now"
                end={
                  <span data-unproven title="A local run is the agent's word: notes reach the agent now, verdicts wait for CI">
                    <Mark level="quiet">{localBy(props.run)}'s local run, notes only</Mark>
                  </span>
                }
              >
                {/* It starts with who ran it, whose login keeps its case. */}
                <p class="wk-big">{stopped(props.line.detail)}</p>
                <p class="wk-soft">A local run is the agent's word: notes on its pictures reach the agent now, verdicts wait for CI.</p>
                <div class="wk-act">{review("outline")}</div>
              </Sheet>
            </Match>
            <Match when={kind() === "draft"}>
              <Draft head={props.review!.head} pull={props.state.work.pull?.url} review={review("outline")} />
            </Match>
            <Match when={kind() === "merge" && toMerge()}>
              {(run) => <Merge merging={props.review!.merging!} run={run()} line={headline(run(), props.review, props.viewer)} pull={props.state.work.pull?.url} review={review("outline")} />}
            </Match>
            <Match when={kind() === "calm"}>
              <div class="bp-hatched wk-quiet">
                <section class="wk-sheet wk-in">
                  <p class="wk-big">{props.line.word}</p>
                  <p class="wk-soft">{sentence(props.line.detail)}</p>
                  <Show when={props.line.tone === "look"}>
                    <p class="wk-soft" data-next>
                      A newer push took its place, so nobody needs to look.
                    </p>
                  </Show>
                  <Show when={pictured()}>
                    <div class="wk-act">{review("outline")}</div>
                  </Show>
                </section>
              </div>
            </Match>
          </Switch>
        </div>
      </Show>
      <Show when={props.first && (stuck() || !(kind() === "look" && canSay(props.viewer)))}>
        <Sheet title="First picture">{props.first?.()}</Sheet>
      </Show>
    </div>
  );
}

/** A head CI did prove that conflicts with its base: said beside where its proof stands, which
 * stays as it was. */
function Conflict(props: { base: string; review: Review }) {
  return (
    <div data-conflict={props.base}>
      <Sheet title="Merge conflict" end="the agent's to fix">
        <p class="wk-big">Conflicts with {props.base}.</p>
        <p class="wk-soft">
          {props.review.state === "approved" ? `The proof of ${short(props.review.head)} stands, but` : "Until that is resolved"} GitHub cannot merge it. Rebase on {props.base} or merge it in; the push is
          proven again.
        </p>
      </Sheet>
    </div>
  );
}

/** A proven change whose pull request is a draft: what holds the merge, and where to lift it. */
function Draft(props: { head: string; pull: string | null | undefined; review: JSX.Element }) {
  return (
    <div data-draft-held>
      <Sheet title="Now" end="draft">
        <p class="wk-big">Still a draft.</p>
        <p class="wk-soft">The proof of {short(props.head)} stands, but GitHub does not merge a draft. Mark it ready for review there first.</p>
        <div class="wk-act">
          {props.review}
          <Show when={webAddress(props.pull)}>
            {(url) => (
              <LinkButton kind="text" href={url()} target="_blank" rel="noopener noreferrer">
                Open on GitHub
              </LinkButton>
            )}
          </Show>
        </div>
      </Sheet>
    </div>
  );
}

/** A plain sheet with its title strip: the title on the band, and what it says at the end. */
export function Sheet(props: { title: JSX.Element; end?: JSX.Element; class?: string; children: JSX.Element; data?: Record<string, string> }) {
  return (
    <section class={`wk-sheet ${props.class ?? ""}`} {...(props.data ?? {})}>
      <h2 class="wk-strip">
        <span class="wk-strip-title">{props.title}</span>
        <Show when={props.end}>
          <span class="wk-strip-end">{props.end}</span>
        </Show>
      </h2>
      <div class="wk-in">{props.children}</div>
    </section>
  );
}

/** The newest finished CI run of the same job and leg before `run`: how long it usually takes. */
function usualOf(run: Run, runs: Run[]): number | undefined {
  const s = run.source;
  if (s.kind !== "ci") return undefined;
  const before = runs.find((r) => r.id !== run.id && r.state === "done" && r.source.kind === "ci" && r.source.job === s.job && (r.source.leg ?? null) === (s.leg ?? null));
  return before ? lastOf(before) - before.opened : undefined;
}

/** Round spans a scale bar steps by, in seconds. */
const UNITS = [15, 30, 60, 120, 300, 600, 900, 1800, 3600];

/** A scale bar's length for `seconds`: about four round steps past them, each named. */
function scaleOf(seconds: number): { length: number; steps: { at: number; label: string }[] } {
  const unit = UNITS.find((u) => seconds / u <= 4) ?? 3600;
  const n = Math.max(1, Math.ceil(seconds / unit));
  return { length: n * unit, steps: Array.from({ length: n + 1 }, (_, i) => ({ at: i / n, label: i === 0 ? "0" : dur(i * unit) })) };
}

/** A run that proves: how far it is, what runs, what waits for a runner, and its time so far on
 * a scale bar against the time the same job took last. */
function Proving(props: { run: Run; state: Snapshot; line: Headline; now: number }) {
  const elapsed = () => Math.max(0, props.now - props.run.opened);
  const usual = () => usualOf(props.run, props.state.runs);
  const scale = () => {
    const u = usual();
    return u == null ? undefined : { ...scaleOf(Math.max(u, elapsed())), usual: u };
  };
  const queued = () => (props.state.waiting ?? []).filter((j) => j.head === props.run.head).map((j) => `${j.name} queued`);
  const at = (f: number) => `${Math.min(100, f * 100)}%`;
  return (
    <div class="bp-hatched wk-quiet">
      <section class="wk-sheet wk-in">
        <div class="wk-row">
          <p class="wk-big">{props.line.word}</p>
          <Mark level="quiet">running</Mark>
        </div>
        <p class="wk-soft">{[props.line.detail, ...queued()].filter(Boolean).join(" · ")}</p>
        <Show when={scale()}>
          {(s) => (
            <div class="wk-scale" data-scale title={`Running ${dur(elapsed())}; the last run of this job took ${dur(s().usual)}`}>
              <div class="wk-scale-bar">
                <i class="wk-scale-now" style={{ width: at(elapsed() / s().length) }} />
                <i class="wk-scale-usual" style={{ left: at(s().usual / s().length) }} />
                <For each={s().steps}>
                  {(step) => (
                    <span class="wk-scale-step" style={{ left: at(step.at) }}>
                      {step.label}
                    </span>
                  )}
                </For>
              </div>
              <span class="wk-scale-said">
                {dur(elapsed())} so far, usually {dur(s().usual)}
              </span>
            </div>
          )}
        </Show>
      </section>
    </div>
  );
}

/** A proven change someone with write access may merge: the merge itself, how far GitHub is with
 * one that was asked, and why GitHub would not, with the pull request there as the other way. */
function Merge(props: { merging: Merging; run: Run; line: Headline; pull: string | null | undefined; review: JSX.Element }) {
  const [error, setError] = createSignal("");
  const [sending, setSending] = createSignal(false);
  const send = async () => {
    setSending(true);
    setError((await merge(props.run.id)) ?? "");
    setSending(false);
  };
  const refused = () => (props.merging.kind === "refused" ? props.merging.why : undefined);
  const merged = () => props.merging.kind === "merged";
  return (
    <Show
      when={!merged() && props.merging.kind !== "asked"}
      fallback={
        <div class="bp-hatched wk-quiet">
          <section class="wk-sheet wk-in" data-merging={props.merging.kind}>
            <div class="wk-row">
              <p class="wk-big">{merged() ? "Merged" : "Merging"}</p>
              <Show when={!merged()}>
                <Mark level="quiet">asked</Mark>
              </Show>
            </div>
            <p class="wk-soft">
              {merged() ? `GitHub merged ${short(props.run.head)}.` : `GitHub was asked to merge ${short(props.run.head)}. This page says so when it has.`}
            </p>
            <Show when={merged()}>
              <div class="wk-act">{props.review}</div>
            </Show>
          </section>
        </div>
      }
    >
      <Card level="needs" title={refused() ? "GitHub did not merge it" : "Ready to merge"} count={<Mark level="strong">merge</Mark>} seed="now">
        <div class="wk-in">
          <p class="wk-big">{sentence(props.line.detail)}</p>
          <Show when={refused()} fallback={<p class="wk-soft">GitHub says it merges. All its commits become one, titled as the pull request.</p>}>
            {(why) => <p class="wk-soft">{why()}</p>}
          </Show>
          <div class="wk-act">
            <Button kind="filled" data-merge disabled={sending()} title={`Merges the pull request at ${short(props.run.head)}, the commit that was proven`} onClick={() => void send()}>
              {refused() ? "Try again" : "Merge"}
            </Button>
            {props.review}
            <Show when={webAddress(props.pull)}>
              {(url) => (
                <LinkButton kind="text" href={url()} target="_blank" rel="noopener noreferrer">
                  Open on GitHub
                </LinkButton>
              )}
            </Show>
          </div>
          <Show when={error()}>
            <p class="wk-error" role="alert">
              {error()}
            </p>
          </Show>
        </div>
      </Card>
    </Show>
  );
}

/** What a question to accept is of, copied as it was shown, since what the page shows changes in
 * place: the run, its commit and what it weakens, and all of it as one text (`proof`). */
type Question = { run: string; shown: Weakened; proof: string };

/** A weaker proof that waits for an admin's accept of its head: the accept itself for an admin,
 * and who can give it for anyone else. Its button only asks; only Accept in the question accepts,
 * exactly what was shown when it was asked. */
function Accept(props: { review: Review; run: Run; runs: Run[]; viewer: Looker | undefined; onLookAgain: () => Promise<boolean>; live: boolean; repository: string }) {
  let card!: HTMLDivElement;
  const [error, setError] = createSignal("");
  const [sending, setSending] = createSignal(false);
  // What was accepted here, which is not asked again while the review still says it waits.
  const [sent, setSent] = createSignal<string>();
  const [question, setQuestion] = createSignal<Question>();
  const target = () => props.runs.find((r) => r.id === props.review.to_accept);
  const proof = () => JSON.stringify([props.review.to_accept, props.review.head, props.review.weakened]);
  const ask = () => {
    const run = target();
    if (!run) return;
    setError("");
    const { head, weakened } = props.review;
    setQuestion({ run: run.id, shown: { head, weakened: structuredClone(unwrap(weakened)) }, proof: proof() });
    card.querySelector("[data-accept-confirm]")?.lastElementChild?.scrollIntoView({ block: "nearest" });
  };
  // Ends the question: the focus its buttons had goes on to the card.
  const end = () => {
    if (document.activeElement?.closest("[data-accept-confirm]")) card.focus({ preventScroll: true });
    setQuestion(undefined);
  };
  // It ends once that very proof no longer waits for this person, or the page can no longer tell,
  // and does not come back with it. Computed, so before the page takes its buttons away: an effect
  // comes after, when the focus is lost already.
  createComputed(() => {
    const q = question();
    if (q && !(props.live && canAccept(props.viewer) && target() && !props.review.accept && proof() === q.proof)) end();
  });
  // The card may go away while it has the focus: that goes on to the page's title.
  onCleanup(() => {
    if (card.contains(document.activeElement)) document.querySelector<HTMLElement>("[data-title]")?.focus({ preventScroll: true });
  });
  const confirmed = async () => {
    const q = question();
    if (!q) return;
    // Some browsers give a button no focus when it is clicked, so it may be nowhere already.
    if (document.activeElement === document.body) card.focus({ preventScroll: true });
    end();
    setSending(true);
    const refused = await accept(q.run, q.shown);
    if (refused) setError(refused);
    else setSent(q.proof);
    setSending(false);
  };
  const done = () => sent() === proof();
  const n = () => props.review.weakened.length;
  const what = () => `${n()} ${n() === 1 ? "part" : "parts"} of the proof ${n() === 1 ? "is" : "are"} weaker than on ${props.run.base}.`;
  return (
    <div class="wk-accept" data-accept-card tabindex="-1" ref={card}>
      <Show
        when={canAccept(props.viewer)}
        fallback={
          <Sheet title="Now" end="waits for an admin">
            <p class="wk-big">{what()}</p>
            <p class="wk-soft">An admin of {props.repository} accepts a weaker proof, or the agent puts the proof back.</p>
            <Switch>
              <Match when={signedIn(props.viewer)}>
                <p class="wk-soft" data-cannot title={`Only an admin of ${props.repository} can accept a weaker proof`}>
                  Needs an admin.
                </p>
              </Match>
              <Match when={maySignIn(props.viewer)}>
                <div class="wk-act">
                  <LinkButton kind="text" href={signIn()} data-sign-in title={`Accepting needs admin rights on ${props.repository}`}>
                    Sign in to accept
                  </LinkButton>
                </div>
              </Match>
            </Switch>
          </Sheet>
        }
      >
        <Card level="needs" title="A weaker proof waits for your accept" count={<Mark level="strong">accept</Mark>} seed="now">
          <div class="wk-in">
            <p class="wk-big">{what()}</p>
            <p class="wk-soft">Fearlezz can't tell if it still proves as much. Read each change below, then decide.</p>
            <Show
              when={question()}
              keyed
              fallback={
                <div class="wk-act">
                  <Button
                    kind="filled"
                    data-accept
                    disabled={sending() || done() || !target() || !props.live}
                    title={`Asks first, then accepts exactly these weakenings of ${short(props.review.head)} and runs its proof job again`}
                    onClick={ask}
                  >
                    Accept
                  </Button>
                </div>
              }
            >
              {(q) => <Asked question={q} onLookAgain={props.onLookAgain} onAccept={() => void confirmed()} onCancel={end} />}
            </Show>
            <Show when={done()}>
              <p class="wk-soft" data-accept-sent>
                Accepted. Its proof job runs again.
              </p>
            </Show>
            <Show when={!target()}>
              <p class="wk-soft" data-accept-none>
                {NO_ACCEPT}
              </p>
            </Show>
            <Show when={error()}>
              <p class="wk-error" role="alert">
                {error()}
              </p>
            </Show>
          </div>
        </Card>
      </Show>
    </div>
  );
}

/** The question to accept a weaker proof on its work's page, naming the commit and each weaker part
 * as they were when it was asked. While it is open the host is asked who looks, also when they come
 * back to the page, and it ends when the host does not say. */
function Asked(props: { question: Question; onLookAgain: () => Promise<boolean>; onAccept: () => void; onCancel: () => void }) {
  let open = true;
  onCleanup(() => (open = false));
  const look = async () => {
    if (!(await props.onLookAgain()) && open) props.onCancel();
  };
  void look();
  whileSeen(() => void look(), () => ASK_AGAIN);
  const { head, weakened } = props.question.shown;
  return (
    <AcceptQuestion
      class="wk-confirm"
      ask={`Accept ${weakened.length} weaker ${weakened.length === 1 ? "part" : "parts"} of ${short(head)}? Its proof job runs again.`}
      onAccept={props.onAccept}
      onCancel={props.onCancel}
    >
      <ul class="wk-confirm-parts">
        <For each={weakened}>
          {(w) => (
            <li>
              <code class="wk-check">{"check" in w ? w.check : w.setting}</code> {w.hows.map(bare).join(", ")}
            </li>
          )}
        </For>
      </ul>
    </AcceptQuestion>
  );
}

