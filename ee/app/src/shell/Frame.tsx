// The shell every redrawn page sits in: the menu band (Fearlezz, the pages, whether the page is
// live, and the way to the palette), the page's head, its sidebar and its main region, and the
// keys it answers along the foot, or on a phone the pages as tabs there. The page fills the window and never scrolls; only a sidebar
// does. The palette and Esc work on every page (`Commands`); this is how a page looks in them. A
// share link's page is `shared`: its band names only Fearlezz and whether it is live, since it
// leads nowhere else.

import { For, type JSX, Show, children, createResource } from "solid-js";
import { Button } from "../parts/Button";
import { Band, MenuItem } from "../parts/Menu";
import "../parts/drawing.css";
import { homeOnce, openPalette } from "./Palette";
import "./shell.css";

/** The page shown: the overview of what needs the person, where Esc leads, the board (an
 * effort's page is under it), what happened recently, a repository's page, under Repositories,
 * or the person's settings, which their name in the band leads to. */
export type Page = "overview" | "board" | "recent" | "repository" | "settings";

/** A key and what it does, for the foot. */
export type Key = [key: string, does: string];

/** Keys every shell page answers, but a share. */
const SHARED: Key[] = [
  ["/", "jump or run"],
  ["Esc", "overview"],
];

/** The places the band names, each with the pages that are in it, and the short word and the
 * icon its tab shows on a phone. */
const PAGES: { href: string; pages: Page[]; name: string; tab: string; icon: string }[] = [
  // A bell.
  { href: "/", pages: ["overview"], name: "Needs you", tab: "Needs you", icon: "M6 16V11a6 6 0 0112 0v5l1.5 2h-15L6 16zM10 20.5a2 2 0 004 0" },
  // Three columns of different heights.
  { href: "/board", pages: ["board"], name: "Board", tab: "Board", icon: "M4 5h4v15H4zM10 5h4v9h-4zM16 5h4v12h-4z" },
  // A clock.
  { href: "/recent", pages: ["recent"], name: "Recent", tab: "Recent", icon: "M12 3.5a8.5 8.5 0 110 17 8.5 8.5 0 010-17zM12 7.5V12l3 2" },
  // A folder.
  { href: "/repositories", pages: ["repository"], name: "Repositories", tab: "Repos", icon: "M3 6.5A1.5 1.5 0 014.5 5h4.5l2 2.5h8.5A1.5 1.5 0 0121 9v9.5a1.5 1.5 0 01-1.5 1.5h-15A1.5 1.5 0 013 18.5z" },
];

/** Whether `place` is where `page` is: the one rule the band and the phone's tabs mark it by. */
const here = (place: (typeof PAGES)[number], page: Page) => place.pages.includes(page);

/** On a phone the pages leave the band for tabs along the foot of the window: each an icon over
 * a short word, the current one full strength with an ink bar on its top edge, and Needs you
 * with how many asks wait, when the page knows. */
function Tabs(props: { page: Page; asks?: number | undefined }) {
  return (
    <nav class="bp-tabs" aria-label="Pages">
      <For each={PAGES}>
        {(p) => (
          <a
            class="bp-tab"
            href={p.href}
            aria-current={here(p, props.page) ? "page" : undefined}
            aria-label={here(p, "overview") && props.asks ? `${p.name}, ${props.asks === 1 ? "1 ask" : `${props.asks} asks`}` : p.name}
          >
            <span class="bp-tab-icon">
              <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
                <path d={p.icon} fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" />
              </svg>
              <Show when={here(p, "overview") && props.asks}>
                {(n) => (
                  <span class="bp-tab-badge" aria-hidden="true" data-asks>
                    {n() > 99 ? "99+" : n()}
                  </span>
                )}
              </Show>
            </span>
            <span class="bp-tab-word" aria-hidden="true">
              {p.tab}
            </span>
          </a>
        )}
      </For>
    </nav>
  );
}

/** A page in the shell; `asks` is how many asks wait for the person, for the badge on the Needs
 * you tab, when the page reads them. A `shared` page is opened through a share link, mostly by
 * someone not signed in: no places, no Jump, no tabs, and only the keys the page answers itself. */
export function Frame(props: {
  page: Page;
  shared?: boolean | undefined;
  live?: boolean | undefined;
  asks?: number | undefined;
  head?: JSX.Element;
  side?: JSX.Element;
  keys?: Key[];
  children?: JSX.Element;
}) {
  // Resolved once, so asking whether there is a head does not draw it twice.
  const head = children(() => props.head);
  // Who is signed in: their name leads to their settings.
  const [home] = createResource(homeOnce);
  const keys = () => [...(props.keys ?? []), ...(props.shared ? [] : SHARED)];
  return (
    <div class="bp-drawing bp-shell">
      <Band
        live={props.live}
        items={
          <For each={props.shared ? [] : PAGES}>
            {(p) => (
              <MenuItem href={p.href} current={here(p, props.page)}>
                {p.name}
              </MenuItem>
            )}
          </For>
        }
        end={
          <Show when={!props.shared}>
            <Show when={home()?.login}>
              {(login) => (
                // On a phone the band has no room for it; /settings in the palette goes there.
                <span class="bp-band-me">
                  <MenuItem href="/settings" current={props.page === "settings"}>
                    <span data-me>{login()}</span>
                  </MenuItem>
                </span>
              )}
            </Show>
            <Button kind="text" keyHint="/" onClick={openPalette} data-jump>
              Jump
            </Button>
          </Show>
        }
      />
      <main class="bp-shell-main">
        <Show when={head()}>
          <div class="bp-shell-head">{head()}</div>
        </Show>
        <div class="bp-shell-body">
          {props.side}
          <div class="bp-shell-content">{props.children}</div>
        </div>
      </main>
      <Show when={keys().length}>
        <footer class="bp-shell-keys" aria-label="Keys">
          <For each={keys()}>
            {([key, does]) => (
              <span>
                <kbd>{key}</kbd> {does}
              </span>
            )}
          </For>
        </footer>
      </Show>
      <Show when={!props.shared}>
        <Tabs page={props.page} asks={props.asks} />
      </Show>
    </div>
  );
}
