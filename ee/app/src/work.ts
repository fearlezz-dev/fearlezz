// Small facts of a work's runs the work page's parts share.

import type { Run } from "./proof";

/** When a run last moved: its last check's end, or its opening. */
export function lastOf(run: Run): number {
  return Math.max(run.opened, ...run.checks.map((c) => (c.started != null && c.entry ? c.started + c.entry.seconds : (c.started ?? 0))));
}

/** The address itself when it is a plain web address; the host takes no other, and a link never
 * runs script. */
export function webAddress(url: string | null | undefined): string | undefined {
  return url && /^https?:\/\/[^\s/]/.test(url) ? url : undefined;
}
