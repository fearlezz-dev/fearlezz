// Recent: what happened to the person's efforts over the last 7 or 30 days, as a pencil metro.
// Each effort is a hand drawn line from its start to today, its parts branching off above or
// below and joining back once done; stations on the lines are shaded once reached, in ok for
// proof, merge and done, in pen for what needed the person, in ink for a start, and left open
// for at work now. A chalk box holds this week and a pen box now; a dashed line runs on ahead
// for an effort still open, and a done one fades from its own close date. j and k pick a
// station, which the card below says in words; Enter opens its effort. Live from the board's
// connection: Recent is read again when waits or the efforts change.

import { For, Match, Show, Switch, createEffect, createMemo, createResource, createSignal, onCleanup, onMount } from "solid-js";
import { type Rng, box, hatch, ln, seeded } from "./draw/pencil";
import { type Status, connect } from "./live";
import { BEND, KIND_WORDS, type Lane, type Metro, type Spot, counted, layout, toneOf } from "./metro";
import { short } from "./needs";
import { Button, LinkButton } from "./parts/Button";
import { Card } from "./parts/Card";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { DAYS, type Days, type RecentRead, readRecent, refetches } from "./recent";
import { Frame } from "./shell/Frame";
import { type Board, BoardFeed, type BoardMessage } from "./space";
import type { Recent } from "./track";
import "./recent.css";

/** Below this width the names sit above their lines, not in a column on their left. */
const COMPACT = 640;

/** The window a path asks for: `?days=30` for a month, a week otherwise. */
function daysOf(search: string): Days {
  return new URLSearchParams(search).get("days") === "30" ? 30 : 7;
}

export function RecentPage() {
  const [status, setStatus] = createSignal<Status["kind"]>("connecting");
  const [board, setBoard] = createSignal<Board>();
  const [days, setDays] = createSignal<Days>(daysOf(location.search));
  const [read, { refetch }] = createResource(days, readRecent);
  let feed: BoardFeed | undefined;
  const stop = connect(
    "/board",
    // One feed for every connection; a change to the waits or the efforts reads Recent again.
    () => {
      feed ??= new BoardFeed();
      const taking = feed;
      return {
        take: (message: BoardMessage) => {
          if (refetches(message)) void refetch();
          return taking.take(message);
        },
      };
    },
    (next: Status<Board>) => {
      setStatus(next.kind);
      if (next.kind === "live") setBoard(next.state);
    },
  );
  onCleanup(stop);
  // The last Recent read stays when a later read fails, so a passing failure never empties it.
  let good: Recent | undefined;
  const recent = () => {
    const r: RecentRead | undefined = read.latest;
    if (r?.kind === "recent") good = r.recent;
    return good?.days === days() ? good : undefined;
  };
  const failed = () => (read.latest?.kind === "failed" && !recent() ? read.latest.why : undefined);
  const choose = (next: Days) => {
    if (next === days()) return;
    setDays(next);
    history.replaceState(null, "", next === 7 ? "/recent" : `/recent?days=${next}`);
  };
  createEffect(() => {
    document.title = "Recent · Fearlezz";
  });
  return (
    <Frame
      page="recent"
      live={status() === "connecting" ? undefined : status() === "live"}
      asks={board()?.waits.length}
      keys={recent()?.lines.length ? [["j k", "pick a station"], ["Enter", "open its effort"], ["W M", "week or month"]] : [["W M", "week or month"]]}
      head={
        <header class="rc-head">
          <h1 data-headline>Recent</h1>
          <Measure>{recent() ? `what happened · ${counted(recent()!) === 1 ? "1 effort" : `${counted(recent()!)} efforts`}` : "what happened"}</Measure>
        </header>
      }
    >
      <div class="rc-page">
        <Period days={days()} onPick={choose} />
        <Switch>
          <Match when={failed()}>
            {(why) => (
              <Card level="normal" title="Recent could not be read">
                <p class="rc-note">{why()}</p>
              </Card>
            )}
          </Match>
          <Match when={!recent()}>
            <div class="rc-loading" aria-busy="true">
              <Loader rows={4} />
            </div>
          </Match>
          <Match when={recent()!.lines.length === 0}>
            <Empty recent={recent()!} />
          </Match>
          <Match when={recent()}>{(r) => <Lines recent={r()} />}</Match>
        </Switch>
        <p class="rc-foot">Older than 30 days, an effort's page keeps a change log for a year, an archive up to 3 years, and its core facts for good.</p>
      </div>
    </Frame>
  );
}

/** The period switch: 7 days and 30 days as band cells, the current one outlined. W and M pick. */
function Period(props: { days: Days; onPick: (days: Days) => void }) {
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented || typing()) return;
      if (e.key === "w") props.onPick(7);
      else if (e.key === "m") props.onPick(30);
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  return (
    <div class="rc-period" role="group" aria-label="Period">
      <For each={DAYS}>
        {(d) => (
          <Button kind={d === props.days ? "outline" : "text"} keyHint={d === 7 ? "W" : "M"} aria-pressed={d === props.days} data-days={d} onClick={() => props.onPick(d)}>
            {d} days
          </Button>
        )}
      </For>
    </div>
  );
}

/** Whether a person types in a field, so a letter is theirs, not a key of the page. */
function typing(): boolean {
  const at = document.activeElement;
  return !!at && (at.tagName === "INPUT" || at.tagName === "TEXTAREA" || (at as HTMLElement).isContentEditable);
}

/** The metro of `recent` and the card of the station picked. */
function Lines(props: { recent: Recent }) {
  let host!: HTMLDivElement;
  const [width, setWidth] = createSignal(0);
  onMount(() => {
    const measure = () => setWidth(host.clientWidth);
    const watch = new ResizeObserver(measure);
    watch.observe(host);
    measure();
    onCleanup(() => watch.disconnect());
  });
  const metro = createMemo(() => (width() > 0 ? layout(props.recent, { width: width(), compact: width() < COMPACT }) : undefined));
  // The station picked, by key; at first the newest.
  const [picked, setPicked] = createSignal<string>();
  const stations = () => metro()?.stations ?? [];
  const current = createMemo(() => {
    const all = stations();
    return all.find((s) => s.key === picked()) ?? [...all].sort((a, b) => b.at - a.at)[0];
  });
  const open = (s: Spot | undefined) => s && location.assign(`/-/efforts/${s.effort}`);
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey || e.defaultPrevented || typing()) return;
      const all = stations();
      const at = all.findIndex((s) => s.key === current()?.key);
      if (e.key === "j" || e.key === "k") {
        const next = all[Math.min(all.length - 1, Math.max(0, at + (e.key === "j" ? 1 : -1)))];
        if (next) setPicked(next.key);
        e.preventDefault();
      } else if (e.key === "Enter" && (e.target as HTMLElement | null)?.closest("a, button") == null) {
        open(current());
        e.preventDefault();
      }
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  const title = () => `Efforts over ${props.recent.days} days`;
  return (
    <>
      <Card level="normal" title={title()} count={<span class="rc-hint">j and k pick a station · Enter opens its effort</span>}>
        <div class="rc-metro" ref={host} data-metro>
          <Show when={metro()}>{(m) => <Drawing metro={m()} recent={props.recent} picked={current()?.key} onPick={setPicked} />}</Show>
        </div>
      </Card>
      <Show when={current()}>{(s) => <Picked station={s()} recent={props.recent} onOpen={() => open(s())} />}</Show>
    </>
  );
}

/** The metro itself: the boxes, the lines, their names, the stations and the day scale. */
function Drawing(props: { metro: Metro; recent: Recent; picked: string | undefined; onPick: (key: string) => void }) {
  const m = () => props.metro;
  const r = (seed: string): Rng => seeded(seed);
  const floor = () => m().height - 34;
  const weekBefore = () => m().left < 100 && m().week.x1 > 72;
  return (
    <div class="rc-drawing" style={{ height: `${m().height}px` }}>
      <svg class="rc-svg" width={m().width} height={m().height} viewBox={`0 0 ${m().width} ${m().height}`} aria-hidden="true">
        {/* This week in chalk, now in pen. */}
        <path class="rc-week" d={box(r("week"), m().week.x1, 8, m().week.x2 - m().week.x1, floor() - 12, 5, 1)} />
        {/* On a phone the week is narrow: its label goes before it, when there is room there. */}
        <text class="rc-box-label rc-week-label" x={weekBefore() ? m().week.x1 - 5 : m().week.x1 + 6} y={20} text-anchor={weekBefore() ? "end" : "start"}>
          this week
        </text>
        <path class="rc-now" d={box(r("now"), m().now.x1, 14, m().now.x2 - m().now.x1, floor() - 24, 4, 1)} />
        <text class="rc-box-label rc-now-label" x={m().now.x2 + 4} y={26}>
          now
        </text>
        <For each={m().lanes}>{(lane) => <LaneLine lane={lane} metro={m()} />}</For>
        <For each={m().stations}>{(s) => <StationMark spot={s} picked={s.key === props.picked} onPick={props.onPick} />}</For>
        {/* The day scale. */}
        <path class="rc-scale" d={ln(r("scale"), m().left, floor() + 8, m().right, floor() + 8, 0.6)} />
        <For each={m().ticks}>
          {(t) => (
            <>
              <path class="rc-scale" d={`M${t.x} ${floor() + 4} V${floor() + 12}`} />
              <text class="rc-tick" x={t.x} y={floor() + 26} text-anchor={t.label === "today" ? "end" : "middle"}>
                {t.label}
              </text>
            </>
          )}
        </For>
      </svg>
      <For each={m().lanes}>
        {(lane) => (
          <a
            class={["rc-name", lane.depth > 0 ? "is-part" : "", m().left < 100 ? "is-above" : ""].join(" ").trim()}
            href={`/-/efforts/${lane.effort}`}
            style={{ left: `${lane.name.x}px`, top: `${m().left < 100 ? lane.y - 21 : lane.y - 10}px`, "max-width": `${lane.name.width}px`, opacity: String(lane.opacity) }}
            data-lane={lane.effort}
            tabIndex={-1}
          >
            {lane.title}
          </a>
        )}
      </For>
    </div>
  );
}

/** A lane's hand drawn line: for a part, a branch off its effort's line where it began and a join
 * back where it was done; for one still open, a dashed line on ahead past now. */
function LaneLine(props: { lane: Lane; metro: Metro }) {
  const l = () => props.lane;
  const r = () => seeded(`lane ${l().effort}`);
  const bend = BEND;
  const d = () => {
    const rng = r();
    const lane = l();
    const branches = lane.parentY !== undefined && lane.began;
    const joins = lane.parentY !== undefined && lane.done;
    const x1 = branches ? lane.x1 + bend : lane.x1;
    const x2 = joins ? Math.max(x1 + 2, lane.x2 - bend) : lane.x2;
    const parts = [ln(rng, x1, lane.y, x2, lane.y, 0.9)];
    if (branches) parts.push(ln(rng, lane.x1, lane.parentY!, x1, lane.y, 0.6));
    if (joins) parts.push(ln(rng, x2, lane.y, lane.x2, lane.parentY!, 0.6));
    return parts.join(" ");
  };
  return (
    <g class={["rc-lane", l().depth > 0 ? "is-part" : ""].join(" ").trim()} opacity={l().opacity} data-line={l().effort}>
      <path class="rc-ink" d={d()} />
      <Show when={!l().done}>
        <path class="rc-ahead" d={ln(r(), props.metro.right + 4, l().y, props.metro.width - 6, l().y, 0.5)} />
      </Show>
    </g>
  );
}

/** A station: a small sketched square, shaded in its tone once reached; the one picked has a chalk
 * box around it. */
function StationMark(props: { spot: Spot; picked: boolean; onPick: (key: string) => void }) {
  const s = () => props.spot;
  const tone = () => toneOf(s().kind);
  const size = 10;
  const rng = () => seeded(`station ${s().key}`);
  const shading = () => (tone() === "open" ? [] : hatch(rng(), s().x - size / 2 + 1, s().y - size / 2 + 1, size - 2, size - 2, 2.4, false, 0.3));
  return (
    <g class={`rc-station is-${tone()}`} data-station={s().key} data-kind={s().kind} data-picked={props.picked ? "" : undefined} onClick={() => props.onPick(s().key)}>
      <rect class="rc-hit" x={s().x - 11} y={s().y - 11} width="22" height="22" />
      <rect class="rc-ground" x={s().x - size / 2} y={s().y - size / 2} width={size} height={size} />
      <For each={shading()}>{(d) => <path class="rc-shade" d={d} />}</For>
      <path class="rc-square" d={box(rng(), s().x - size / 2, s().y - size / 2, size, size, 2, 0.5)} />
      <Show when={props.picked}>
        <path class="rc-picked" d={box(rng(), s().x - 9, s().y - 9, 18, 18, 3, 0.8)} />
      </Show>
    </g>
  );
}

/** What the station picked says: its effort, what happened and when, its kind, and the way to
 * its effort. */
function Picked(props: { station: Spot; recent: Recent; onOpen: () => void }) {
  const s = () => props.station;
  const title = () => {
    const find = (lines: Recent["lines"]): string | undefined => {
      for (const l of lines) {
        if (l.effort === s().effort) return l.title;
        const deep = find(l.parts);
        if (deep) return deep;
      }
      return undefined;
    };
    return find(props.recent.lines) ?? "An effort";
  };
  const when = () => `${short(props.recent.now - s().at)} ago`;
  return (
    <Card level="normal" title="Picked station">
      <dl class="rc-picked-card" data-picked-card>
        <dt>Effort</dt>
        <dd data-picked-effort>{title()}</dd>
        <dt>What</dt>
        <dd data-picked-what>{s().kind === "working" ? "At work now" : `${KIND_WORDS[s().kind]}${s().words ? `: ${s().words}` : ""}, ${when()}`}</dd>
        <dt>Kind</dt>
        <dd>
          <Show when={s().kind === "needs_you"} fallback={<span class={`rc-kind is-${toneOf(s().kind)}`}>{KIND_WORDS[s().kind].toLowerCase()}</span>}>
            <Mark level="normal">{s().open ? "needs you" : "needed you"}</Mark>
          </Show>
        </dd>
      </dl>
      <div class="rc-open">
        <Button kind="filled" keyHint="Enter" onClick={() => props.onOpen()} data-open-effort>
          Open the effort
        </Button>
      </div>
    </Card>
  );
}

/** Nothing happened in the window: an empty scale with a dashed line, what fills it, and the way to
 * the board. */
function Empty(props: { recent: Recent }) {
  return (
    <div class="bp-hatched rc-empty" data-empty>
      <section class="rc-empty-sheet">
        <p class="rc-big">Nothing happened in the last {props.recent.days} days.</p>
        <p class="rc-soft">
          An effort shows here as a line once an agent names one or you make one on the board: from its start to when it was done, with a station for each pull request, passed
          proof, ask and merge.
        </p>
        <svg class="rc-empty-line" viewBox="0 0 400 24" preserveAspectRatio="none" aria-hidden="true">
          <path class="rc-ahead" d={ln(seeded("empty"), 6, 12, 394, 12, 0.6)} />
        </svg>
        <LinkButton kind="outline" href="/board">
          Open the board
        </LinkButton>
      </section>
    </div>
  );
}
