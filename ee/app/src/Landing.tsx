// The landing page, for anyone not signed in: whether an agent did what it was asked, shown on
// one made up shop. It scrolls as any page does, one point at a time, each with a picture of its
// own: what the agent says against what the proof shows, a page before and after, a note on a
// recording and the run after it, what a test proved, which check went, then how to start. Paper
// and blueprint are the page's idea, so it looks the same in light and dark. Its classes start
// with `l-`.

import { Show, createResource, onCleanup, onMount } from "solid-js";
import { ago } from "./ago";
import { Tests, Yesterday } from "./landing/Checks";
import { Compared } from "./landing/Compared";
import { Hero } from "./landing/Hero";
import { Recording } from "./landing/Recording";
import { SETUP_GUIDE, Setup } from "./landing/Setup";
import type { Health } from "./proof";
import { paletteOpen, typing } from "./shell/Palette";
import "./landing.css";

/** What the host says of its own proof: the repository and how its checks hold up (`files`,
 * where its showcase pictures load from, the page does not show); none when it shows nothing. */
export type Showcase = { repository: string; files: string; health: Health | null };

async function showcaseOf(): Promise<Showcase | null> {
  try {
    const answer = await fetch("/api/v2/landing", { credentials: "same-origin" });
    return answer.ok ? ((await answer.json()) as Showcase) : null;
  } catch {
    return null;
  }
}

const SIGN_IN = "/login?next=%2F";
const SOURCE = "https://github.com/fearlezz-dev/fearlezz";

export function Landing() {
  const [showcase] = createResource(showcaseOf);
  // G signs in, from anywhere on the page.
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.key.toLowerCase() !== "g" || paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      e.preventDefault();
      location.assign(SIGN_IN);
    };
    window.addEventListener("keydown", keys);
    onCleanup(() => window.removeEventListener("keydown", keys));
  });
  return (
    <div class="l-page" data-landing>
      <header class="l-band">
        <nav class="l-nav" aria-label="Fearlezz">
          <a class="l-brand" href="/">
            <svg width="26" height="26" viewBox="0 0 24 24" aria-hidden="true">
              <rect width="24" height="24" rx="7" />
              <path d="M6.5 12.5l3.75 3.75L17.5 8.5" />
            </svg>
            Fearlezz
          </a>
          <a class="l-wide l-blue" href="#proof">
            See the proof
          </a>
          <a class="l-wide l-blue" href="#setup">
            Set up
          </a>
          <a class="l-blue" href={SOURCE}>
            GitHub
          </a>
          <a class="l-blue" href={SIGN_IN} aria-keyshortcuts="G" data-sign-in>
            Sign in
          </a>
        </nav>
      </header>
      <main class="l-main">
        <Hero />
        <Compared />
        <Recording />
        <Tests />
        <Yesterday />
        <Setup />
      </main>
      <Foot showcase={showcase() ?? null} />
    </div>
  );
}

/** The foot: where the source is, and how this site's own newest proof came out. */
function Foot(props: { showcase: Showcase | null }) {
  const newest = () => props.showcase?.health?.history[0];
  return (
    <footer class="l-foot l-blue">
      <b>Fearlezz</b>
      <Show when={newest()}>
        {(run) => (
          <p>
            This site’s own proof:{" "}
            <a href={`/${props.showcase!.repository}`} data-site-proof>
              {run().passed ? "Passed" : "Failed"} {ago(Date.now() / 1000 - run().at)}
            </a>
          </p>
        )}
      </Show>
      <a href={SOURCE}>GitHub</a>
      <a href={SETUP_GUIDE}>Setup guide</a>
      <a href={SIGN_IN} aria-keyshortcuts="G" data-sign-in>
        Sign in
      </a>
    </footer>
  );
}
