// Review on the page: who looks at it and what they may do, where a picture stands, and what
// they can say (looks right, and an accept). Notes are in notes.ts.
// The host derives where review stands and words it for each role; the page shows that.

import type { PictureVerdict, Role, Run, Saying, Snapshot, Viewer, Weakening, WorkChange } from "./proof";
import { type Shown, isFilm, picturesOf } from "./pictures";
import { post, refusal } from "./api";
import { notesOn, notesSeen } from "./notes";
import { hoping, saidRight } from "./hopes";
import { type Refusals, tell } from "./line";
import { short } from "./short";
import { variesByItself, withinBudget } from "./varies";

/** Who the page is shown to: a person as the host says (`Viewer`), or anyone through a share
 * link, which only views. */
export type Looker = Viewer | "shared";

/** The signed in person looking, if any. */
export const signedIn = (looker: Looker | undefined) => (typeof looker === "object" && looker.login !== null ? looker : undefined);

/** Whether to offer `looker` a way to sign in: someone signed out, not through a share link. */
export const maySignIn = (looker: Looker | undefined) => typeof looker === "object" && looker.login === null;

/** What `looker` may do on the repository: read, also for someone signed out or through a share link. */
export const roleOf = (looker: Looker | undefined): Role => signedIn(looker)?.role ?? "read";

/** Whether `looker` may give verdicts (write access) or accept weakenings (admin rights). */
export const canSay = (looker: Looker | undefined) => roleOf(looker) !== "read";
export const canAccept = (looker: Looker | undefined) => roleOf(looker) === "admin";

/** Who ran a local run, which is unproven and never reviewed; undefined for a CI run. */
export const localBy = (run: Run) => (run.source.kind === "local" ? run.source.login || "a developer" : undefined);

/** Whether a person looks at a picture: anything but the same, and never a flaky one. A film
 * that only changed its timing waits only past the timing budget, and one that varies by itself
 * is the agent's. The proof model's `Item::to_look_at` says the same. */
export const toLookAt = (p: Shown) => {
  const c = p.picture.comparison;
  const onTime = p.picture.change === "timing" && c != null && withinBudget(c);
  return p.picture.change !== "same" && !onTime && !p.picture.flaky && !variesByItself(p);
};

/** How far one looks right reaches among a screen's variants: the picture alone, every
 * variant of its viewport, every variant of its theme, or the whole screen. */
export const SCOPES = ["this", "viewport", "theme", "screen"] as const;
export type Scope = (typeof SCOPES)[number];

/** The pictures a looks right on `p` at `scope` says looks right, from its screen's `variants`:
 * those to look at that `scope` reaches, `p` first. A film shows what its still shows, so its
 * looks right reaches the still of its viewport and theme too. */
export function covered(p: Shown, variants: readonly Shown[], scope: Scope): Shown[] {
  const reaches = (q: Shown) => {
    switch (scope) {
      case "this":
        return isFilm(p.picture) && !isFilm(q.picture) && q.parts.viewport === p.parts.viewport && q.parts.theme === p.parts.theme;
      case "viewport":
        return q.parts.viewport === p.parts.viewport;
      case "theme":
        return q.parts.theme === p.parts.theme;
      case "screen":
        return true;
    }
  };
  return [p, ...variants.filter((q) => q.key !== p.key && toLookAt(q) && reaches(q))];
}

/** The run a work page opens on: the newest, or, when it is one leg of a CI run proved in legs,
 * the newest leg of that same run with pictures to look at, since only one leg has them. A
 * rerun is a run of its own, so it shows as it opens. */
export function opening(runs: Run[]): Run | undefined {
  const newest = runs[0];
  const legOf = (r: Run) =>
    r.source.kind === "ci" && newest?.source.kind === "ci" && r.head === newest.head && r.source.run_id === newest.source.run_id && r.source.run_attempt === newest.source.run_attempt;
  return runs.find((r) => legOf(r) && picturesOf(r).some(toLookAt)) ?? newest;
}

/** What a picture of a run shows, as a verdict follows it: its own file; none until the host
 * knows. */
export function keyOf(run: Run, p: Shown): string | undefined {
  return run.checks.find((c) => c.id === p.check)?.keys?.[p.picture.name];
}

/** Whether picture `p` of `run`, whose content is `key`, holds what was said about the picture
 * whose content was `then` in run `said` (of `state`), and why: it shows the same (the same
 * file, or one the run's CLI compared it with and found the same), or its check read the same
 * inputs on the same platform there, so nothing a change did made it differ. Undefined when
 * neither, or the run said on is not held. The host's review uses the same rule. */
function alike(state: Snapshot, run: Run, p: Shown, key: string, then: string, said: string): "shows" | "inputs" | undefined {
  const check = run.checks.find((c) => c.id === p.check);
  if (then === key || check?.since?.[p.picture.name]?.[then] === true) return "shows";
  const was = state.runs.find((r) => r.id === said)?.checks.find((c) => c.id === p.check);
  const now = check?.entry;
  const before = was?.entry;
  if (!now?.key || !before?.key) return undefined;
  return now.key === before.key && (now.platform ?? null) === (before.platform ?? null) ? "inputs" : undefined;
}

/** The verdicts of a list by the picture they are on. A press on a change of a hundred pictures
 * asks where each stands, a few times over, so the list is gone through once. A list is never
 * changed in place: what a person says makes a new one. */
const sorted = new WeakMap<readonly PictureVerdict[], Map<string, PictureVerdict[]>>();
function verdictsOn(state: Snapshot, p: Shown): readonly PictureVerdict[] {
  const all = state.verdicts;
  if (!all?.length) return [];
  let by = sorted.get(all);
  if (!by) {
    by = new Map();
    for (const v of all) {
      const key = `${v.check}/${v.picture}`;
      const on = by.get(key);
      if (on) on.push(v);
      else by.set(key, [v]);
    }
    sorted.set(all, by);
  }
  return by.get(p.key) ?? [];
}

/** Each verdict on a picture of a run that holds for it, given on this run or any other, with
 * why it holds, newest first. */
function holding(state: Snapshot, run: Run, p: Shown): [PictureVerdict, "shows" | "inputs"][] {
  const key = keyOf(run, p);
  if (!key) return [];
  return verdictsOn(state, p)
    .flatMap((v): [PictureVerdict, "shows" | "inputs"][] => {
      const why = alike(state, run, p, key, v.key, v.run);
      return why ? [[v, why]] : [];
    })
    .sort((a, b) => b[0].at - a[0].at);
}

/** The newest verdict on a picture of a run that holds for it, given on this run or any other. */
export function verdictOf(state: Snapshot, run: Run, p: Shown): PictureVerdict | undefined {
  return holding(state, run, p)[0]?.[0];
}

/** Whether a picture's verdict holds only because its check read the same inputs, while the
 * picture differs: the check gives other pictures for the same code. The host's review says the
 * same as `unstable`. */
export function unstableOf(state: Snapshot, run: Run, p: Shown): boolean {
  const held = holding(state, run, p);
  return held.length > 0 && held.every(([, why]) => why === "inputs");
}

/** Where a picture of a run stands: an open note on it says it needs change, which outweighs a
 * looks right verdict on its content; without either it waits for a look (`none`). The host's
 * review says the same of the newest head's pictures, but it reaches the page after the verdict
 * or note that moved it, so the page reads the verdicts and notes it already holds. */
export function standingOf(state: Snapshot, run: Run, p: Shown): "needs_change" | "looks_right" | "none" {
  if (notesOn(state, p.check, p.picture.name, run).length) return "needs_change";
  return verdictOf(state, run, p) ? "looks_right" : "none";
}

/** What a person said about what a picture showed before it changed: the newest looks right
 * on a picture that does not look like it (unless one does), and the ids of its open notes made
 * on a run whose picture does not look like it. The host's review says the same as
 * `changed_since`; the page reads what it holds, so a new verdict clears it at once. A note
 * whose run the page does not hold says nothing. */
export type Since = { verdict: PictureVerdict | undefined; notes: string[] };
export function changedSince(state: Snapshot, run: Run, p: Shown): Since | undefined {
  const key = keyOf(run, p);
  if (!key) return undefined;
  const verdict = verdictOf(state, run, p)
    ? undefined
    : [...verdictsOn(state, p)].sort((a, b) => b.at - a.at)[0];
  const then = (id: string) => {
    const made = state.runs.find((r) => r.id === id);
    return made && keyOf(made, p);
  };
  const notes = notesOn(state, p.check, p.picture.name, run)
    .filter((n) => {
      const was = then(n.note.run);
      return was !== undefined && !alike(state, run, p, key, was, n.note.run);
    })
    .map((n) => n.note.id);
  return verdict || notes.length ? { verdict, notes } : undefined;
}

/** Whether the page asks for another look at a picture that changed since a person said something
 * of it. A film that varies by itself asks for none, so only a note made before it changed does. */
export function lookAgain(state: Snapshot, run: Run, p: Shown): boolean {
  const since = changedSince(state, run, p);
  return !!since && (since.notes.length > 0 || !variesByItself(p));
}

/** Whether `looker` may take back a looks right on a picture: the one that holds on it, whoever gave
 * it, or, on a film that varies by itself, only their own, also one from before it changed: nobody
 * is asked about it, so nobody else would say it again. The host refuses the rest. */
export function mayTakeBack(state: Snapshot, run: Run, p: Shown, looker: Looker | undefined): boolean {
  if (!canSay(looker)) return false;
  if (!variesByItself(p)) return verdictOf(state, run, p) !== undefined;
  const login = signedIn(looker)?.login;
  return verdictsOn(state, p).some((v) => v.by === login);
}

/** Where a verdict came from, beside who gave it: an earlier push, or an earlier run. */
export function carried(verdict: PictureVerdict, run: Run): string {
  if (verdict.head !== run.head) return `carried over from an earlier push (${short(verdict.head)})`;
  if (verdict.run !== run.id) return "carried over from an earlier run";
  return "";
}

/** Sends what a person says about run `run` (`accept` or `merge`). The error the host
 * gave, if it refused. */
const say = async (run: string, what: "accept" | "merge", body: object) =>
  refusal(await post(`/api/v2/runs/${encodeURIComponent(run)}/${what}`, body));

/** A picture the host refused what was said of, and why. */
export type Refused = { shown: Shown; error: string };

/** Says pictures `list` of CI run `run` look right, as `by`, all shown at once with the open notes made
 * on them resolved and the others on them letting go of them. Those the host refused, which then
 * stand as they did: also one with a note, or words in one, that `state` does not show. With `rest`
 * they are everything that was left to look at, which the host takes only as long as nothing else
 * was said of them. */
export async function looksRight(state: Snapshot, run: Run, list: readonly Shown[], by: string, rest = false): Promise<Refused[]> {
  const at = Date.now() / 1000;
  const right = (ps: readonly Shown[]) =>
    saidRight(
      ps.flatMap((p) => {
        const key = keyOf(run, p);
        return key ? [{ check: p.check, picture: p.picture.name, key, by, at, run: run.id, head: run.head }] : [];
      }),
      rest ? [] : (state.notes ?? []).filter((n) => n.state === "open"),
    );
  // What it settles is what was there to read as it was pressed, however long it then waits.
  const seen = notesSeen(state, run);
  const said = list.map((p): Saying => {
    const key = keyOf(run, p);
    return { check: p.check, picture: p.picture.name, say: "looks_right", ...(key ? { key } : {}), ...(rest ? {} : { notes: seen(p) }) };
  });
  return told(list, right, () => tell(run.id, said, rest));
}

/** Takes back every verdict on pictures `list` of CI run `run` as `by`, as the host does, shown at
 * once: on a film that varies by itself only their own, on whatever it showed. Those the host refused. */
export function takeBack(state: Snapshot, run: Run, list: readonly Shown[], by: string): Promise<Refused[]> {
  // As it stands now: the host's own event may come before the answer that asks for these again.
  const own = new Map(
    list.filter(variesByItself).map((p) => [p.key, verdictsOn(state, p).flatMap((v) => (v.by === by ? [{ check: v.check, picture: v.picture, key: v.key, by }] : []))]),
  );
  return back(run, list, false, (ps) => ({
    kind: "said",
    withdrawn: ps.flatMap((p) => (own.has(p.key) ? [] : [{ check: p.check, picture: p.picture.name }])),
    undone: ps.flatMap((p) => own.get(p.key) ?? []),
  }));
}

/** Takes back only what `by` said themselves of pictures `list` as run `run` shows them: what saying it
 * of everything else gave. What another person said, of this or of what they showed before, stands. */
export function takeBackOwn(run: Run, list: readonly Shown[], by: string): Promise<Refused[]> {
  return back(run, list, true, (ps) => ({
    kind: "said",
    undone: ps.flatMap((p) => {
      const key = keyOf(run, p);
      return key ? [{ check: p.check, picture: p.picture.name, key, by }] : [];
    }),
  }));
}

/** Takes back everything `by` said themselves of pictures `list`, on whatever they showed, as Undo of what
 * they said last: none of it comes back later. What another person said stands, also when this page
 * has not heard of it. A host that does not know this refuses it, and nothing broader is asked. */
export function takeBackMine(run: Run, list: readonly Shown[], by: string): Promise<Refused[]> {
  const mine = (ps: readonly Shown[]): WorkChange => ({ kind: "said", mine: ps.map((p) => ({ check: p.check, picture: p.picture.name, by })) });
  const said = list.map((p): Saying => ({ check: p.check, picture: p.picture.name, say: "take_back", own: true, mine: true }));
  return told(list, mine, () => tell(run.id, said));
}

function back(run: Run, list: readonly Shown[], rest: boolean, change: (ps: readonly Shown[]) => WorkChange): Promise<Refused[]> {
  const said = list.map((p): Saying => ({ check: p.check, picture: p.picture.name, say: "take_back", ...(!rest && variesByItself(p) ? { own: true } : {}) }));
  return told(list, change, () => tell(run.id, said, rest));
}

/** Shows `change` of `list` at once and tells the host with `ask`; what it refused no longer shows. */
async function told(list: readonly Shown[], change: (ps: readonly Shown[]) => WorkChange, ask: () => Promise<Refusals>): Promise<Refused[]> {
  let refusals: Refusals = new Map();
  await hoping(
    change(list),
    async () => {
      refusals = await ask();
      const all = list.length > 0 && refusals.size === list.length;
      return all ? { ok: false, error: [...refusals.values()][0]! } : { ok: true, answer: undefined };
    },
    () => (refusals.size ? change(list.filter((_, k) => !refusals.has(k))) : undefined),
  );
  return [...refusals].map(([k, error]) => ({ shown: list[k]!, error }));
}

/** Why no accept is offered, when the review names no run for one. */
export const NO_ACCEPT = "No CI run can be accepted now: the newest one is not done or weakens nothing, GitHub does not say which is newest, or this review is from an older Fearlezz. Let CI end, then run /check all again in Admin on the repository's page, which can take a minute to show. Push again only when this stays, and let only one workflow prove a commit.";

/** What a page showed of a weaker proof: the commit and everything it weakens. */
export type Weakened = { head: string; weakened: Weakening[] };

/** Accepts what run `run` weakens, which is exactly what was `shown`: the host refuses when the
 * run weakens anything else. */
export const accept = (run: string, shown: Weakened) => say(run, "accept", shown);

/** Asks GitHub, through the host, to merge the pull request at the head run `run` proved. */
export const merge = (run: string) => say(run, "merge", {});

/** Whether `value` is a viewer as the host answers it. */
export function isViewer(value: unknown): value is Viewer {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  if (v.login === null) return true;
  return typeof v.login === "string" && (v.role === "read" || v.role === "write" || v.role === "admin");
}

/** How long the host has to say again who looks at a work, in milliseconds, so that one that hangs
 * keeps no question open. */
export const LOOK_MS = 10_000;

/** Who looks, as the host says now; undefined when it does not say, or not before `limit`. */
export async function askViewer(repository: string, limit?: AbortSignal): Promise<Viewer | undefined> {
  try {
    const answer = await fetch(`/api/v2/viewer/${repository}`, { credentials: "same-origin", ...(limit ? { signal: limit } : {}) });
    const body: unknown = answer.ok ? await answer.json() : undefined;
    return isViewer(body) ? body : undefined;
  } catch {
    return undefined;
  }
}

/** Who looks, for a page that opens: without an answer it offers only signing in. */
export const viewerOf = async (repository: string): Promise<Viewer> => (await askViewer(repository)) ?? { login: null };

/** Where signing in starts, coming back to this page. */
export const signIn = () => `/login?next=${encodeURIComponent(location.pathname)}`;
