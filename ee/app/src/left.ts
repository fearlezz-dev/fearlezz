// Everything that is left to look at in a review, for saying it all looks right in one go. A person
// gives that yes without opening each picture, so it is of exactly what was left when they were
// shown the count: nothing that comes later joins it, and what changed meanwhile falls out. It
// never settles a note, so a picture with one, sent or still being written, is not among them.

import { type Shown, isFilm, isText } from "./pictures";
import type { Run, Snapshot } from "./proof";
import { keyOf, standingOf, toLookAt } from "./review";
import { variesByItself } from "./varies";

/** A picture left to look at, and what it shows. */
export type Kept = { shown: Shown; key: string };

/** What is left to look at in a run, and how many that wait are not among it: with an open note,
 * with words not sent yet, or with files the host does not hold yet. `varying`: how many films that
 * vary by themselves, so wait for no look, have an open note, which holds the review all the same. */
export type Left = { list: Kept[]; noted: number; unsent: number; missing: number; varying: number };

/** What is left to look at of `pictures` of run `run`, `unsent` saying which have words not sent. */
export function leftOf(state: Snapshot, run: Run, pictures: readonly Shown[], unsent: (key: string) => boolean): Left {
  const left: Left = { list: [], noted: 0, unsent: 0, missing: 0, varying: 0 };
  for (const shown of pictures) {
    const standing = standingOf(state, run, shown);
    if (!toLookAt(shown)) {
      if (standing === "needs_change" && variesByItself(shown)) left.varying += 1;
      continue;
    }
    const key = keyOf(run, shown);
    if (standing === "looks_right") continue;
    if (standing === "needs_change") left.noted += 1;
    else if (unsent(shown.key)) left.unsent += 1;
    else if (!key) left.missing += 1;
    else left.list.push({ shown, key });
  }
  return left;
}

/** What a selection `kept` made earlier still holds now that `left` is left: those that show the
 * same and still wait, how many fell out, and how many came since, which are not in it. */
export function stillLeft(kept: readonly Kept[], left: Left): { list: Shown[]; out: number; more: number } {
  const now = new Map(left.list.map((k) => [k.shown.key, k]));
  const list = kept.flatMap((k) => {
    const is = now.get(k.shown.key);
    return is?.key === k.key ? [is.shown] : [];
  });
  return { list, out: kept.length - list.length, more: left.list.length - list.length };
}

/** What saying it of all that is left leaves alone, and why, a line for each reason. */
export function outOf(left: Left): string[] {
  const lines = (
    [
      [left.noted, "with an open note"],
      [left.unsent, "with a note you have not sent"],
      [left.missing, "still arriving"],
    ] as const
  )
    .filter(([n]) => n > 0)
    .map(([n, why]) => `${n} ${why}: left as ${n === 1 ? "it is" : "they are"}`);
  if (left.varying === 1) lines.push("1 film that varies by itself has an open note: the review waits until it is resolved");
  else if (left.varying) lines.push(`${left.varying} films that vary by themselves have open notes: the review waits until they are resolved`);
  return lines;
}

/** How many `list` are, in words: `48 pictures and 3 films`. */
export function countOf(list: readonly Shown[]): string {
  const films = list.filter((p) => isFilm(p.picture)).length;
  const texts = list.filter((p) => isText(p.picture)).length;
  const words = (
    [
      [list.length - films - texts, "picture"],
      [films, "film"],
      [texts, "text"],
    ] as const
  )
    .filter(([n]) => n > 0)
    .map(([n, one]) => `${n} ${one}${n === 1 ? "" : "s"}`);
  return words.length > 1 ? `${words.slice(0, -1).join(", ")} and ${words.at(-1)}` : (words[0] ?? "0 pictures");
}

/** The screens `list` is on, each once, in order. */
export const screensIn = (list: readonly Shown[]) => [...new Set(list.map((p) => p.parts.screen || p.check))];
