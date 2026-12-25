// What a repository's page says needs action, at its top, and how to get there: its default
// branch when it does not stand well, the first change that needs something with how many more
// do, and what Admin holds that does not settle by itself. All of it from what the page already
// knows; it says that nothing needs action only while that is known now.

import type { Admin } from "./admin";
import type { Listed } from "./proof";
import { type Works, type SectionId, conflictOf, sections } from "./repository";

/** Where a step leads: another page, or a section of this one. */
type Way = { path: string } | { section: SectionId };

/** One thing that needs action: its name, why it does, and the act that leads there. */
export type Step = { kind: "branch" | "change" | "more" | "admin"; name: string; number?: number; detail?: string; act: string } & Way;

/** Whether an open work stands still until someone acts on it. */
function needsAction(listed: Listed): boolean {
  if (conflictOf(listed)) return true;
  switch (listed.standing) {
    case "waits":
    case "failed":
    case "cancelled":
    case "conflict":
      return true;
    case "running":
    case "passed":
    case "none":
      return false;
  }
}

/** Why a work needs action and what to do: look at what waits on it, or see what stopped it. */
function ask(listed: Listed): { detail: string; act: string } {
  if (listed.waits.length > 0) return { detail: listed.waits.join(", "), act: "Review it" };
  const base = conflictOf(listed);
  // It passed or runs, so only its conflict stops it.
  if (base && (listed.standing === "passed" || listed.standing === "running" || listed.standing === "none")) return { detail: `conflicts with ${base}`, act: "See why" };
  return { detail: listed.word, act: listed.standing === "waits" ? "Review it" : "See why" };
}

/** What Admin holds that a person must settle, in a few words. What is owed to GitHub and goes
 * out by itself is not among it. */
function held(admin: Admin): string {
  const n = admin.stuck.length;
  const stuck = n === 0 ? "" : n === 1 ? "1 review is stuck" : `${n} reviews are stuck`;
  const refused = admin.owed.blocked.length > 0 ? "GitHub refused what the host sent" : "";
  return [stuck, refused].filter(Boolean).join(", and ");
}

/** What needs action in the repository, the most pressing first; `admin` is what the host told
 * the person of its admin section, if it did. */
export function guidance(state: Works, admin: Admin | undefined): Step[] {
  const { main, groups } = sections(state);
  const steps: Step[] = [];
  if (main && needsAction(main)) steps.push({ kind: "branch", name: main.work.branch, ...ask(main), path: main.path });
  const [first, ...more] = groups.filter((g) => g.kind !== "closed").flatMap((g) => g.works.filter(needsAction));
  if (first) {
    const pull = first.work.pull;
    steps.push({ kind: "change", name: pull?.title || first.work.branch, ...(pull ? { number: pull.number } : {}), ...ask(first), path: first.path });
  }
  if (more.length > 0) steps.push({ kind: "more", name: more.length === 1 ? "1 more change needs action" : `${more.length} more changes need action`, act: "Show them", section: "work" });
  const waits = admin && held(admin);
  if (waits) steps.push({ kind: "admin", name: waits, act: "Go to Admin", section: "admin" });
  return steps;
}

/** What the page says when no step is left: all is well only as far as it knows now, `live`. */
export function calmLine(live: boolean): string {
  return live ? "No change needs action." : "Not connected yet, so this may not be all.";
}
