// What a repository's page says needs action, at its top, and how to get there: its default
// branch when it does not stand well, the first change that needs something with how many more
// do, and what Admin holds that does not settle by itself. All of it from what the page already
// knows; it says that nothing needs action only while that is known now.

import type { Admin, AdminRead } from "./admin";
import type { Listed } from "./proof";
import { type Works, type SectionId, conflictOf, isLocal, sections, wordOf } from "./repository";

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
    // A local run moves no review, so what waited before it still does. CI's makes the proof
    // anew: what waits is known once it is there.
    case "running":
      return isLocal(listed) && listed.waits.length > 0;
    case "passed":
    case "none":
      return false;
  }
}

/** Why a work needs action and what to do: look at what waits on it, or see what stopped it.
 * What stopped it comes before what also waits, since a look alone does not move it on; a local
 * run that did is said to be one, since it proves nothing. Where something else asks, a newest run that
 * is local is said beside it. How CI went before it is said only when the host says it failed
 * (`ci_failed`); else the listing does not hold it. Neither is beside a conflict no CI ran for,
 * where there is no word of CI's to miss. */
function ask(listed: Listed): { detail: string; act: string } {
  const base = conflictOf(listed);
  const conflict = base ? [`conflicts with ${base}`] : [];
  const local = isLocal(listed) ? ["newest run is local"] : [];
  const failed = listed.ci_failed ? ["CI failed"] : [];
  switch (listed.standing) {
    case "waits":
      return { detail: [...(listed.waits.length > 0 ? listed.waits : [listed.word]), ...conflict, ...local, ...failed].join(", "), act: "Review it" };
    case "failed":
    case "cancelled":
      return { detail: [wordOf(listed), ...failed, ...conflict, ...listed.waits].join(", "), act: "See why" };
    case "conflict":
      return { detail: [listed.word, ...conflict, ...listed.waits].join(", "), act: "See why" };
    case "running":
    case "passed":
    case "none": {
      const { detail, act } = besides(listed);
      return { detail: [detail, ...local, ...failed].join(", "), act };
    }
  }
}

/** What a work asks besides where its newest run stands: its conflict stops it, or without one,
 * what waits on it does. */
function besides(listed: Listed): { detail: string; act: string } {
  const base = conflictOf(listed);
  return { detail: [...(base ? [`conflicts with ${base}`] : []), ...listed.waits].join(", "), act: base ? "See why" : "Review it" };
}

/** What the default branch asks, if anything. A local run proves nothing of it, so how that went
 * asks nothing, but it moves no review and resolves no conflict: what stood before it still does. */
function branchAsks(main: Listed): { detail: string; act: string } | undefined {
  if (!isLocal(main) || main.standing === "conflict") return needsAction(main) ? ask(main) : undefined;
  return main.waits.length > 0 || conflictOf(main) ? besides(main) : undefined;
}

/** What Admin holds that a person must settle, in a few words, but for the stuck reviews of the
 * branches `said` to have stopped already, whose own pages say why. What is owed to GitHub and
 * goes out by itself is not among it. */
function held(admin: Admin, said: Set<string>): string {
  const n = admin.stuck.filter((s) => !said.has(s.branch)).length;
  const stuck = n === 0 ? "" : n === 1 ? "1 review is stuck" : `${n} reviews are stuck`;
  const refused = admin.owed.blocked.length > 0 ? "GitHub refused what the host sent" : "";
  return [stuck, refused].filter(Boolean).join(", and ");
}

/** What needs action in the repository, the most pressing first; `admin` is what the host told
 * the person of its admin section, if it did. */
export function guidance(state: Works, admin: Admin | undefined): Step[] {
  const { main, groups } = sections(state);
  const steps: Step[] = [];
  const asks = main && branchAsks(main);
  if (asks) steps.push({ kind: "branch", name: main.work.branch, ...asks, path: main.path });
  const [first, ...more] = groups.filter((g) => g.kind !== "closed").flatMap((g) => g.works.filter(needsAction));
  if (first) {
    const pull = first.work.pull;
    steps.push({ kind: "change", name: pull?.title || first.work.branch, ...(pull ? { number: pull.number } : {}), ...ask(first), path: first.path });
  }
  if (more.length > 0) steps.push({ kind: "more", name: `${state.cut ? "At least " : ""}${more.length === 1 ? "1 more change needs action" : `${more.length} more changes need action`}`, act: "Show them", section: "work" });
  const stopped = [main, first, ...more].filter((w) => w !== undefined).filter((w) => w.standing === "cancelled" && !isLocal(w));
  const waits = admin && held(admin, new Set(stopped.map((w) => w.work.branch)));
  if (waits) steps.push({ kind: "admin", name: waits, act: "Go to Admin", section: "admin" });
  return steps;
}

const LOST = "What waits in Admin could not be loaded.";
const MORE = "More may be open than fit here.";

/** The open pull requests whose newest run is a local one and that ask nothing, so no step names
 * them. CI runs for no branch without a pull request. */
function behindLocal(groups: ReturnType<typeof sections>["groups"]): Listed[] {
  return groups.filter((g) => g.kind !== "closed").flatMap((g) => g.works.filter((w) => w.work.pull && isLocal(w) && !needsAction(w)));
}

/** That CI failed on open pull requests whose newer local run asks nothing: no step and in no
 * count, but nothing is all well beside it. One that needs action says it itself (`ask`), and in
 * Open work. */
export function failedInCi(state: Works): string | undefined {
  const { groups } = sections(state);
  const n = behindLocal(groups).filter((w) => w.ci_failed).length;
  if (n === 0) return undefined;
  const also = groups.some((g) => g.kind !== "closed" && g.works.some((w) => w.ci_failed && needsAction(w)));
  const [said, other] = also ? ["CI also failed on", "other "] : ["CI failed on", ""];
  return n === 1 ? `${said} 1 ${other}open pull request whose newest run is a local one.` : `${said} ${n} ${other}open pull requests whose newest runs are local ones.`;
}

/** What the listing does not say of CI: it says how a work's newest run went, so behind a local
 * one it no longer says whether the default branch or an open pull request passes there. One that
 * needs action is among the steps already, and one CI is known to have failed is in `failedInCi`. */
export function unknownInCi(state: Works): string | undefined {
  const { main, groups } = sections(state);
  const local = behindLocal(groups);
  const hidden = local.filter((w) => !w.ci_failed).length;
  const other = hidden < local.length ? "other " : "";
  const said = [
    main && isLocal(main) && `The newest run of ${main.work.branch} is a local one, so whether it passes in CI is not known here.`,
    hidden === 1 && `The newest run of 1 ${other}open pull request is a local one, so whether it passes in CI is not known here.`,
    hidden > 1 && `The newest runs of ${hidden} ${other}open pull requests are local ones, so whether they pass in CI is not known here.`,
  ];
  return said.filter(Boolean).join(" ") || undefined;
}

/** What the page says when no step is left: all is well only as far as it knows now, from its
 * connection (`live`), from what it read of Admin, from a listing that is not `cut`, and from what
 * local runs hide of CI (`unknown`, see `unknownInCi`). A failure of CI it does know of (`failed`,
 * see `failedInCi`) is said in place of all being well. */
export function calmLine(live: boolean, admin: AdminRead, cut = false, unknown?: string, failed?: string): string {
  if (!live) return "Not connected now, so this may not be all.";
  const well = cut ? "No change listed here needs action, but more may be open than fit here." : "No change needs action.";
  const listed = failed ? [failed, cut && MORE].filter(Boolean).join(" ") : well;
  const calm = unknown ? `${listed} ${unknown}` : listed;
  const lost = `${calm} ${LOST}`;
  switch (admin.kind) {
    case "admin":
      if (admin.old) return lost;
      return admin.admin.swept.cut ? `${calm} Admin looks only at the most active changes.` : calm;
    case "loading":
      return `${calm} Admin is still loading.`;
    case "failed":
      return lost;
    case "signed-out":
      return `${calm} Sign in to see what waits in Admin.`;
  }
}

/** What the page says below its steps when they may not be all: the listing is `cut`, local
 * runs hide that CI failed (`failed`, see `failedInCi`) or what it says (`unknown`, see
 * `unknownInCi`), or what waits in Admin could not be
 * read, or only of some changes. Nothing when they are. */
export function partLine(admin: AdminRead, cut = false, unknown?: string, failed?: string): string | undefined {
  const lost = admin.kind === "failed" || (admin.kind === "admin" && admin.old);
  const some = admin.kind === "admin" && admin.admin.swept.cut;
  const said = [cut && MORE, failed, unknown, lost ? LOST : some && "Admin looks only at the most active changes."];
  return said.filter(Boolean).join(" ") || undefined;
}
