// What a person says reaches the host in the order they said it, one ask at a time. An ask costs a
// trip around the world and a write that derives the review again, so the presses made while one is
// under way leave together in the next: ten quick presses are two asks, not ten. The page shows
// each at once whatever the line does (hopes.ts).

import { OUTLIVES, bytesOf, post, underWay } from "./api";
import type { SaidAnswer, SaidAsk, Saying } from "./proof";

/** The most sayings of one ask and notes they name, well below what the host takes, so one still
 * fits what a browser sends for a page that is left. */
export const MOST = 250;

/** How much of an ask `s` takes, of `MOST`: itself, and each note it names. */
const weight = (s: Saying) => 1 + (s.notes?.length ?? 0);

/** Room, of what a browser sends for a page that is gone, for what each ask that waits says beside its
 * pictures or words: its own id and those it names. */
const BESIDE = 8 * 1024;

/** The most earlier asks one names, as the host takes them. */
const AFTER_MOST = 20;

/** One that waits for those before it: what it says of pictures, which leaving may still thin out
 * (`fold`), or the note it makes: the pictures it is `on` (`pictureOf`) and the `body` it sends. It
 * names in `after` the asks on its pictures it must come after though they may arrive later. */
type Waiting = { ask: (after: string[]) => Promise<void>; says?: Says; on?: readonly string[]; body?: object };
type Says = { id: string; run: string; said: Saying[]; rest: boolean; dropped: Set<number> };
const waiting: Waiting[] = [];
let busy = false;

/** The pictures of each ask that left and that the host may still take: under way, or without any
 * answer. */
const open = new Map<string, ReadonlySet<string>>();

/** A picture of a run, as the line tells them apart. */
export const pictureOf = (run: string, check: string, picture: string) => JSON.stringify([run, check, picture]);

const next = async () => {
  if (busy) return;
  const first = waiting.shift();
  if (!first) return;
  busy = true;
  await first.ask(after(first));
  busy = false;
  void next();
};

/** The pictures `of` says something of. */
const picturesOf = ({ says, on }: Waiting): readonly string[] =>
  on ?? says?.said.flatMap((s, k) => (says.dropped.has(k) ? [] : [pictureOf(says.run, s.check, s.picture)])) ?? [];

/** The picture `of` (`pictureOf`) on whichever run: what the host keeps of a picture is the work's. */
const onAnyRun = (of: string) => JSON.stringify((JSON.parse(of) as string[]).slice(1));

/** The asks still open on a picture of `of`, on any run. */
function after(of: Waiting): string[] {
  const pictures = picturesOf(of).map(onAnyRun);
  return [...open].flatMap(([id, on]) => (pictures.some((p) => on.has(p)) ? [id] : [])).slice(-AFTER_MOST);
}

/** Asks once everything said before it is answered, or sooner when the page is left. */
export const inLine = <T>(ask: (after: string[]) => Promise<T>, of: Pick<Waiting, "on" | "body"> = {}): Promise<T> => join(ask, of);

function join<T>(ask: (after: string[]) => Promise<T>, of: Omit<Waiting, "ask">): Promise<T> {
  // What is said after this one must not leave before it.
  filling = undefined;
  return new Promise<T>((done, fail) => {
    waiting.push({ ...of, ask: (after) => ask(after).then(done, fail) });
    // All that is said in one go is in the ask before it leaves.
    queueMicrotask(() => void next());
  });
}

/** An ask that has not left yet, which takes what else is said of its run. */
type Filling = { run: string; said: Saying[]; weight: number; answer: Promise<Refusals> };
let filling: Filling | undefined;

/** Why sayings were refused, by their place in the list. */
export type Refusals = Map<number, string>;

/** Tells the host what a person said of pictures of CI run `run`, in order, and which of it was
 * refused. With `rest`, it is everything that was left to look at, in an ask of its own. */
export async function tell(run: string, said: Saying[], rest = false): Promise<Refusals> {
  const parts: { from: number; at: number; length: number; answer: Promise<Refusals> }[] = [];
  for (let from = 0; from < said.length; ) {
    const fits = (ask: Filling) => !ask.said.length || ask.weight + weight(said[from]!) <= MOST;
    const ask = !rest && filling?.run === run && fits(filling) ? filling : begin(run, rest);
    // At least one, however many notes it names.
    let to = from;
    do ask.weight += weight(said[to++]!);
    while (to < said.length && ask.weight + weight(said[to]!) <= MOST);
    const part = said.slice(from, to);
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
  const send = async (after: string[]): Promise<Refusals> => {
    if (filling?.said === said) filling = undefined;
    const places = said.flatMap((_, k) => (dropped.has(k) ? [] : [k]));
    if (!places.length) return new Map();
    const left = places.map((k) => said[k]!);
    const ask: SaidAsk = { said: left, id, ...(rest ? { rest } : {}), ...(after.length ? { after } : {}) };
    open.set(id, new Set(left.map((s) => onAnyRun(pictureOf(run, s.check, s.picture)))));
    const answered = await post<SaidAnswer>(`/api/v2/runs/${encodeURIComponent(run)}/said`, ask);
    // Without an answer the host may still take it, so what is said later of these names it.
    if (answered.ok || !answered.unsure) open.delete(id);
    if (!answered.ok) return new Map(places.map((k) => [k, answered.error] as const));
    return new Map((answered.answer.refused ?? []).map((r) => [places[r.at]!, r.error] as const));
  };
  const ask: Filling = { run, said, weight: 0, answer: join(send, { says: { id, run, said, rest, dropped } }) };
  if (!rest) filling = ask;
  return ask;
}

/** Drops what still waits that something said later answers: requests sent at once may arrive in
 * any order, so of each picture only the last word is sent, and no looks right that a note said
 * after it would have to follow. Of its undos the one that takes back most is sent, whichever came
 * last. A note such a looks right would have settled stays open. A note
 * has no id a later ask could name, so one still on its way may arrive after it and stay open. */
function fold(): void {
  /** The word kept of a picture so far: how much it takes back, none when it is no undo, and what drops it. */
  const later = new Map<string, { back: number; drop: () => void }>();
  const noted = new Set<string>();
  for (const { says, on } of [...waiting].reverse()) {
    for (const picture of on ?? []) noted.add(picture);
    for (let k = (says?.said.length ?? 0) - 1; says && k >= 0; k--) {
      const { check, picture, say } = says.said[k]!;
      const of = pictureOf(says.run, check, picture);
      const drop = () => says.dropped.add(k);
      // One's own word on what it shows, all of one's own, everyone's.
      const back = say !== "take_back" ? 0 : says.rest ? 1 : says.said[k]!.mine ? 2 : 3;
      const kept = later.get(of);
      if (kept && kept.back > 0 && back > kept.back) {
        kept.drop();
        later.set(of, { back, drop });
        continue;
      }
      if (kept || (say === "looks_right" && noted.has(of))) drop();
      if (!kept) later.set(of, { back, drop });
    }
  }
}

/** The page is left: what still waits is sent now, all at once, without waiting for what is under
 * way. One on a picture that is part of that names it, so the host keeps the later word whichever
 * arrives first. */
export function leave(): void {
  fold();
  for (const w of waiting.splice(0)) void w.ask(after(w));
}

/** Whether more waits, or is under way, than a browser sends for a page that is left. */
export function tooMuchToLeave(): boolean {
  return waiting.reduce((sum, { says, body }) => sum + bytesOf(says?.said ?? body ?? {}), underWay()) > OUTLIVES - BESIDE;
}

if (typeof addEventListener === "function") {
  addEventListener("pagehide", leave);
  // The browser asks the person to stay the moment it takes to send it.
  addEventListener("beforeunload", (e) => tooMuchToLeave() && e.preventDefault());
}
