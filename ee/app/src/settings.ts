// A person's own settings, as the host answers them (`GET /api/v2/settings`): where they are
// signed in and the share links they made. Notifications and quiet time are shown but come
// later. Every row is also a / command.

import { agoShort, span } from "./admin";

/** A share the person made: its work, or `hidden` once they can no longer read its repository,
 * which then names nothing of it but can still be revoked. */
export type Share =
  | {
      id: string;
      hidden: false;
      repository: string;
      branch: string;
      pull: number | null;
      title: string | null;
      path: string;
      made_at: number;
      opened: number;
      opened_at: number | null;
    }
  | { id: string; hidden: true; made_at: number; opened: number; opened_at: number | null };

/** A CLI sign in: its last use and end, when it signed in and which Fearlezz did (kept since the
 * host keeps them; null for an older one). */
export type Cli = { id: number; used: number; ends: number; signed_in: number | null; client: string | null };

/** What the host answers. */
export type Settings = {
  login: string;
  session: { ends: number | null };
  clis: Cli[];
  shares: Share[];
};

/** When this browser's session ends, as its row says it: `ends after 8h`. */
export function sessionEnds(ends: number | null, now: number): string {
  return ends == null ? "ends when you sign out" : `ends after ${span(ends - now)}`;
}

/** A CLI's name in its row: which Fearlezz signed in, as its User-Agent said. */
export const cliName = (cli: Cli) => cli.client ?? "fearlezz";

/** A CLI's row: when it signed in, when it was last used, and how long it has been quiet once
 * it has, with when it ends: `signed in 12 days ago · used 3h ago`, `quiet 26 days, ends in 4
 * days`. */
export function cliWords(cli: Cli, now: number): string {
  const quiet = now - cli.used;
  const use = quiet < 86400 ? `used ${agoShort(quiet)}` : `quiet ${span(quiet)}, ends in ${span(cli.ends - now)}`;
  return cli.signed_in == null ? use : `signed in ${agoShort(now - cli.signed_in)} · ${use}`;
}

/** A share's row after its work: when it was made, and how often it was opened and when last. */
export function shareWords(share: Share, now: number): string {
  const made = `made ${agoShort(now - share.made_at)}`;
  if (share.opened === 0 || share.opened_at == null) return `${made} · not opened yet`;
  const times = share.opened === 1 ? "opened once" : `opened ${share.opened} times`;
  return `${made} · ${times}, last ${agoShort(now - share.opened_at)}`;
}

/** A share's work, as its row names it; a hidden one names nothing of it. */
export function shareWork(share: Share): string {
  if (share.hidden) return "repository you can no longer see";
  return share.pull != null ? `pull ${share.pull}${share.title ? ` · ${share.title}` : ""}` : share.branch;
}
