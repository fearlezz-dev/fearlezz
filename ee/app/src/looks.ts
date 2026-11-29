// What the Looks tab of a repository page shows: every picture its default branch shows now, by
// check. A split proof takes each leg's pictures in a run of its own, and a check whose pass was
// reused takes none, so each check's pictures come from the newest done CI run that has its
// look. A local run is never proof, and a running or stopped run may not have taken them yet.

import type { Picture, Snapshot } from "./proof";

/** The pictures of one check (on one platform) and the run whose files they are. */
export type Shelf = { check: string; platform: string | null; run: string; pictures: Picture[] };

/** Each check's newest pictures, in the order the newest run that has them lists its checks:
 * none that is gone, since the branch no longer shows it. Empty when no run took a picture. */
export function looksOf(snapshot: Snapshot): Shelf[] {
  const shelves: Shelf[] = [];
  const seen = new Set<string>();
  for (const run of snapshot.runs) {
    if (run.state !== "done" || run.source.kind !== "ci") continue;
    for (const c of run.checks) {
      const platform = c.entry?.platform ?? null;
      const key = `${c.id}\u0000${platform ?? ""}`;
      const pictures = (c.look?.items ?? []).filter((p) => p.after != null);
      if (seen.has(key) || !pictures.length) continue;
      seen.add(key);
      shelves.push({ check: c.id, platform, run: run.id, pictures });
    }
  }
  return shelves;
}
