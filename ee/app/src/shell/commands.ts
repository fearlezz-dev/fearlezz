// What the palette offers after `/`: jumps (to a page, a work, a repository) and commands, in one
// list that typing filters. Jumps come from where a person may go; commands from a registry that
// pages and later tools add to while they are shown, so no page lists another's commands.

import type { HomeState } from "../home";
import { signInFrom } from "../place";
import type { Home, Listed } from "../proof";

/** What an entry does: goes to a page, a work or a repository, or runs a command. */
export type Kind = "page" | "work" | "repository" | "command";

/** One line of the palette: its `title`, a quieter `detail`, and `words` a search also finds it
 * by without showing them. A command the person may not run, or that comes later, says `why`
 * and does nothing. One that `stays` keeps the palette open, which says what its run came to. */
export type Entry = { id: string; kind: Kind; title: string; detail?: string; words?: string; why?: string } & (
  | { stays?: false; run: () => void }
  | { stays: true; run: () => Promise<string | void> }
);

/** The commands on offer now. A page adds its own while it is shown and takes them away after;
 * an id added again replaces the earlier command. */
export class Registry {
  private entries: Entry[] = [];

  /** Adds `entries` and returns what takes them away again. */
  add(...entries: Entry[]): () => void {
    const ids = new Set(entries.map((e) => e.id));
    this.entries = [...this.entries.filter((e) => !ids.has(e.id)), ...entries];
    return () => {
      this.entries = this.entries.filter((e) => !entries.includes(e));
    };
  }

  list(): Entry[] {
    return this.entries;
  }
}

/** The registry the palette reads. */
export const commands = new Registry();

/** The pages every person may go to. The overview is where Esc leads. On a phone the settings
 * have no place in the band, so here is where a person finds them; signed out, they lead to
 * signing in and then there. */
const PAGES: { title: string; path: string; detail?: string }[] = [
  { title: "Needs you", path: "/" },
  { title: "Repositories", path: "/repositories" },
  { title: "Settings", path: "/settings", detail: "sign ins and notifications" },
];

/** Where a person may jump: the pages, then what is to `mend` first, the works that wait for them
 * or are theirs (each once), and their repositories. `go` follows a path. With nobody signed in,
 * only the pages. */
export function jumps(home: Home | undefined, go: (path: string) => void, mend: Entry[] = []): Entry[] {
  const pages = PAGES.map(
    ({ title, path, detail }): Entry => ({ id: `page:${path}`, kind: "page", title, ...(detail ? { detail } : {}), words: path, run: () => go(path) }),
  );
  pages.push(...mend);
  if (!home) return pages;
  const seen = new Set<string>();
  const works = [...home.waits, ...home.mine].filter((w) => !seen.has(w.path) && !!seen.add(w.path)).map((w) => work(w, go));
  const repositories = home.repositories.map(
    (r): Entry => ({ id: `repository:${r.repository}`, kind: "repository", title: r.repository, run: () => go(`/${r.repository}`) }),
  );
  return [...pages, ...works, ...repositories];
}

function work(w: Listed, go: (path: string) => void): Entry {
  const pull = w.work.pull;
  return {
    id: `work:${w.path}`,
    kind: "work",
    title: w.work.branch,
    detail: pull ? `${w.work.repository} #${pull.number}` : w.work.repository,
    ...(pull ? { words: pull.title } : {}),
    run: () => go(w.path),
  };
}

/** The entries that hold every word of `query`, in any case: those whose title starts with its
 * first word first, then those whose title holds it, then the rest, each in their own order. */
export function matching(entries: Entry[], query: string): Entry[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return entries;
  const first = words[0]!;
  const rank = (e: Entry) => {
    const title = e.title.toLowerCase();
    return title.startsWith(first) ? 0 : title.includes(first) ? 1 : 2;
  };
  return entries
    .filter((e) => {
      const said = [e.title, e.detail ?? "", e.words ?? ""].join(" ").toLowerCase();
      return words.every((w) => said.includes(w));
    })
    .map((e, i) => ({ e, i, r: rank(e) }))
    .sort((a, b) => a.r - b.r || a.i - b.i)
    .map(({ e }) => e);
}

/** What stands between a person and their works here: nobody is signed in, so a sign in that
 * leads back to `path`; or the host could not say, so asking it `again`. */
export function mending(state: HomeState | undefined, path: string, go: (path: string) => void, again: () => Promise<string | void>): Entry[] {
  if (state?.kind === "signed-out") {
    return [{ id: "sign-in", kind: "command", title: "Sign in", detail: "with GitHub, and back to this page", run: () => go(signInFrom(path)) }];
  }
  if (state?.kind === "failed") {
    return [{ id: "again", kind: "command", title: "Try again", detail: "your works and repositories could not be loaded", stays: true, run: again }];
  }
  return [];
}

/** The person's own commands, on every page: signing out, their share links, and push to their
 * browsers. With nobody signed in they say why; when the host could not say who is, they are
 * offered, since the person may well be. `go` follows a path and `signOutElsewhere` ends every
 * other sign in, saying what came of it. */
export function personal(state: HomeState | undefined, go: (path: string) => void, signOutElsewhere: () => Promise<string | void>): Entry[] {
  if (!state) return [];
  const why = state.kind === "signed-out" ? "Sign in first." : undefined;
  const entry = (id: string, title: string, detail: string, run: () => void, off?: string): Entry => ({
    id,
    kind: "command",
    title,
    detail,
    ...(off ? { why: off } : {}),
    run,
  });
  return [
    entry("sign-out", "/sign out", "this browser", () => go("/logout"), why),
    {
      id: "sign-out-elsewhere",
      kind: "command",
      title: "/sign out everywhere else",
      detail: "every CLI and every other browser",
      ...(why ? { why } : {}),
      stays: true,
      run: signOutElsewhere,
    },
    entry("shares", "/shares", "the share links you made", () => go("/settings#shares"), why),
    entry("notify", "/notify", "push to your browsers, and what pushes", () => go("/settings#push"), why),
  ];
}
