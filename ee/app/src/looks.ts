// What the Looks tab of a repository page shows: every picture of the newest proven run of its
// default branch, as that run took it, by check. A local run is never proof, and a running or
// stopped run may not have taken every picture yet.

import type { Picture, Run, Snapshot } from "./proof";

/** The pictures of one check of the run, in its order. */
export type Shelf = { check: string; pictures: Picture[] };

/** The run the tab shows and its pictures; none when no run of the branch proved any. */
export type Looks = { run: Run; shelves: Shelf[] };

/** The newest done CI run of `snapshot` that took a picture, with every picture it has now:
 * none that is gone, since the branch no longer shows it. */
export function looksOf(snapshot: Snapshot): Looks | undefined {
  for (const run of snapshot.runs) {
    if (run.state !== "done" || run.source.kind !== "ci") continue;
    const shelves = run.checks.flatMap((c) => {
      const pictures = (c.look?.items ?? []).filter((p) => p.after != null);
      return pictures.length ? [{ check: c.id, pictures }] : [];
    });
    if (shelves.length) return { run, shelves };
  }
  return undefined;
}
