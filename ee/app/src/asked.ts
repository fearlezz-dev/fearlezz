// What was asked of the work, as its page shows it: what it is for and its parts, each with where
// it stands and the picture that shows it.

import type { Shown } from "./pictures";
import type { Snapshot } from "./proof";

/** Where one part stands, as the proof model derives it (`AskedStanding`). */
export type PartStanding = "shown" | "waits" | "weak" | "nothing";

export type AskedPart = {
  text: string;
  standing: PartStanding;
  /** Why it stands so, in a few words. */
  why?: string;
  /** The keys of the pictures that show it. */
  pictures?: string[];
};

export type Asked = { purpose: string; parts: AskedPart[] };

/** How each standing reads. */
export const STANDS: Record<PartStanding, string> = {
  shown: "shown",
  waits: "waits for your look",
  weak: "weak",
  nothing: "nothing shows this",
};

/** What was asked, when the host says. */
export const askedOf = (state: Snapshot): Asked | undefined => (state as Snapshot & { asked?: Asked }).asked;

/** The picture the work page opens with: the first a part of what was asked names among all the
 * `changed` ones, also one that shares its change with others, else the first of `offered`. */
export function firstPicture(changed: Shown[], offered: Shown[], asked: Asked | undefined): Shown | undefined {
  const named = (asked?.parts ?? []).flatMap((part) => part.pictures ?? []);
  return named.map((key) => changed.find((p) => p.key === key)).find((p) => p) ?? offered[0];
}
