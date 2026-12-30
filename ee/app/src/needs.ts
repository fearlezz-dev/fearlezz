// What the overview knows, apart from the DOM: what waits for the person in one column per kind,
// the order the keys walk it in, what each says on its card and where it leads.

import type { AskKind, Home, Start, Waiting } from "./proof";

/** A kind of ask: its column's name, and what a person does with one, which its card says. */
type Kind = { name: string; does: string };

/** The kinds, in the order the overview shows their columns; keys 1 to 5 jump to the columns. */
const KINDS: Record<AskKind, Kind> = {
  merge: { name: "Merge", does: "Merge it" },
  look: { name: "Look", does: "Look at them" },
  accept: { name: "Accept", does: "Read what changed" },
  stuck: { name: "Stuck", does: "See where it hangs" },
  conflict: { name: "Conflict", does: "Open its page" },
};

/** One column: its kind and what waits in it, the longest waiting first. */
export type Column = { kind: AskKind; name: string; asks: Waiting[] };

/** The columns that hold an ask, in their fixed order. */
export function columns(asks: readonly Waiting[]): Column[] {
  return (Object.keys(KINDS) as AskKind[])
    .map((kind) => ({ kind, name: KINDS[kind].name, asks: asks.filter((a) => a.kind === kind).sort((a, b) => a.since - b.since) }))
    .filter((c) => c.asks.length > 0);
}

/** What names an ask while the page is open: a work asks each kind once. */
export const keyOf = (a: Waiting): string => `${a.kind} ${a.path}`;

/** A key that moves the current card: to a column by its number, or a step. */
export type Move = number | "up" | "down" | "left" | "right";

const MOVES: Record<string, Move> = {
  j: "down",
  ArrowDown: "down",
  k: "up",
  ArrowUp: "up",
  h: "left",
  ArrowLeft: "left",
  l: "right",
  ArrowRight: "right",
};

/** Which way `key` moves the current card, if it does. */
export const moveOf = (key: string): Move | undefined => (/^[1-5]$/.test(key) ? Number(key) : MOVES[key]);

/** The current card after `move` from the card `at`: up and down walk every column in turn, left
 * and right keep the row where the next column has one. A card that left stands at the first. */
export function moved(cols: readonly Column[], at: string | undefined, move: Move): string | undefined {
  const all = cols.flatMap((c) => c.asks.map(keyOf));
  const here = Math.max(0, all.indexOf(at ?? ""));
  const within = (n: number, length: number) => Math.min(length - 1, Math.max(0, n));
  if (move === "up" || move === "down") return all[within(here + (move === "down" ? 1 : -1), all.length)];
  if (typeof move === "number") {
    const first = cols[move - 1]?.asks[0];
    return first ? keyOf(first) : all[here];
  }
  const col = cols.findIndex((c) => c.asks.some((a) => keyOf(a) === all[here]));
  if (col < 0) return undefined;
  const row = cols[col]!.asks.findIndex((a) => keyOf(a) === all[here]);
  const to = cols[within(col + (move === "right" ? 1 : -1), cols.length)]!;
  return keyOf(to.asks[within(row, to.asks.length)]!);
}

/** The pull request of an ask on GitHub. */
export const pullOf = (a: Waiting): string => a.work.pull?.url ?? `https://github.com/${a.work.repository}/pull/${a.work.pull?.number}`;

/** Where a card leads and what it says it does: a look straight into the review of its pictures,
 * anything else to the work's page, where a person merges, accepts or checks again. */
export function leadsTo(a: Waiting): { href: string; does: string } {
  return { href: a.kind === "look" ? `${a.path}#review` : a.path, does: KINDS[a.kind].does };
}

/** What a card is called: its pull request's title, else its branch. */
export const titleOf = (a: Waiting): string => a.work.pull?.title || a.work.branch;

/** A short time in seconds, as the drawing writes durations: `20s`, `25m`, `2h`, `3d`. */
export function short(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86400) return `${Math.floor(s / 3600)}h`;
  return `${Math.floor(s / 86400)}d`;
}

/** Where a card says an ask comes from: the repository, the pull request, and how long it waits. */
export const from = (a: Waiting, now: number): string => [a.work.repository.split("/")[1], `pull ${a.work.pull?.number}`, short(now - a.since)].join(" · ");

const count = (n: number, one: string, many = `${one}s`): string => `${n} ${n === 1 ? one : many}`;

/** How many asks wait, beside the headline. */
export const asksLine = (n: number): string => count(n, "ask");

/** The measure under the headline: how long the oldest waits, and from how many pull requests in
 * how many repositories. */
export function measureLine(asks: readonly Waiting[], now: number): string {
  const oldest = Math.min(...asks.map((a) => a.since));
  const pulls = new Set(asks.map((a) => a.path)).size;
  const repositories = new Set(asks.map((a) => a.work.repository)).size;
  return `oldest waits ${short(now - oldest)} · ${count(pulls, "pull request")} in ${count(repositories, "repository", "repositories")}`;
}

/** How many of `works` CI proves now; a run on someone's own machine is none of its. */
export const proving = (works: Home["mine"]): number => works.filter((w) => w.standing === "running" && w.latest?.source.kind !== "local").length;

/** What the overview says when GitHub did not answer about `n` repositories. */
export const unsureLine = (n: number): string => `GitHub did not answer about ${count(n, "repository", "repositories")}, so more may wait there.`;

/** Why more may wait than `home` says: GitHub did not answer, or the host still finds the person's
 * repositories. None when all of it is known. */
export function gapLine(home: Pick<Home, "unsure" | "finding">): string | undefined {
  if (home.unsure > 0) return unsureLine(home.unsure);
  return home.finding ? "Fearlezz is still finding your repositories, so more may wait there." : undefined;
}

/** What goes on without the person, from their own open works: what CI proves, and what failed,
 * stopped or has open notes, which someone has to work on first. None of it asks them for
 * anything. */
export function quietLine(mine: Home["mine"]): string {
  const running = proving(mine);
  const failed = mine.filter((w) => w.standing === "failed" || w.standing === "cancelled").length;
  const said = [
    running ? `CI proves ${count(running, "change")} of yours.` : "",
    failed ? `${count(failed, "change")} of yours ${failed === 1 ? "needs" : "need"} more work first.` : "",
  ];
  return said.filter(Boolean).join(" ") || "Nothing of yours is being proven.";
}

/** What the pages say with no ask left: that nothing needs the person only when no workflow waits
 * for them to start it on GitHub either, and none may that the host could not read. */
export function quietHead({ starts, starts_unread }: Pick<Home, "starts" | "starts_unread">): string {
  if (starts.length) return "Only workflows to start";
  return starts_unread.length ? "Workflows may wait to start" : "Nothing needs you";
}

/** Where workflows may wait that the host could not read, beside those it knows. None when it knows
 * all of them. */
export function startsUnreadLine({ starts, starts_unread: unread }: Pick<Home, "starts" | "starts_unread">): string | undefined {
  if (!unread.length) return undefined;
  const where = unread.length === 1 ? unread[0]! : `${unread.length} repositories`;
  return `${starts.length ? "More" : "Some"} may wait in ${where}. Fearlezz keeps checking.`;
}

/** How many pull requests with workflows to start the overview's line names before the rest. */
const NAMED = 5;

/** The ones the line names, `all` of them once a person opened it, and how many `more` there are
 * than it names before that. */
export const startsShown = (starts: readonly Start[], all: boolean): { shown: readonly Start[]; more: number } => ({
  shown: all ? starts : starts.slice(0, NAMED),
  more: Math.max(0, starts.length - NAMED),
});

/** The page's title, with how many asks wait, so a tab in the background says it too. */
export const tabTitle = (n: number): string => (n ? `(${n}) Needs you · Fearlezz` : "Needs you · Fearlezz");
