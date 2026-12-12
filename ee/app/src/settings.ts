// A person's own settings, as the host answers them (`GET /api/v2/settings`): where they are
// signed in and the share links they made. Notifications and quiet time are shown but come
// later. Every row is also a / command.

import { agoShort, span } from "./admin";

/** What the host answers. */
export type Settings = {
  login: string;
  session: { ends: number | null };
  clis: { id: number; used: number; ends: number }[];
  shares: {
    id: string;
    repository: string;
    branch: string;
    pull: number | null;
    title: string | null;
    path: string;
    made_at: number;
    opened: number;
    opened_at: number | null;
  }[];
};

/** When this browser's session ends, as its row says it: `ends after 8h`. */
export function sessionEnds(ends: number | null, now: number): string {
  return ends == null ? "ends when you sign out" : `ends after ${span(ends - now)}`;
}

/** A CLI's row: when it was last used, and how long it has been quiet once it has, with when it
 * ends: `used 3h ago`, `quiet 26 days, ends in 4 days`. */
export function cliWords(cli: Settings["clis"][number], now: number): string {
  const quiet = now - cli.used;
  if (quiet < 86400) return `used ${agoShort(quiet)}`;
  return `quiet ${span(quiet)}, ends in ${span(cli.ends - now)}`;
}

/** A share's row after its work: when it was made, and how often it was opened and when last. */
export function shareWords(share: Settings["shares"][number], now: number): string {
  const made = `made ${agoShort(now - share.made_at)}`;
  if (share.opened === 0 || share.opened_at == null) return `${made} · not opened yet`;
  const times = share.opened === 1 ? "opened once" : `opened ${share.opened} times`;
  return `${made} · ${times}, last ${agoShort(now - share.opened_at)}`;
}

/** A share's work, as its row names it. */
export function shareWork(share: Settings["shares"][number]): string {
  return share.pull != null ? `pull ${share.pull}${share.title ? ` · ${share.title}` : ""}` : share.branch;
}
