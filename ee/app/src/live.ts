// What a page knows of its work: the snapshot the live connection sends first, with each
// later event applied in turn. Events the snapshot already holds (by sequence number) are
// dropped, so a page opened while a run goes misses nothing and counts nothing twice.

import type { Change, Check, Live, Look, Ran, Run, RunCheck, Said, Snapshot, WorkChange } from "./proof";

/** A check as a person reads it: not started yet, running, or how it came out. */
export type CheckState = "planned" | "running" | Ran;

export function stateOf(check: RunCheck): CheckState {
  if (check.entry) return check.entry.outcome;
  if (check.started != null) return "running";
  return "planned";
}

/** How a named test of a check came out: it failed, it passed only on a rerun (which fails
 * the check), or it passed only on a rerun the check lists as flaky. */
export type TestState = "failed" | "flaky" | "listed";

/** The tests a check names, failed ones first: at most `shown` of them, and how many more
 * failed. A plain pass is not named. */
export function namedTests(check: Check | null | undefined, shown = 10): { tests: { name: string; state: TestState }[]; more: number } {
  const cases = check?.cases ?? [];
  const failed = cases.filter((c) => c.failed);
  const state = (c: (typeof cases)[number]): TestState => (c.failed ? (c.flaky ? "flaky" : "failed") : "listed");
  const tests = [...failed.slice(0, shown), ...cases.filter((c) => c.flaky && !c.failed)].map((c) => ({
    name: c.name,
    state: state(c),
  }));
  return { tests, more: Math.max(0, failed.length - shown) };
}

/** The snapshot with the event `seq` of run `run` applied, or the same snapshot when it holds
 * that event already. */
export function apply(state: Snapshot, seq: number, run: string, change: Change): Snapshot {
  if (seq <= state.seq) return state;
  const next = { ...state, seq };
  if (change.kind === "opened") {
    const others = state.runs.filter((r) => r.id !== change.run.id);
    return { ...next, work: change.work, runs: [change.run, ...others] };
  }
  return {
    ...next,
    runs: state.runs.map((r) => (r.id === run ? changeRun(r, change) : r)),
  };
}

/** The snapshot with the work's event `seq` applied, or the same snapshot when it holds it. */
export function applyWork(state: Snapshot, seq: number, change: WorkChange): Snapshot {
  if (seq <= state.seq) return state;
  const next = { ...state, seq };
  switch (change.kind) {
    case "verdict":
      return withSaid(next, { ...change, verdicts: [change.verdict] });
    case "said":
      return withSaid(next, change);
    case "early": {
      // One given by looking at this picture leans on the yes this one replaces, as at the host.
      const e = change.early;
      return { ...next, early: [...(state.early ?? []).filter((o) => o.check !== e.check || (o.picture !== e.picture && o.looked !== e.picture)), e] };
    }
    case "withdrawn":
      return withSaid(next, { withdrawn: [change] });
    case "note": {
      const n = change.note;
      const others = (state.notes ?? []).filter((o) => o.id !== n.id);
      if (n.state !== "open") return { ...next, notes: others };
      // A note takes back the looks right on each picture it is on, an early one too, as the host did.
      const stays = (o: { check: string; picture: string }) => o.check !== n.check || (o.picture !== n.picture && !(n.also ?? []).includes(o.picture));
      return { ...next, notes: [...others, n], verdicts: (state.verdicts ?? []).filter(stays), early: (state.early ?? []).filter((o) => stays(o) && (!o.looked || stays({ check: o.check, picture: o.looked }))) };
    }
    case "resolved": {
      const gone = new Set(change.notes.map((n) => n.id));
      return { ...next, notes: (state.notes ?? []).filter((n) => !gone.has(n.id)) };
    }
    case "edited": {
      const now = new Map(change.notes.map((n) => [n.id, n]));
      return { ...next, notes: (state.notes ?? []).map((n) => now.get(n.id) ?? n) };
    }
    case "review":
      return { ...next, review: change.review ?? null, what_for: change.what_for ?? null };
    case "waiting":
      return { ...next, waiting: change.waiting };
    case "closed":
      return { ...next, work: { ...state.work, closed: change.closed } };
    default:
      // One a newer host says and this page does not know. The page stays as it is.
      change satisfies never;
      return next;
  }
}

/** The work after what a person said of its pictures: first every looks right on those taken back
 * goes, or only the one or all a person took back of their own, then the new verdicts are kept, each in place of one on the same content. */
function withSaid(state: Snapshot, said: Said): Snapshot {
  const of = (o: { check: string; picture: string }) => `${o.check}/${o.picture}`;
  const back = new Set((said.withdrawn ?? []).map(of));
  const undone = new Set((said.undone ?? []).map((v) => `${of(v)} ${v.key} ${v.by}`));
  // All of a person's own on a picture, with their early yeses on it or that lean on it.
  const mine = new Set((said.mine ?? []).map((m) => `${of(m)} ${m.by}`));
  const theirs = (o: { check: string; picture: string; by: string }) => mine.has(`${of(o)} ${o.by}`);
  const given = new Set((said.verdicts ?? []).map((v) => `${of(v)} ${v.key}`));
  // Looks right resolved the notes made on its picture, and the others on it let go of it.
  const resolved = new Set((said.resolved ?? []).map((n) => n.id));
  const narrowed = new Map((said.narrowed ?? []).map((n) => [n.id, n]));
  return {
    ...state,
    verdicts: [...(state.verdicts ?? []).filter((o) => !back.has(of(o)) && !given.has(`${of(o)} ${o.key}`) && !undone.has(`${of(o)} ${o.key} ${o.by}`) && !theirs(o)), ...(said.verdicts ?? [])],
    ...(back.size || mine.size
      ? {
          early: (state.early ?? []).filter((o) => {
            const on = [o, ...(o.looked ? [{ ...o, picture: o.looked }] : [])];
            return !on.some((p) => back.has(of(p)) || theirs(p));
          }),
        }
      : {}),
    ...(resolved.size || narrowed.size
      ? { notes: (state.notes ?? []).filter((n) => !resolved.has(n.id)).map((n) => narrowed.get(n.id) ?? n) }
      : {}),
  };
}

function changeRun(run: Run, change: Change): Run {
  switch (change.kind) {
    case "opened":
      return change.run;
    case "started":
      return { ...run, checks: upsert(run.checks, change.check, { started: change.at }) };
    case "finished": {
      const checks = withEntry(run.checks, change.check);
      const looked = change.look ? withLook(checks, change.look, change.keys ?? {}) : checks;
      return { ...run, checks: change.since ? upsert(looked, change.check.id, { since: change.since }) : looked };
    }
    case "done": {
      const keys = change.keys ?? {};
      return {
        ...run,
        state: "done",
        unshown: change.unshown ?? [],
        checks: change.looks.reduce(
          (checks, look) => withLook(checks, look, keys[look.check] ?? {}),
          change.checks.reduce(withEntry, run.checks),
        ),
      };
    }
    case "cancelled":
      return { ...run, state: "cancelled" };
  }
}

function withEntry(checks: RunCheck[], entry: Check): RunCheck[] {
  return upsert(checks, entry.id, { entry });
}

function withLook(checks: RunCheck[], look: Look, keys: Record<string, string>): RunCheck[] {
  return upsert(checks, look.check, { look, keys });
}

/** The checks with `id` changed by `fields`, or added at the end when the run did not plan it. */
function upsert(checks: RunCheck[], id: string, fields: Partial<RunCheck>): RunCheck[] {
  if (!checks.some((c) => c.id === id)) return [...checks, { id, ...fields }];
  return checks.map((c) => (c.id === id ? { ...c, ...fields } : c));
}

/** What a page's connection hands on: what it shows as of now (a work, or a repository's
 * listing), or that it is not connected. */
export type Status<S = Snapshot> = { kind: "connecting" } | { kind: "live"; state: S } | { kind: "gone"; why: string };

/** Takes the messages of one live connection in order, keeping events that arrive before
 * the snapshot (the room takes a socket before it reads the snapshot) until it comes. */
export class Feed {
  private state: Snapshot | undefined;
  private early: Exclude<Live, { kind: "snapshot" }>[] = [];

  /** The work after `message`, once the snapshot came. */
  take(message: Live): Snapshot | undefined {
    if (message.kind === "snapshot") {
      const { kind: _, ...snapshot } = message;
      this.state = this.early.reduce(step, snapshot as Snapshot);
      this.early = [];
    } else if (this.state) {
      this.state = step(this.state, message);
    } else {
      this.early.push(message);
    }
    return this.state;
  }
}

function step(state: Snapshot, message: Exclude<Live, { kind: "snapshot" }>): Snapshot {
  return message.kind === "event"
    ? apply(state, message.seq, message.run, message.change)
    : applyWork(state, message.seq, message.change);
}

/** How long a work page gathers events that follow each other before it is drawn again, in
 * milliseconds: one press may answer with an event per picture, a hundred of them at once. */
export const GATHER_MS = 50;

/** Keeps a live connection to the page at `path` (the page's own path) open, taking its
 * messages with a fresh `feed` for each connection and handing on each state, and opens a
 * fresh one, with a fresh snapshot, when it drops. A close with 1008 says the page is gone
 * for good: a work that is not here, or a share link that was revoked. With `gather`, states that
 * follow each other within so many milliseconds are handed on as the last of them, so only for a
 * feed nothing but its connection changes. It names the kinds of event that came after the first
 * (`knows`): the host closes a page that does not know one instead of sending it, and the page then
 * opens again with a fresh snapshot. */
export function connect<M, S>(
  path: string,
  feed: () => { take(message: M): S | undefined },
  on: (status: Status<S>) => void,
  gather = 0,
): () => void {
  let socket: WebSocket | undefined;
  let stopped = false;
  let wait = 500;
  let gathering: ReturnType<typeof setTimeout> | undefined;
  const open = () => {
    if (stopped) return;
    const scheme = location.protocol === "https:" ? "wss:" : "ws:";
    const taking = feed();
    let latest: S | undefined;
    const show = () => {
      gathering = undefined;
      if (latest !== undefined) on({ kind: "live", state: latest });
    };
    socket = new WebSocket(`${scheme}//${location.host}/live${path}?knows=said`);
    socket.onmessage = (event) => {
      const state = taking.take(JSON.parse(String(event.data)) as M);
      if (!state) return;
      wait = 500;
      const first = latest === undefined;
      latest = state;
      // The snapshot shows at once.
      if (first || !gather) show();
      else gathering ??= setTimeout(show, gather);
    };
    socket.onclose = (event) => {
      if (stopped) return;
      // What came before it dropped still shows.
      if (gathering !== undefined) {
        clearTimeout(gathering);
        show();
      }
      if (event.code === 1008) {
        on({ kind: "gone", why: event.reason || "This work is not here." });
        return;
      }
      on({ kind: "connecting" });
      setTimeout(open, wait);
      wait = Math.min(wait * 2, 10_000);
    };
  };
  open();
  return () => {
    stopped = true;
    clearTimeout(gathering);
    socket?.close();
  };
}
