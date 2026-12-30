// A repository's page, in the shell: its name and where its default branch stands, what needs
// action with the way to it (`guidance.ts`), then its sections stacked, each in the form that answers it best. 1 open work, live from the listing;
// 2 how a run spends its time, one lane per CI job; 3 health with what is flaky; 4 each check
// with its time trend; 5 published releases (`ReleasesSection.tsx`); 6 admin, what the automation could not settle by itself
// (`Admin.tsx`). Keys 1 to 6 jump to a section, in the page's one scrolling region; the palette
// offers the same jumps. Health, time and checks read the host's stored health of the
// repository; only the releases are GitHub's, which the host asks for.

import { For, type JSX, Match, Show, Switch, createComputed, createEffect, createResource, createSignal, onCleanup, onMount } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { ago } from "./ago";
import { passRate } from "./checks";
import { Sketch } from "./draw/Sketch";
import { type Rng, box, hatch, ln, seg } from "./draw/pencil";
import { questionOpen } from "./AcceptQuestion";
import { AdminSection, adminKeys } from "./AdminSection";
import type { AdminRead } from "./admin";
import { Fill, Ghost, GhostBars, GhostLanes, GhostPage, GhostRows } from "./Ghost";
import { Icon } from "./icons";
import { type Step, calmLine, failedInCi, guidance, partLine, unknownInCi } from "./guidance";
import { inlined } from "./inline";
import { type Status, connect } from "./live";
import { BreakLine } from "./parts/BreakLine";
import { Button, LinkButton } from "./parts/Button";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { ScaleBar } from "./parts/ScaleBar";
import { TitleFooter } from "./parts/TitleBlock";
import type { CheckHealth, Health, LaneCheck, Listed, Listing, RunHealth } from "./proof";
import {
  ListingFeed,
  SECTIONS,
  type SectionId,
  type Works,
  branchStands,
  dur,
  failsMost,
  isLocal,
  openSummary,
  openStands,
  openWork,
  pace,
  sectionOfKey,
  sections,
  stacked,
  steps,
  trend,
} from "./repository";
import { ReleasesSection } from "./ReleasesSection";
import { Conflict, FailedCi, Jumps, LocalRun, RepositoryName, Sheet, Standing, jump } from "./Sheet";
import { commands } from "./shell/commands";
import { Frame } from "./shell/Frame";
import { paletteOpen, typing } from "./shell/Palette";

async function healthOf(repository: string): Promise<Health> {
  const answer = await fetch(`/api/v2/health/${repository}`, { credentials: "same-origin" });
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return (await answer.json()) as Health;
}

export function RepositoryPage(props: { repository: string }) {
  const [status, setStatus] = createSignal<Status["kind"]>("connecting");
  const [gone, setGone] = createSignal("");
  const [list, setList] = createStore<{ state?: Works }>({});
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 30_000);
  // The listing the host put in the page draws it at once; the live connection follows.
  const first = inlined<Listing>();
  const drawn = first?.kind === "snapshot" ? new ListingFeed().take(first) : undefined;
  if (drawn) setList("state", drawn);
  const stop = connect(
    location.pathname,
    () => new ListingFeed(),
    (next: Status<Works>) => {
      setStatus(next.kind);
      if (next.kind === "live") setList("state", reconcile(next.state, { key: "path" }));
      if (next.kind === "gone") setGone(next.why);
    },
  );
  const [health, { refetch }] = createResource(() => props.repository, healthOf);
  const [adminRead, setAdminRead] = createSignal<AdminRead>({ kind: "loading" });
  const admin = () => {
    const read = adminRead();
    return read.kind === "admin" ? read.admin : undefined;
  };
  onCleanup(() => {
    stop();
    clearInterval(tick);
  });
  document.title = `${props.repository} · Fearlezz`;
  const name = () => list.state?.repository ?? props.repository;
  const shown = () => status() !== "gone" && !!list.state;
  // Sections once shown stay, whatever is asked again or changes.
  const [laid, setLaid] = createSignal(false);
  // No open work: the health decides between the sections and a fresh sheet, so neither is
  // drawn until it came.
  const blank = () => !!list.state && openWork(list.state).length === 0;
  const deciding = () => !laid() && blank() && health.loading;
  // A repository nothing has proven yet: no open work, no CI run ended with its proof, and
  // nothing to do about its default branch.
  const fresh = () => !laid() && blank() && !health.loading && !health.error && health()?.runs === 0 && guidance(list.state!, undefined).length === 0;
  const sectioned = () => shown() && !deciding() && !fresh();
  createEffect(() => sectioned() && setLaid(true));
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (!sectioned() || paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      const id = sectionOfKey(e.key);
      if (!id) return;
      e.preventDefault();
      jump(id);
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  // The palette offers the jumps while there are sections to jump to.
  createEffect(() => {
    if (!sectioned()) return;
    onCleanup(
      commands.add(
        ...SECTIONS.map((s, i) => ({
          id: `section:${s.id}`,
          kind: "command" as const,
          title: s.title,
          detail: `section ${i + 1}`,
          run: () => jump(s.id),
        })),
      ),
    );
  });
  return (
    <Frame
      page="repository"
      live={status() === "connecting" ? undefined : status() === "live"}
      keys={sectioned() ? [["1 to 6", "jump to a section"], ...adminKeys(adminRead(), status() === "live", questionOpen())] : []}
      esc={questionOpen() ? "cancel" : undefined}
      head={<Head repository={name()} main={list.state && sections(list.state).main} now={now()} jumps={sectioned()} />}
    >
      <Switch>
        <Match when={status() === "gone"}>
          <div class="rp-alone">
            <Sheet title="Why this page is not here">
              <p class="rp-note">{gone()}</p>
            </Sheet>
          </div>
        </Match>
        <Match when={deciding()}>
          <Loader rows={4} label="Loading" />
        </Match>
        <Match when={fresh()}>
          <Fresh repository={name()} live={status() === "live"} />
        </Match>
        <Match when={list.state}>
          {(state) => (
            <div class="rp-sections">
              <Guide steps={guidance(state(), admin())} calm={calmLine(status() === "live", adminRead(), state().cut, unknownInCi(state()), failedInCi(state()))} part={partLine(adminRead(), state().cut, unknownInCi(state()), failedInCi(state()))} />
              <Section id="work" n={1}>
                <OpenWork works={openWork(state())} now={now()} />
              </Section>
              <Section id="time" n={2}>
                <Healthy health={health} retry={refetch} says ghost={(said) => <TimeGhost said={said} />}>
                  {(h) => <Time health={h} />}
                </Healthy>
              </Section>
              <Section id="health" n={3} wide>
                <Healthy health={health} retry={refetch} ghost={() => <HealthGhost />}>
                  {(h) => <HealthBlock health={h} now={now()} />}
                </Healthy>
              </Section>
              <Section id="checks" n={4}>
                <Healthy
                  health={health}
                  retry={refetch}
                  ghost={() => (
                    <Sheet n={4} title="Checks">
                      <Ghost shape={<GhostRows rows={4} trend />} />
                    </Sheet>
                  )}
                >
                  {(h) => <Checks health={h} />}
                </Healthy>
              </Section>
              <Section id="releases" n={5}>
                <ReleasesSection repository={name()} now={now()} />
              </Section>
              <Section id="admin" n={6}>
                <AdminSection
                  repository={name()}
                  now={now()}
                  live={status() === "live"}
                  onRead={setAdminRead}
                  sheet={(title, sum, body) => (
                    <Sheet n={6} title={title} sum={sum}>
                      {body}
                    </Sheet>
                  )}
                />
              </Section>
            </div>
          )}
        </Match>
        <Match when={true}>
          <Loader rows={4} label="Connecting" />
        </Match>
      </Switch>
    </Frame>
  );
}

/** The repository's name on the page colour, where its default branch stands, and the jumps. */
function Head(props: { repository: string; main: Listed | undefined; now: number; jumps: boolean }) {
  return (
    <header class="rp-head">
      <div class="rp-title">
        <h1 data-headline>
          <RepositoryName repository={props.repository} />
        </h1>
        <Show when={props.main}>
          {(main) => (
            <a class={`rp-main is-${branchStands(main())}`} href={main().path} data-main data-state={branchStands(main())}>
              <code>{main().work.branch}</code>
              <span class="rp-main-word">{branchStands(main()) === "local" ? "local run" : main().word}</span>
              <span class="rp-quiet">{ago(props.now - main().active)}</span>
            </a>
          )}
        </Show>
      </div>
      <Show when={props.jumps}>
        <Jumps sections={SECTIONS} />
      </Show>
    </header>
  );
}

/** What needs action, the most pressing first, each with the way to it; the line `calm` when
 * nothing does, and `part` below the steps when they may not be all. A step keeps its row, and so
 * the focus on it, while what it says changes; once the first change is settled, its row names the
 * next one. */
function Guide(props: { steps: Step[]; calm: string; part: string | undefined }) {
  const [kept, keep] = createStore<{ steps: Step[] }>({ steps: [] });
  createComputed(() => keep("steps", reconcile(props.steps, { key: "kind" })));
  return (
    <section class="rp-guide" aria-label="What needs action" data-guide>
      <Sheet title="What needs action">
        <Show when={kept.steps.length > 0} fallback={<p class="rp-note">{props.calm}</p>}>
          <ol class="rp-rows">
            <For each={kept.steps}>{(step) => <GuideRow step={step} />}</For>
          </ol>
          <Show when={props.part}>
            {(part) => (
              <p class="rp-note rp-part" data-part>
                {part()}
              </p>
            )}
          </Show>
        </Show>
      </Sheet>
    </section>
  );
}

function GuideRow(props: { step: Step }) {
  const step = () => props.step;
  const go = (e: MouseEvent) => {
    const s = step();
    if (!("section" in s)) return;
    e.preventDefault();
    jump(s.section);
  };
  const href = () => {
    const s = step();
    return "path" in s ? s.path : `#section-${s.section}`;
  };
  return (
    <li class="rp-row rp-step-row" data-step={step().kind}>
      <span class="rp-what">
        <b>{step().name}</b>
        <Show when={step().number}>{(n) => <span class="rp-mono"> #{n()}</span>}</Show>
        <Show when={step().detail}>{(detail) => <span class="rp-why">{detail()}</span>}</Show>
      </span>
      <LinkButton kind="outline" href={href()} onClick={go} seed={step().kind} aria-label={`${step().act}: ${step().name}`}>
        {step().act}
      </LinkButton>
    </li>
  );
}

/** One section of the page, the place a key jumps to; `wide` lets it hold two sheets side by
 * side. */
function Section(props: { id: SectionId; n: number; wide?: boolean; children: JSX.Element }) {
  return (
    <section class="rp-section" classList={{ "rp-two": !!props.wide }} id={`section-${props.id}`} data-section={props.id} tabindex="-1" aria-label={SECTIONS[props.n - 1]!.title}>
      {props.children}
    </section>
  );
}

/** A section drawn from the repository's health. Until there is a run to draw, it is its ghost;
 * the one cause (loading, could not load, no run yet) is said once, on the section that `says`
 * it, so the ghosts below never repeat it. */
function Healthy(props: {
  health: { (): Health | undefined; loading: boolean; error: unknown };
  retry: () => void;
  says?: boolean;
  ghost: (said: JSX.Element | undefined) => JSX.Element;
  children: (h: Health) => JSX.Element;
}) {
  const said = (fill: JSX.Element) => (props.says ? fill : undefined);
  return (
    <Switch>
      <Match when={props.health.loading}>
        {props.ghost(
          said(
            <Fill status icon={<Icon name="spinner" />}>
              Loading
            </Fill>,
          ),
        )}
      </Match>
      {/* A failed resource throws when read, so its error is asked first. */}
      <Match when={props.health.error}>
        {props.ghost(
          said(
            <Fill
              pen
              icon={<Icon name="alert" />}
              action={
                <Button kind="text" onClick={() => props.retry()} data-retry>
                  Try again
                </Button>
              }
            >
              The health could not be loaded.
            </Fill>,
          ),
        )}
      </Match>
      <Match when={!props.health()?.runs}>{props.ghost(said(<Fill icon={<Icon name="clock" />}>Fills after the first CI run.</Fill>))}</Match>
      <Match when={props.health()}>{(h) => props.children(h())}</Match>
    </Switch>
  );
}

/** A repository nothing has proven yet, as a fresh drawing sheet: the page it will be in
 * hidden lines, the command that starts it, and its title block. */
function Fresh(props: { repository: string; live: boolean }) {
  const LINE = "fearlezz setup init --ci host";
  const [copied, setCopied] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(LINE);
      setCopied(true);
      clearTimeout(timer);
      timer = setTimeout(() => setCopied(false), 2000);
    } catch {
      // Without the clipboard the line stays on the page to select.
    }
  };
  return (
    <div class="rp-fresh" data-fresh>
      <div class="rp-sheet rp-in">
        <Ghost shape={<GhostPage />} />
        <div class="rp-fresh-fill">
          <Fill
              icon={<Icon name="clock" />}
              action={
                <span class="rp-command">
                  <code>{LINE}</code>
                  <Button kind="outline" onClick={copy} aria-label="Copy the command" title="Copy the command" data-copy>
                    <Icon name={copied() ? "check" : "copy"} />
                  </Button>
                  <span class="visually-hidden" aria-live="polite">
                    {copied() ? "Copied" : ""}
                  </span>
                </span>
              }
            >
              Fills after the first CI run.
            </Fill>
        </div>
      </div>
      <TitleFooter
        cells={[
          { label: "repository", value: props.repository },
          { label: "proof", value: "not proven yet" },
          { label: "sections", value: "6" },
          { label: "live", value: props.live ? "yes" : "connecting", ok: props.live },
        ]}
      />
    </div>
  );
}

// 1. Open work.

function OpenWork(props: { works: Listed[]; now: number }) {
  return (
    <Sheet n={1} title="Open work" sum={openSummary(props.works)}>
      <Show when={props.works.length > 0} fallback={<Ghost shape={<GhostRows rows={3} />} fill={<Fill icon={<Icon name="branch" />}>A branch shows here once CI proves it.</Fill>} />}>
        <ol class="rp-rows" aria-label="Open work">
          <For each={props.works}>
            {(w) => (
              <li class="rp-row rp-work" data-work={w.work.branch} data-listed={w.path} data-state={openStands(w)}>
                <a class="rp-name" href={w.path}>
                  <b>{w.work.pull?.title || w.work.branch}</b>
                  <Show when={w.work.pull}>{(pull) => <span class="rp-mono"> #{pull().number}</span>}</Show>
                </a>
                <span class="rp-mono rp-detail">{w.waits.length ? w.waits.join(", ") : ago(props.now - w.active)}</span>
                <span class="rp-end">
                  <Show when={isLocal(w) && w.standing === "waits"}>
                    <span class="rp-local">
                      <LocalRun seed={`${w.path} local`} />
                    </span>
                  </Show>
                  <Show when={openStands(w) === "local"} fallback={<Standing listed={w} />}>
                    <LocalRun seed={w.path} />
                  </Show>
                  <Show when={w.ci_failed}>
                    <span class="rp-ci">
                      <FailedCi seed={`${w.path} ci`} />
                    </span>
                  </Show>
                  <Conflict listed={w} />
                </span>
              </li>
            )}
          </For>
        </ol>
      </Show>
    </Sheet>
  );
}

// 2. How a run spends its time.

/** A check that failed in at least one of every five runs is drawn in pen on its lane. */
const often = (c: { ran: number; failed: number }) => c.failed > 0 && c.failed * 5 >= c.ran;

/** How tall one row of a lane is, in pixels. */
const ROW = 36;

/** How a run spends its time, before a run timed any job: its lanes in hidden lines. */
function TimeGhost(props: { said: JSX.Element | undefined }) {
  return (
    <Sheet n={2} title="How a run spends its time">
      <Ghost shape={<GhostLanes />} fill={props.said} />
    </Sheet>
  );
}

function Time(props: { health: Health }) {
  const spend = () => props.health.time;
  // Each check's start and length are medians of their own, so one may end past its lane.
  const total = () => Math.max(1, spend().took, ...spend().lanes.flatMap((l) => [l.ends, ...l.checks.map((c) => c.from + c.seconds)]));
  const paced = () => pace(spend().lanes);
  const at = (t: number) => `${(Math.max(0, t) / total()) * 100}%`;
  const said = () => `${dur(spend().took)}${paced() ? `, ${paced()!.name} sets the pace` : ""}`;
  return (
    <Sheet n={2} title="How a run spends its time" sum={`median of ${spend().attempts} ${spend().attempts === 1 ? "workflow run" : "workflow runs"}`}>
      <Show when={spend().lanes.length > 0} fallback={<Ghost shape={<GhostLanes />} fill={<Fill icon={<Icon name="clock" />}>No CI job of these runs was timed.</Fill>} />}>
        <div class="rp-time">
          <ol class="rp-lanes" aria-label="One lane per CI job">
            <For each={spend().lanes}>
              {(lane) => {
                const rows = () => stacked(lane.checks);
                return (
                  <li class="rp-lane" classList={{ "is-pace": paced() === lane }} data-lane={lane.name}>
                    <span class="rp-lane-name">{lane.name}</span>
                    <div class="rp-track" style={{ height: `${Math.max(1, rows().length) * ROW}px` }}>
                      <Show when={lane.opens > total() * 0.01}>
                        <span class="rp-before" style={{ left: "0", width: at(lane.opens) }} title={lane.gate ? `waits ${dur(lane.opens)} for the legs` : `opens ${dur(lane.opens)} after the first job`} />
                      </Show>
                      <span class="rp-span" style={{ left: at(lane.opens), width: at(lane.ends - lane.opens) }} />
                      <Show
                        when={lane.gate}
                        fallback={
                          <For each={rows()}>{(row, i) => <For each={row}>{(c) => <Step check={c} row={i()} at={at} />}</For>}</For>
                        }
                      >
                        {/* The gate opens once every leg ended, then combines their proofs. */}
                        <Step check={{ check: "combine", from: lane.opens, seconds: lane.ends - lane.opens, ran: 0, failed: 0 }} row={0} at={at} />
                      </Show>
                    </div>
                  </li>
                );
              }}
            </For>
          </ol>
          <div class="rp-scale">
            <ScaleBar steps={steps(total())} seed="time" />
            <Measure>{said()}</Measure>
          </div>
        </div>
      </Show>
    </Sheet>
  );
}

/** A check's box in its lane: shaded in pen as far as it fails, its words when it has room. */
function Step(props: { check: LaneCheck; row: number; at: (t: number) => string }) {
  const c = () => props.check;
  const failed = () => (c().failed ? `, failed in ${c().failed} of ${c().ran}` : "");
  const draw = ({ w, h }: { w: number; h: number }, r: Rng) => {
    const pen = often(c());
    const strokes = [{ d: box(r, 0, 0, w, h, 2, 0.6), width: pen ? 1.8 : 1.3, color: pen ? "var(--pen)" : "var(--ink)" }];
    // Along its foot, so the shading never runs under its words.
    const foot = Math.min(7, h * 0.25);
    if (c().failed && c().ran) strokes.push({ d: hatch(r, 0, h - foot, Math.max(4, (w * c().failed) / c().ran), foot, 2.5).join(" "), width: 0.9, color: "var(--pen)" });
    return [{ strokes }];
  };
  return (
    <span
      class="rp-step"
      style={{ left: props.at(c().from), width: `max(6px, calc(${props.at(c().seconds)} - 3px))`, top: `${props.row * ROW + 3}px` }}
      title={`${c().check}: ${dur(c().seconds)}${failed()}`}
      data-check={c().check}
    >
      <Sketch pad={4} seed={c().check} draw={draw} />
      <span class="over">
        <b>{c().check}</b> {dur(c().seconds)}
      </span>
    </span>
  );
}

// 3. Health, with the checks and tests that change their answer by themselves.

/** Health and what is flaky before a run ended with its proof: both sheets, in hidden lines. */
function HealthGhost() {
  return (
    <>
      <Sheet n={3} title="Health">
        <Ghost shape={<GhostBars />} />
      </Sheet>
      <Sheet title="Flaky">
        <Ghost shape={<GhostRows rows={3} />} />
      </Sheet>
    </>
  );
}

function HealthBlock(props: { health: Health; now: number }) {
  const rate = () => passRate(props.health.history);
  const most = () => failsMost(props.health.checks);
  const flaky = () => props.health.flips.length + props.health.flaky.length;
  return (
    <>
      <Sheet n={3} title="Health" sum={`last ${props.health.history.length} ${props.health.history.length === 1 ? "run" : "runs"}`}>
        <dl class="rp-big">
          <div>
            <dt>runs passed</dt>
            <dd>{rate().percent}%</dd>
          </div>
          <div classList={{ "is-pen": flaky() > 0 }}>
            <dt>flaky</dt>
            <dd>{flaky()}</dd>
          </div>
          <div>
            <dt>fails most</dt>
            <dd class="rp-most">{most()?.id ?? "none"}</dd>
          </div>
        </dl>
        <FailBars runs={props.health.history} now={props.now} />
      </Sheet>
      <Sheet title="Flaky" sum="passed and failed with nothing changed">
        <Show when={flaky() > 0} fallback={<Ghost shape={<GhostRows rows={3} />} fill={<Fill icon={<Icon name="check" />}>No check or test changed its answer by itself.</Fill>} />}>
          <ol class="rp-rows" aria-label="Flaky checks and tests">
            <For each={props.health.flips}>
              {(f) => (
                <li class="rp-row rp-flaky" data-flip={f.check} title={`it passed and failed on exactly the same files, last failed ${ago(props.now - f.last)}`}>
                  <a class="rp-name" href={f.path}>
                    <b>{f.check}</b>
                  </a>
                  <span class="rp-mono rp-detail">
                    on {f.times} {f.times === 1 ? "version" : "versions"}
                  </span>
                  <span class="rp-end">
                    <Mark level="strong" seed={f.check}>
                      flips
                    </Mark>
                  </span>
                </li>
              )}
            </For>
            <For each={props.health.flaky}>
              {(t) => (
                <li class="rp-row rp-flaky" data-test={t.name} title={`${t.check}, last ${ago(props.now - t.last)}`}>
                  <span class="rp-name rp-test">{t.name}</span>
                  <span class="rp-mono rp-detail">
                    {t.times} of {props.health.history.length}
                  </span>
                  <span class="rp-end">
                    <Mark level="strong" seed={t.name}>
                      flaky
                    </Mark>
                  </span>
                </li>
              )}
            </For>
          </ol>
        </Show>
      </Sheet>
    </>
  );
}

/** Every run, oldest first: a small ink box when it passed, a pen bar as tall as how many checks
 * failed when it did. Each leads to its work's page. */
function FailBars(props: { runs: RunHealth[]; now: number }) {
  const oldest = () => [...props.runs].reverse();
  const most = () => Math.max(1, ...props.runs.map((r) => r.failed.length));
  const draw = ({ w, h }: { w: number; h: number }, r: Rng) => {
    const n = oldest().length;
    const col = w / Math.max(1, n);
    const bar = Math.max(3, Math.min(12, col * 0.6));
    const base = h - 1;
    const ink: string[] = [];
    const pen: string[] = [];
    const shade: string[] = [];
    oldest().forEach((run, i) => {
      const x = i * col + (col - bar) / 2;
      if (run.passed) ink.push(box(r, x, base - 7, bar, 7, 1, 0.5));
      else {
        const tall = 10 + ((h - 18) * run.failed.length) / most();
        pen.push(box(r, x, base - tall, bar, tall, 1, 0.5));
        shade.push(...hatch(r, x, base - tall, bar, tall, 3, false, 0.3));
      }
    });
    return [
      {
        strokes: [
          { d: ln(r, 0, base, w, base, 0.4), width: 1, color: "var(--soft)" },
          { d: ink.join(" "), width: 1.1, color: "var(--ink)" },
          { d: shade.join(" "), width: 0.9, color: "var(--pen)" },
          { d: pen.join(" "), width: 1.3, color: "var(--pen)" },
        ],
      },
    ];
  };
  const said = (run: RunHealth) => `${run.branch}, ${run.passed ? "passed" : `failed ${run.failed.join(", ")}`}, ${dur(run.took)}, ${ago(props.now - run.at)}`;
  return (
    <figure class="rp-fails">
      <figcaption>failed checks per run</figcaption>
      <div class="rp-bars">
        <Sketch pad={4} seed="fails" draw={draw} />
        <ol class="over" aria-label="Runs, oldest first">
          <For each={oldest()}>
            {(run) => (
              <li>
                <a href={run.path} aria-label={said(run)} title={said(run)} />
              </li>
            )}
          </For>
        </ol>
      </div>
      <div class="rp-axis" aria-hidden="true">
        <span>{props.runs.length} runs ago</span>
        <b>newest</b>
      </div>
    </figure>
  );
}

// 4. Checks with their time trends.

/** How many checks show before the rest fold behind a break line. */
const SHOWN = 6;

function Checks(props: { health: Health }) {
  const [open, setOpen] = createSignal(false);
  const all = () => props.health.checks;
  const shown = () => (open() ? all() : all().slice(0, SHOWN));
  const rest = () => all().slice(SHOWN);
  const restSaid = () => {
    const r = rest();
    const steady = r.every((c) => c.failed === 0);
    const under = Math.max(...r.map((c) => c.median));
    return `${r.length} more${steady ? `, none over ${dur(Math.max(1, Math.ceil(under)))}, all steady` : ""}`;
  };
  return (
    <Sheet n={4} title="Checks" sum={`${all().length} ${all().length === 1 ? "check" : "checks"}, time over ${props.health.runs} runs`}>
      <ol class="rp-rows" classList={{ "rp-jobless": all().every((c) => !c.platform) }} aria-label="Checks, slowest first">
        <For each={shown()}>{(c) => <CheckRow check={c} />}</For>
      </ol>
      <Show when={rest().length > 0 && !open()}>
        <button type="button" class="rp-fold" onClick={() => setOpen(true)} aria-expanded="false" data-fold>
          <BreakLine seed="checks">{restSaid()}</BreakLine>
        </button>
      </Show>
    </Sheet>
  );
}

function CheckRow(props: { check: CheckHealth }) {
  const c = () => props.check;
  const times = () => trend(c());
  const rising = () => {
    const t = times();
    return t.length >= 2 && t[t.length - 1]! > c().median * 1.25 && t[t.length - 1]! - c().median >= 5;
  };
  const draw = ({ w, h }: { w: number; h: number }, r: Rng) => {
    const t = times();
    if (t.length < 2) return [{ strokes: [{ d: ln(r, 0, h / 2, w, h / 2, 0.3), width: 1.2, color: "var(--soft)" }] }];
    const low = Math.min(...t);
    const range = Math.max(...t) - low || 1;
    const pts = t.map((v, i) => [(i / (t.length - 1)) * w, h - 2 - ((v - low) / range) * (h - 4)] as const);
    let d = `M${pts[0]![0].toFixed(1)} ${pts[0]![1].toFixed(1)}`;
    for (let i = 1; i < pts.length; i++) d += seg(r, pts[i - 1]![0], pts[i - 1]![1], pts[i]![0], pts[i]![1], 0.3);
    return [{ strokes: [{ d, width: 1.4, color: rising() ? "var(--pen)" : "var(--soft)" }] }];
  };
  return (
    <li class="rp-row rp-check" data-check={c().id}>
      <span class="rp-name">
        <b>{c().id}</b>
      </span>
      <span class="rp-mono rp-job">{c().platform ?? ""}</span>
      <span class="rp-spark" role="img" aria-label={rising() ? "slower lately" : "steady time"} title={`${dur(c().median)} typical, ${dur(c().newest)} newest, ${dur(c().slowest)} at most`}>
        <Sketch pad={3} seed={c().id} draw={draw} />
      </span>
      <span class="rp-mono rp-median">{dur(c().median)}</span>
      <span class="rp-end">
        <Mark level={c().failed > 0 ? "strong" : "quiet"} seed={c().id}>
          {c().failed > 0 ? `failed ${c().failed}x` : "steady"}
        </Mark>
      </span>
    </li>
  );
}
