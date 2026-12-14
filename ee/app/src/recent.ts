// Reading Recent from the person's space (`GET /api/track/v1/recent`, `ee/host/src/space/recent.rs`):
// their efforts of the last 7 or 30 days as lines with stations. The page reads it again when the
// board's live connection says waits or the efforts changed.

import type { BoardMessage } from "./space";
import type { Recent } from "./track";

/** The windows Recent shows, in days. */
export const DAYS = [7, 30] as const;

export type Days = (typeof DAYS)[number];

/** Where Recent over `days` is read. */
export const recentPath = (days: Days): string => `/api/track/v1/recent?days=${days}`;

/** What reading Recent came to: its lines, or why there are none. */
export type RecentRead = { kind: "recent"; recent: Recent } | { kind: "failed"; why: string };

/** Recent over `days`. */
export async function readRecent(days: Days): Promise<RecentRead> {
  try {
    const answer = await fetch(recentPath(days), { credentials: "same-origin" });
    if (!answer.ok) return { kind: "failed", why: `The host answered ${answer.status}; try again.` };
    return { kind: "recent", recent: (await answer.json()) as Recent };
  } catch {
    return { kind: "failed", why: "The host could not be reached; try again." };
  }
}

/** Whether `message` changes what Recent shows: a wait opened or closed, or an effort, link or
 * attachment changed. Sessions moving on change only the working station, which a read on the
 * next of these catches. */
export function refetches(message: BoardMessage): boolean {
  return message.kind === "waits" || message.kind === "efforts";
}
