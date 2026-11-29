// What the home page knows: what the host says waits for the person signed in, or that nobody
// is, or why it could not say.

import type { Home } from "./proof";

/** What the home page shows. */
export type HomeState = { kind: "home"; home: Home } | { kind: "signed-out" } | { kind: "failed"; why: string };

/** Asks the host what the home page shows the person whose session this page holds. */
export async function homeOf(): Promise<HomeState> {
  try {
    const answer = await fetch("/api/v2/home", { credentials: "same-origin" });
    if (answer.status === 401) return { kind: "signed-out" };
    if (!answer.ok) return { kind: "failed", why: `The host answered ${answer.status}; try again.` };
    return { kind: "home", home: (await answer.json()) as Home };
  } catch {
    return { kind: "failed", why: "The host could not be reached; try again." };
  }
}
