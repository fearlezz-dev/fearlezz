// Browser push, as the settings page shows it (`GET /api/v2/push`): the browsers push is
// on in and which kinds of ask push. What a push says is the host's (ee/host/src/push.rs); the
// service worker that shows it is ee/app/public/sw.js.

import { agoShort } from "./admin";
import type { AskKind } from "./proof";

/** A browser push is on in: its id (the start of the SHA-256 of its endpoint), its name and
 * platform as its User-Agent said, and when push was turned on in it (milliseconds). */
export type Browser = { id: string; name: string; platform: string; added: number };

/** What the host answers: the browsers, and the kinds of ask that do not push. */
export type Push = { browsers: Browser[]; off: AskKind[] };

/** Every kind of ask, in the order the table lists them, with what it is called and when it
 * pushes. */
export const KINDS: { kind: AskKind; name: string; when: string }[] = [
  { kind: "merge", name: "Merge", when: "its proof passed, every picture looks right and it is not a draft" },
  { kind: "look", name: "Look", when: "a picture changed and waits for your look" },
  { kind: "accept", name: "Accept", when: "a change weakens the proof and waits for an admin" },
  { kind: "stuck", name: "Stuck", when: "a review stayed stuck after the host looked again" },
  { kind: "conflict", name: "Conflict", when: "a pull request no longer merges into its base" },
];

/** A browser's row after its name: its platform and when push was turned on in it,
 * `Linux · added 3 days ago`. */
export function browserWords(browser: Browser, nowMs: number): string {
  return `${browser.platform} · added ${agoShort(Math.max(0, Math.round((nowMs - browser.added) / 1000)))}`;
}

/** The kinds that push once `kind` is set `on`, as the host keeps them: the ones turned off. */
export function toggled(off: readonly AskKind[], kind: AskKind, on: boolean): AskKind[] {
  const rest = off.filter((k) => k !== kind);
  return on ? rest : [...rest, kind];
}

/** What this browser can do about push: push already (`on`), turn it on (`off`), turn it on
 * again since its subscription was made with a key the host no longer has (`stale`), or why not. */
export type Here =
  | { kind: "on"; id: string }
  | { kind: "stale"; id: string }
  | { kind: "off" }
  | { kind: "blocked" }
  | { kind: "home-screen" }
  | { kind: "unsupported" }
  | { kind: "host-off" };

/** What a browser that push does not reach is told, beside its button when it has one. */
export function whyNot(here: Here): string | undefined {
  switch (here.kind) {
    case "stale":
      return "Push no longer reaches this browser, since the host has a new key. Turn push on again to get it back.";
    case "blocked":
      return "Notifications are blocked for this site. Allow them in this browser's site settings, then turn push on here.";
    case "home-screen":
      return "On an iPhone or iPad, push works from the home screen: tap Share, then Add to Home Screen, open Fearlezz there and turn push on.";
    case "unsupported":
      return "This browser cannot take pushes. Open this page in another browser to turn push on there.";
    case "host-off":
      return "Notifications are not set up on this host yet, so nothing can be sent. Whoever runs the host turns them on once, by giving it a key (VAPID_KEY).";
    default:
      return undefined;
  }
}

/** What needs mending first about the notifications, for the head of the page: push that was on
 * here and no longer arrives, or cards that could not be loaded (`failed`). Push that is off or
 * not to be had here is no fault, so it says nothing. */
export function nextStep(here: Here | undefined, failed: boolean): string | undefined {
  if (failed) return "Your notifications could not be loaded.";
  return here?.kind === "stale" ? "Push no longer reaches this browser." : undefined;
}

/** What a test push came to. */
export type Tested = { sent: number; gone: number; failed: number };

/** What the page says of a test push, with what to do about the browsers it did not reach. Push made
 * with a key the host no longer has fails until it is turned on again in that browser, which a page
 * knows only of the one it is in (`here`); of the others it says to try again first. */
export function testWords({ sent, gone, failed }: Tested, here: Here | undefined): string {
  const parts = [sent === 0 ? "No browser took it." : sent === 1 ? "Sent to 1 browser." : `Sent to ${sent} browsers.`];
  if (gone) parts.push(gone === 1 ? "1 had turned push off and is gone." : `${gone} had turned push off and are gone.`);
  if (failed) parts.push(failed === 1 ? "1 could not be reached." : `${failed} could not be reached.`);
  if (failed && here?.kind === "stale") {
    parts.push(failed === 1 ? "Turn push on again here." : "Turn push on again here, and in each of the others that still fails in a few minutes.");
  } else if (failed) {
    parts.push(`Try again in a few minutes; if it still fails, turn push off and on again in ${failed === 1 ? "that browser" : "those browsers"}.`);
  }
  return parts.join(" ");
}

/** The id the host gives the browser with `endpoint`: the first 16 bytes of its SHA-256, hex. */
export async function idOf(endpoint: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(endpoint));
  return [...new Uint8Array(digest)]
    .slice(0, 16)
    .map((b) => b.toString(16).padStart(2, "0"))
    .join("");
}

/** A base64url key as the bytes `applicationServerKey` takes. */
export function keyBytes(key: string): Uint8Array<ArrayBuffer> {
  const base64 = key.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(key.length / 4) * 4, "=");
  const text = atob(base64);
  const bytes = new Uint8Array(new ArrayBuffer(text.length));
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
  return bytes;
}
