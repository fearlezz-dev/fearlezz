// What was asked of the work, as its page shows it. The proof model says where each part stands
// (`fearlezz_proof::asked`) and the host sends it; the page only words it.

import type { Shown } from "./pictures";
import { ASKED_STANDS, type AskedShown, type AskedStanding } from "./proof";

/** How a standing reads: what waits says "your" only to someone who can give the look. */
export const standsAs = (standing: AskedStanding, mine: boolean) => (standing === "waits" && !mine ? "waits for a look" : ASKED_STANDS[standing]);

/** The picture the work page opens with: the first a part of what was asked names among all the
 * `changed` ones, also one that shares its change with others, else the first of `offered`. */
export function firstPicture(changed: Shown[], offered: Shown[], asked: AskedShown | null | undefined): Shown | undefined {
  const named = (asked?.parts ?? []).flatMap((part) => part.pictures ?? []);
  return named.map((key) => changed.find((p) => p.key === key)).find((p) => p) ?? offered[0];
}
