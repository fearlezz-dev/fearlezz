// The shell every redrawn page sits in: the menu band (Fearlezz, the pages, whether the page is
// live, and the way to the palette), the page's head, its sidebar and its main region, and the
// keys it answers along the foot. The page fills the window and never scrolls; only a sidebar
// does. The palette and Esc work on every page (`Commands`); this is how a page looks in them.

import { For, type JSX, Show, children, createResource } from "solid-js";
import { Button } from "../parts/Button";
import { Band, MenuItem } from "../parts/Menu";
import "../parts/drawing.css";
import { homeOnce, openPalette } from "./Palette";
import "./shell.css";

/** The page shown: the overview of what needs the person, where Esc leads, and the board (an
 * effort's page is under it), which the band names, a repository's page, which it does not, or
 * the person's settings, which their name in the band leads to. */
export type Page = "overview" | "board" | "repository" | "settings";

/** A key and what it does, for the foot. */
export type Key = [key: string, does: string];

/** Keys every shell page answers. */
const SHARED: Key[] = [
  ["/", "jump or run"],
  ["Esc", "overview"],
];

export function Frame(props: { page: Page; live?: boolean | undefined; head?: JSX.Element; side?: JSX.Element; keys?: Key[]; children?: JSX.Element }) {
  // Resolved once, so asking whether there is a head does not draw it twice.
  const head = children(() => props.head);
  // Who is signed in: their name leads to their settings.
  const [home] = createResource(homeOnce);
  return (
    <div class="bp-drawing bp-shell">
      <Band
        live={props.live}
        items={
          <>
            <MenuItem href="/" current={props.page === "overview"}>
              Needs you
            </MenuItem>
            <MenuItem href="/board" current={props.page === "board"}>
              Board
            </MenuItem>
            <MenuItem href="/repositories" current={false}>
              Repositories
            </MenuItem>
          </>
        }
        end={
          <>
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
          </>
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
      <footer class="bp-shell-keys" aria-label="Keys">
        <For each={[...(props.keys ?? []), ...SHARED]}>
          {([key, does]) => (
            <span>
              <kbd>{key}</kbd> {does}
            </span>
          )}
        </For>
      </footer>
    </div>
  );
}
