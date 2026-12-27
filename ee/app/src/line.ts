// What a person says reaches the host in the order they said it, one ask at a time. An ask costs a
// trip around the world and a write that derives the review again, so the presses made while one is
// under way leave together in the next: ten quick presses are two asks, not ten. The page shows
// each at once whatever the line does (hopes.ts).

import { outliving, post } from "./api";
import type { SaidAnswer, SaidAsk, Saying } from "./proof";

/** The most sayings of one ask, well below what the host takes, so one still fits what a browser
 * sends for a page that is left. */
export const MOST = 250;

/** What a browser sends in all for a page that is left is 64 KiB; below it with room for the notes
 * that wait. */
const OUTLIVES = 56 * 1024;

/** One that waits for those before it: what it says of pictures, which leaving may still thin out
 * (`fold`), or the pictures the note it makes is on. `after` names the ask under way it must come
 * after, when it no longer waits for it. */
type Waiting = { ask: (after?: string) => Promise<void>; says?: Says; noted?: readonly string[] | undefined };
type Says = { id: string; run: string; said: Saying[]; dropped: Set<number> };
const waiting: Waiting[] = [];
/** The one under way. */
let current: Waiting | undefined;

/** A picture of a run, as the line tells them apart. */
export const pictureOf = (run: string, check: string, picture: string) => JSON.stringify([run, check, picture]);

const next = async () => {
  if (current) return;
  const first = waiting.shift();
  if (!first) return;
  current = first;
  await first.ask();
  current = undefined;
  void next();
};

/** Asks once everything said before it is answered, or sooner when the page is left: with `after`
 * then the ask under way it must come after. `noted` are the pictures (`pictureOf`) a note it
 * makes is on. */
export const inLine = <T>(ask: (after?: string) => Promise<T>, noted?: readonly string[]): Promise<T> => join(ask, { noted });

function join<T>(ask: (after?: string) => Promise<T>, of: Omit<Waiting, "ask">): Promise<T> {
  // What is said after this one must not leave before it.
  filling = undefined;
  return new Promise<T>((done, fail) => {
    waiting.push({ ...of, ask: (after) => ask(after).then(done, fail) });
    // All that is said in one go is in the ask before it leaves.
    queueMicrotask(() => void next());
  });
}

/** An ask that has not left yet, which takes what else is said of its run. */
type Filling = { run: string; said: Saying[]; answer: Promise<Refusals> };
let filling: Filling | undefined;

/** Why sayings were refused, by their place in the list. */
export type Refusals = Map<number, string>;

/** Tells the host what a person said of pictures of CI run `run`, in order, and which of it was
 * refused. With `rest`, it is everything that was left to look at, in an ask of its own. */
export async function tell(run: string, said: Saying[], rest = false): Promise<Refusals> {
  const parts: { from: number; at: number; length: number; answer: Promise<Refusals> }[] = [];
  for (let from = 0; from < said.length; ) {
    const ask = !rest && filling?.run === run && filling.said.length < MOST ? filling : begin(run, rest);
    const part = said.slice(from, from + MOST - ask.said.length);
    parts.push({ from, at: ask.said.length, length: part.length, answer: ask.answer });
    ask.said.push(...part);
    from += part.length;
  }
  const refused: Refusals = new Map();
  for (const part of parts) {
    for (const [at, error] of await part.answer) {
      const k = at - part.at;
      if (k >= 0 && k < part.length) refused.set(part.from + k, error);
    }
  }
  return refused;
}

/** A new ask at the end of the line. */
function begin(run: string, rest: boolean): Filling {
  const said: Saying[] = [];
  const dropped = new Set<number>();
  const id = crypto.randomUUID();
  const send = async (after?: string): Promise<Refusals> => {
    if (filling?.said === said) filling = undefined;
    const places = said.flatMap((_, k) => (dropped.has(k) ? [] : [k]));
    if (!places.length) return new Map();
    const left = places.map((k) => said[k]!);
    const ask: SaidAsk = { said: left, id, ...(rest ? { rest } : {}), ...(after ? { after } : {}) };
    const answered = await post<SaidAnswer>(`/api/v2/runs/${encodeURIComponent(run)}/said`, ask);
    if (!answered.ok) return new Map(places.map((k) => [k, answered.error] as const));
    return new Map((answered.answer.refused ?? []).map((r) => [places[r.at]!, r.error] as const));
  };
  const ask = { run, said, answer: join(send, { says: { id, run, said, dropped } }) };
  if (!rest) filling = ask;
  return ask;
}

/** Drops what still waits that something said later answers: requests sent at once may arrive in
 * any order, so of each picture only the last word is sent, and no looks right that a note said
 * after it would have to follow. */
function fold(): void {
  const later = new Set<string>();
  const noted = new Set<string>();
  for (const { says, noted: on } of [...waiting].reverse()) {
    for (const picture of on ?? []) noted.add(picture);
    for (let k = (says?.said.length ?? 0) - 1; says && k >= 0; k--) {
      const { check, picture, say } = says.said[k]!;
      const of = pictureOf(says.run, check, picture);
      if (later.has(of) || (say === "looks_right" && noted.has(of))) says.dropped.add(k);
      later.add(of);
    }
  }
}

/** The pictures `of` says something of. */
const saidOn = ({ says, noted }: Waiting): readonly string[] =>
  noted ?? says?.said.flatMap((s, k) => (says.dropped.has(k) ? [] : [pictureOf(says.run, s.check, s.picture)])) ?? [];

/** The page is left: what still waits is sent now, all at once, without waiting for what is under
 * way. One on a picture that is part of that names it, so the host keeps the later word whichever
 * arrives first. */
export function leave(): void {
  fold();
  const under = current?.says;
  const on = new Set(current && under ? saidOn(current) : []);
  outliving(() => {
    for (const w of waiting.splice(0)) void w.ask(saidOn(w).some((p) => on.has(p)) ? under?.id : undefined);
  });
}

/** Whether more waits than a browser sends for a page that is left. */
export function tooMuchToLeave(): boolean {
  const bytes = waiting.reduce((sum, { says }) => sum + (says ? new Blob([JSON.stringify(says.said)]).size : 0), 0);
  return bytes > OUTLIVES;
}

if (typeof addEventListener === "function") {
  addEventListener("pagehide", leave);
  // The browser asks the person to stay the moment it takes to send it.
  addEventListener("beforeunload", (e) => tooMuchToLeave() && e.preventDefault());
}
