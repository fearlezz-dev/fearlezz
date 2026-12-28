// Keeping what the host says of the signed in person true while a page shows it: the overview and
// the repositories page read it again every `EVERY` while they are shown, sooner while the host
// still finds the person's repositories, and at once when the person comes back to the page.

import { type Accessor, createEffect, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { FINDING, FINDS, type HomeState, readHome } from "./home";
import type { Home } from "./proof";

/** How long a shown page keeps what the host said, in milliseconds. */
const EVERY = 20_000;

/** What the host said of the signed in person: their home, or why it could not say. */
export type Said = Exclude<HomeState, { kind: "signed-out" }>;

/** What a page reads: what the host `said` last; the last `home` it gave, which a read that fails
 * keeps; the time as of the last read, in seconds; and `read`, which asks it again now, or waits
 * for the read already under way. */
export type Reading = { said: Accessor<Said>; home: Accessor<Home | undefined>; now: Accessor<number>; read: () => Promise<void> };

/** Calls `read` for as long as the calling component is shown and its page is seen: every `every`
 * milliseconds, and at once when the person comes back to the page. */
export function whileSeen(read: () => void, every: Accessor<number>): void {
  onMount(() => {
    const back = () => {
      if (document.visibilityState === "visible") read();
    };
    // A page the browser kept and shows again, as after Back.
    const kept = (e: PageTransitionEvent) => {
      if (e.persisted) back();
    };
    createEffect(() => {
      const again = setInterval(back, every());
      onCleanup(() => clearInterval(again));
    });
    document.addEventListener("visibilitychange", back);
    window.addEventListener("focus", back);
    window.addEventListener("pageshow", kept);
    onCleanup(() => {
      document.removeEventListener("visibilitychange", back);
      window.removeEventListener("focus", back);
      window.removeEventListener("pageshow", kept);
    });
  });
}

/** Reads the person's home for as long as the calling component is shown, from what the host said
 * `first`. Signed out elsewhere, the page opens again as anyone sees it. */
export function keepReading(first: Said): Reading {
  const [said, setSaid] = createSignal<Said>(first);
  const [home, setHome] = createSignal(first.kind === "home" ? first.home : undefined);
  const [now, setNow] = createSignal(Date.now() / 1000);
  const [reads, setReads] = createSignal(0);
  let under: Promise<void> | undefined;
  const ask = async () => {
    const next = await readHome();
    setReads((n) => n + 1);
    setNow(Date.now() / 1000);
    if (next.kind === "signed-out") return location.reload();
    setSaid(next);
    if (next.kind === "home") setHome(next.home);
  };
  const read = () => (under ??= ask().finally(() => (under = undefined)));
  const every = createMemo(() => (home()?.finding && reads() < FINDS ? FINDING : EVERY));
  whileSeen(() => void read(), every);
  return { said, home, now, read };
}
