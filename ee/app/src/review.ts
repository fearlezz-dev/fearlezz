// Review on the page: who looks at it and what they may do, where a picture stands, and what
// they can say (looks right, and an accept). Notes are in notes.ts.
// The host derives where review stands and words it for each role; the page shows that.

import type { PictureVerdict, Role, Run, Snapshot, Viewer } from "./proof";
import { type Shown, isFilm, picturesOf } from "./pictures";
import { post, refusal, send } from "./api";
import { notesOn } from "./notes";
import { hoping, verdictChange } from "./hopes";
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

/** Sends what a person says about run `run` (`verdicts`, `accept` or `merge`). The error the host
 * gave, if it refused. */
const say = async (run: string, what: "verdicts" | "accept" | "merge", body: object) =>
  refusal(await post(`/api/v2/runs/${encodeURIComponent(run)}/${what}`, body));

/** Says picture `p` of run `run` looks right, as `by`, shown at once with the picture's open
 * notes made on it resolved and the others on it letting go of it. The error the host gave,
 * if it refused. */
export function verdict(state: Snapshot, run: Run, p: Shown, by: string): Promise<string | undefined> {
  const ask = () => inTurn(run, p, () => post(`/api/v2/runs/${encodeURIComponent(run.id)}/verdicts`, { check: p.check, picture: p.picture.name }));
  const key = keyOf(run, p);
  if (!key) return ask().then(refusal);
  const open = notesOn(state, p.check, p.picture.name, run).map((n) => n.note);
  const given = { check: p.check, picture: p.picture.name, key, by, at: Date.now() / 1000, run: run.id, head: run.head };
  return hoping(verdictChange(given, open), ask);
}

/** What was last asked about each picture and has no answer yet. */
const asked = new Map<string, Promise<unknown>>();

/** Asks once what was asked before about the same picture is answered: a looks right taken back
 * right away must not reach the host before the looks right itself. */
function inTurn<T>(run: Run, p: Shown, ask: () => Promise<T>): Promise<T> {
  const id = `${run.id} ${p.key}`;
  const before = asked.get(id);
  const turn = before ? before.then(ask) : ask();
  asked.set(id, turn);
  void turn.then(() => asked.get(id) === turn && asked.delete(id));
  return turn;
}

/** Takes back every verdict on a picture as `by`, as the host does, shown at once: only their own on a
 * film that varies by itself. The error the host gave, if it refused. */
export function withdraw(run: Run, p: Shown, by: string): Promise<string | undefined> {
  const own = variesByItself(p);
  const of = { check: p.check, picture: p.picture.name };
  const ask = () => inTurn(run, p, () => send("DELETE", `/api/v2/runs/${encodeURIComponent(run.id)}/verdicts`, { ...of, ...(own && { own }) }));
  if (!keyOf(run, p)) return ask().then(refusal);
  return hoping({ kind: "withdrawn", ...of, ...(own && { by }) }, ask);
}

export const accept = (run: string) => say(run, "accept", {});

/** Asks GitHub, through the host, to merge the pull request at the head run `run` proved. */
export const merge = (run: string) => say(run, "merge", {});

/** Whether `value` is a viewer as the host answers it. */
export function isViewer(value: unknown): value is Viewer {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  if (v.login === null) return true;
  return typeof v.login === "string" && (v.role === "read" || v.role === "write" || v.role === "admin");
}

/** Who looks at the page of a work of `repository`, once the host says. */
export async function viewerOf(repository: string): Promise<Viewer> {
  try {
    const answer = await fetch(`/api/v2/viewer/${repository}`, { credentials: "same-origin" });
    const body: unknown = answer.ok ? await answer.json() : undefined;
    if (isViewer(body)) return body;
  } catch {
    // Without an answer the page offers only signing in.
  }
  return { login: null };
}

/** Where signing in starts, coming back to this page. */
export const signIn = () => `/login?next=${encodeURIComponent(location.pathname)}`;
