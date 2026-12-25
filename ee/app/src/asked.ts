// What was asked of the work, as its page shows it. The proof model says where each part stands
// (`fearlezz_proof::asked`) and the host sends it; the page only words it.

import { type Shown, picturesOf } from "./pictures";
import { ASKED_STANDS, type AskedShown, type AskedShownPart, type AskedStanding, type Run } from "./proof";
import { toLookAt } from "./review";

/** How a standing reads: what waits says "your" only to someone who can give the look. */
export const standsAs = (standing: AskedStanding, mine: boolean) => (standing === "waits" && !mine ? "waits for a look" : ASKED_STANDS[standing]);

/** The picture of `run` that `part` opens: the first of its own there is something to look at in,
 * else, unless a look waits, which is then on another leg's picture, the first it has. None when
 * the part does not stand on `run`: one of another commit than `head`, or a local one. */
export function opens(part: AskedShownPart, run: Run, head: string): string | undefined {
  if (run.source.kind !== "ci" || run.head !== head) return undefined;
  const here = new Map(picturesOf(run).map((p) => [p.key, p]));
  const own = (part.pictures ?? []).flatMap((key) => here.get(key) ?? []);
  return (own.find(toLookAt) ?? (part.stands?.standing === "waits" ? undefined : own[0]))?.key;
}

/** The picture the work page opens with: the first a part of what was asked names among all the
 * `changed` ones, also one that shares its change with others, else the first of `offered`. */
export function firstPicture(changed: Shown[], offered: Shown[], asked: AskedShown | null | undefined): Shown | undefined {
  const named = (asked?.parts ?? []).flatMap((part) => part.pictures ?? []);
  return named.map((key) => changed.find((p) => p.key === key)).find((p) => p) ?? offered[0];
}
