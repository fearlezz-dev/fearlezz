// The shell every redrawn page sits in: the menu band (Fearlezz, the pages, whether the page is
// live, and the way to the palette), the page's head and its main region, and the keys it
// answers along the foot, or on a phone the pages as tabs there. The page fills the window and
// only its main region scrolls. The palette and Esc work on every page (`Commands`); this is how a page looks in them. A
// share link's page is `shared`: its band names only Fearlezz and whether it is live, since it
// leads nowhere else.

import { For, type JSX, Show, children, createResource } from "solid-js";
import { Button } from "../parts/Button";
import { Band, MenuItem } from "../parts/Menu";
import "../parts/drawing.css";
import { homeOnce } from "../home";
import { openPalette } from "./Palette";
import "./shell.css";

/** The page shown: the overview of what needs the person, where Esc leads, the list of
 * repositories, a repository's page or a work's, under Repositories, the person's settings,
 * which their name in the band leads to, or a sign in that did not finish, which is under none
 * of them. */
export type Page = "overview" | "repositories" | "repository" | "settings" | "sign-in";

/** A key and what it does, for the foot. */
export type Key = [key: string, does: string];

/** Keys every shell page answers, but a share; Esc does `esc` while something on the page has it. */
const shared = (esc = "overview"): Key[] => [
  ["/", "jump or run"],
  ["Esc", esc],
];

/** The places the band names, each with the pages that are in it, and the short word and the
 * icon its tab shows on a phone. */
const PAGES: { href: string; pages: Page[]; name: string; tab: string; icon: string }[] = [
  // A bell.
  { href: "/", pages: ["overview"], name: "Needs you", tab: "Needs you", icon: "M6 16V11a6 6 0 0112 0v5l1.5 2h-15L6 16zM10 20.5a2 2 0 004 0" },
  // A folder.
  { href: "/repositories", pages: ["repositories", "repository"], name: "Repositories", tab: "Repos", icon: "M3 6.5A1.5 1.5 0 014.5 5h4.5l2 2.5h8.5A1.5 1.5 0 0121 9v9.5a1.5 1.5 0 01-1.5 1.5h-15A1.5 1.5 0 013 18.5z" },
];

/** Whether `place` is where `page` is: the one rule the band and the phone's tabs mark it by. */
const here = (place: (typeof PAGES)[number], page: Page) => place.pages.includes(page);

/** What a place is called aloud: the overview with how many asks wait there. */
function spoken(place: (typeof PAGES)[number], asks: number | undefined): string {
  if (!here(place, "overview") || !asks) return place.name;
  return `${place.name}, ${asks === 1 ? "1 ask" : `${asks} asks`}`;
}

/** How many asks wait, in the pen's red beside the overview's name or on its tab's icon; drawn
 * only when some do. */
function Badge(props: { place: (typeof PAGES)[number]; asks: number | undefined; class: string }) {
  return (
    <Show when={here(props.place, "overview") && props.asks}>
      {(n) => (
        <span class={props.class} aria-hidden="true" data-asks>
          {n() > 99 ? "99+" : n()}
        </span>
      )}
    </Show>
  );
}

/** On a phone the pages leave the band for tabs along the foot of the window: each an icon over
 * a short word, the current one full strength with an ink bar on its top edge, and Needs you
 * with how many asks wait. */
function Tabs(props: { page: Page; asks?: number | undefined }) {
  return (
    <nav class="bp-tabs" aria-label="Pages">
      <For each={PAGES}>
        {(p) => (
          <a
            class="bp-tab"
            href={p.href}
            aria-current={here(p, props.page) ? "page" : undefined}
            aria-label={spoken(p, props.asks)}
          >
            <span class="bp-tab-icon">
              <svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
                <path d={p.icon} fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round" />
              </svg>
              <Badge place={p} asks={props.asks} class="bp-tab-badge" />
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

/** A page in the shell; `asks` is how many asks wait for the person, for the badge beside Needs
 * you, and `login` who is signed in, from the page that keeps reading them; any other page shows what the host said first. A `shared` page is opened through a share link, mostly by
 * someone not signed in: no places, no Jump, no tabs, and only the keys the page answers itself. */
export function Frame(props: {
  page: Page;
  shared?: boolean | undefined;
  live?: boolean | undefined;
  asks?: number | undefined;
  login?: string | undefined;
  head?: JSX.Element;
  keys?: Key[];
  /** What Esc does now, while something on the page has it before it leads to the overview. */
  esc?: string | undefined;
  children?: JSX.Element;
}) {
  // Resolved once, so asking whether there is a head does not draw it twice.
  const head = children(() => props.head);
  // Who is signed in: their name leads to their settings.
  const [home] = createResource(homeOnce);
  const asks = () => props.asks ?? home()?.asks.length;
  const login = () => props.login ?? home()?.login;
  const keys = () => [...(props.keys ?? []), ...(props.shared ? [] : shared(props.esc))];
  return (
    <div class="bp-drawing bp-shell">
      <Band
        live={props.live}
        items={
          <For each={props.shared ? [] : PAGES}>
            {(p) => (
              <MenuItem href={p.href} current={here(p, props.page)} label={spoken(p, asks())}>
                {p.name}
                <Badge place={p} asks={asks()} class="bp-menu-badge" />
              </MenuItem>
            )}
          </For>
        }
        end={
          <Show when={!props.shared}>
            <Show when={login()}>
              {(name) => (
                // On a phone the band has no room for it; /settings in the palette goes there.
                <span class="bp-band-me">
                  <MenuItem href="/settings" current={props.page === "settings"}>
                    <span data-me>{name()}</span>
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
        <Tabs page={props.page} asks={asks()} />
      </Show>
    </div>
  );
}
