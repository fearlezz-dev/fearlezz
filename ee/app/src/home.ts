// What the home page knows: what the host says waits for the person signed in, or that nobody
// is, or why it could not say.

import { inlined } from "./inline";
import type { Home } from "./proof";

/** What the home page shows. */
export type HomeState = { kind: "home"; home: Home } | { kind: "signed-out" } | { kind: "failed"; why: string };

/** How long a shown page waits before it asks again while the host still finds the person's
 * repositories, a few each time it is asked, in milliseconds. */
export const FINDING = 3_000;
/** How many such reads a page makes at most: enough to hear of every repository the host
 * considers. A GitHub that never answers is then asked as seldom as ever. */
export const FINDS = 40;

let first: Promise<HomeState> | undefined;

/** What the home page shows the person whose session this page holds: what the host put in
 * the page, or else what it answers when asked. Read once for the whole page, so its band, its
 * palette and what it shows say one thing; a failed answer is asked again by the next caller. */
export function homeOf(): Promise<HomeState> {
  first ??= firstHome().then((state) => {
    if (state.kind === "failed") first = undefined;
    return state;
  });
  return first;
}

async function firstHome(): Promise<HomeState> {
  const shown = inlined<HomeState>();
  return shown?.kind === "home" || shown?.kind === "signed-out" ? shown : readHome();
}

/** What the host answers now. */
export async function readHome(): Promise<HomeState> {
  try {
    const answer = await fetch("/api/v2/home", { credentials: "same-origin" });
    if (answer.status === 401) return { kind: "signed-out" };
    if (!answer.ok) return { kind: "failed", why: `The host answered ${answer.status}; try again.` };
    return { kind: "home", home: (await answer.json()) as Home };
  } catch {
    return { kind: "failed", why: "The host could not be reached; try again." };
  }
}

/** The signed in person's home; none when nobody is, or it could not be read. */
export async function homeOnce(): Promise<Home | undefined> {
  const state = await homeOf();
  return state.kind === "home" ? state.home : undefined;
}
