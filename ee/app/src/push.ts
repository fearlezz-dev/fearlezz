// Browser push, as the settings page shows it (`GET /api/track/v1/push`): the browsers push is
// on in and which kinds of ask push. What a push says is the host's (ee/host/src/push.rs); the
// service worker that shows it is ee/app/public/sw.js.

import { agoShort } from "./admin";
import type { WaitKind } from "./track";

/** A browser push is on in: its id (the start of the SHA-256 of its endpoint), its name and
 * platform as its User-Agent said, and when push was turned on in it (milliseconds). */
export type Browser = { id: string; name: string; platform: string; added: number };

/** What the host answers: the browsers, and the kinds of ask that do not push. */
export type Push = { browsers: Browser[]; off: WaitKind[] };

/** Every kind of ask, in the order the table lists them, with what it is called and when it
 * pushes. */
export const KINDS: { kind: WaitKind; name: string; when: string }[] = [
  { kind: "merge", name: "Merge", when: "its proof passed and every picture looks right" },
  { kind: "look", name: "Look", when: "a picture changed and waits for your look" },
  { kind: "accept", name: "Accept", when: "a change weakens the proof and waits for an admin" },
  { kind: "question", name: "Answer", when: "an agent asks you a question" },
  { kind: "permission", name: "Permission", when: "an agent asks to run something" },
  { kind: "by_hand", name: "Stuck", when: "a review stayed stuck after the host looked again" },
  { kind: "full_send", name: "Full send", when: "an agent asks to go on by itself" },
];

/** A browser's row after its name: its platform and when push was turned on in it,
 * `Linux · added 3 days ago`. */
export function browserWords(browser: Browser, nowMs: number): string {
  return `${browser.platform} · added ${agoShort(Math.max(0, Math.round((nowMs - browser.added) / 1000)))}`;
}

/** The kinds that push once `kind` is set `on`, as the host keeps them: the ones turned off. */
export function toggled(off: readonly WaitKind[], kind: WaitKind, on: boolean): WaitKind[] {
  const rest = off.filter((k) => k !== kind);
  return on ? rest : [...rest, kind];
}

/** What this browser can do about push: push already (`on`), turn it on (`off`), or why not. */
export type Here =
  | { kind: "on"; id: string }
  | { kind: "off" }
  | { kind: "blocked" }
  | { kind: "home-screen" }
  | { kind: "unsupported" }
  | { kind: "host-off" };

/** What a browser that cannot push is told instead of the button. */
export function whyNot(here: Here): string | undefined {
  switch (here.kind) {
    case "blocked":
      return "Notifications are blocked for this site. Allow them in this browser's site settings, then turn push on here.";
    case "home-screen":
      return "On an iPhone or iPad, push works from the home screen: tap Share, then Add to Home Screen, open Fearlezz there and turn push on.";
    case "unsupported":
      return "This browser cannot take pushes.";
    case "host-off":
      return "This host does not push yet: its VAPID key is not set.";
    default:
      return undefined;
  }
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
