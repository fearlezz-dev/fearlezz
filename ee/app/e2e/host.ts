// A stand in for the proof host, so a page shows a state it is told: the live connection sends
// one message and stays open, the API answers who looks, the grant points at files this file
// serves, and the clock stands still, so every still of a state comes out the same.

import type { Page } from "@playwright/test";
import type { Admin, Checked } from "../src/admin";
import type { Showcase } from "../src/Landing";
import type { Push } from "../src/push";
import type { Settings } from "../src/settings";
import type { Health, Home, Listing, Live, Viewer } from "../src/proof";
import type { BoardMessage } from "../src/space";
import type { Detail, Recent, StatusAnswer, Tree } from "../src/track";

/** The moment every page is shown at, in seconds since the epoch. */
export const NOW = 1_795_000_000;

/** A run's files by their path in its proof bundle. */
export type Files = Record<string, { type: string; body: string | Buffer }>;

/** What a page is shown: the first message of its live connection (none keeps it connecting),
 * or a close that says the page is gone; who looks; and the files a run's pictures load from:
 * `files` for every run, or a run's own under `runFiles`, granted in a folder of its own. */
export type World = {
  live?: Live | Listing | BoardMessage;
  /** Works a page reads once without its live connection, by their page's path. */
  works?: Record<string, Live>;
  /** The repository's stored health, which a repository page reads. */
  health?: Health;
  /** What the home page is told: a signed in person's home, or nobody signed in. */
  home?: Home | "signed-out";
  /** What the landing page shows of the host's own proof; its pictures load from `files`
   * under `showcase/` when its `files` is `/files`. None answers 404, as a host that shows nothing. */
  landing?: Showcase;
  gone?: string;
  viewer?: Viewer;
  /** What a repository page's admin section is told; none is a person not signed in. */
  admin?: Admin;
  /** A signed in person's own settings; none answers that they must sign in. */
  settings?: Settings;
  /** The person's browsers and which kinds push; none answers that they must sign in. */
  push?: Push;
  /** The endpoint this browser's push subscription has, when push is on here. */
  pushHere?: string;
  /** What Check again answers; none says the host is still asking GitHub. */
  checked?: Checked;
  files?: Files;
  runFiles?: Record<string, Files>;
  /** The person's space as `/api/track/v1` answers it: the efforts' tree, each effort in full by
   * id, what a status request of a session (by its id) answers, and what an answer to a wait (by
   * its id) gets; an answer not named is taken. */
  track?: {
    tree?: Tree;
    /** Recent over each window, by its days. */
    recent?: Record<number, Recent>;
    efforts?: Record<number, Detail>;
    status?: Record<string, StatusAnswer>;
    answers?: Record<number, { status: number; json: unknown }>;
  };
};

/** The page's live connection, to send it more as the host would. */
export type Socket = { send: (message: unknown) => void };

/** Opens `path` against a host that answers as `world` says, and waits until it settles. */
export async function show(page: Page, path: string, world: World): Promise<void> {
  await serve(page, world);
  await page.goto(path);
  await settled(page, !!world.files, connecting(world));
}

/** Whether a page shown `world` keeps waiting for the host on purpose: its live connection
 * sends nothing, so the page says it is connecting for as long as it is shown. */
export function connecting(world: World): boolean {
  return !world.live && !world.gone && !world.home;
}

/** Answers `page` as a host that `world` describes, before it opens anything: the live
 * connection sends the world's first message, then whatever is sent through what it returns. */
export async function serve(page: Page, world: World): Promise<Socket> {
  let open: { send: (text: string) => void } | undefined;
  const waiting: string[] = [];
  await page.clock.setFixedTime(NOW * 1000);
  if (world.pushHere) await pushIn(page, world.pushHere, true);
  await page.routeWebSocket(/\/live\//, (socket) => {
    if (world.gone) {
      socket.close({ code: 1008, reason: world.gone });
      return;
    }
    if (world.live) socket.send(JSON.stringify(world.live));
    open = socket;
    for (const text of waiting.splice(0)) socket.send(text);
  });
  // A page reads a work once over HTTP at the same path its live connection would open.
  await page.route("**/live/**", (route) => {
    const path = new URL(route.request().url()).pathname.slice("/live".length);
    const work = world.works?.[decodeURIComponent(path)];
    return work ? route.fulfill({ json: work }) : route.fulfill({ status: 404, json: { error: "not in this world" } });
  });
  await page.route("**/api/track/v1/**", (route) => {
    const url = new URL(route.request().url());
    const path = url.pathname.slice("/api/track/v1/".length).split("/");
    const track = world.track ?? {};
    if (path[0] === "recent") {
      const recent = track.recent?.[Number(url.searchParams.get("days"))];
      return recent ? route.fulfill({ json: recent }) : route.fulfill({ status: 401, json: { error: "sign in first" } });
    }
    if (path[0] === "efforts" && path.length === 1) return track.tree ? route.fulfill({ json: track.tree }) : route.fulfill({ status: 401, json: { error: "sign in first" } });
    if (path[0] === "efforts" && path.length === 2) {
      const effort = track.efforts?.[Number(path[1])];
      return effort ? route.fulfill({ json: effort }) : route.fulfill({ status: 404, json: { error: "no such effort" } });
    }
    if (path[0] === "waits" && path[2] === "answer") {
      const answer = track.answers?.[Number(path[1])];
      return answer ? route.fulfill({ status: answer.status, json: answer.json }) : route.fulfill({ json: { id: Number(path[1]) } });
    }
    if (path[0] === "status") {
      const asked = route.request().postDataJSON() as { session: { id: string } };
      return route.fulfill({ json: track.status?.[asked.session.id] ?? { status: "delivered" } });
    }
    if (path[0] === "full-send") return route.fulfill({ json: { full_send: null, closed: [] } });
    if (path[0] === "push") {
      if (path.length === 1) return world.push ? route.fulfill({ json: world.push }) : route.fulfill({ status: 401, json: { error: "sign in first" } });
      if (path[1] === "key") return route.fulfill({ json: { key: "BHOSTKEY" } });
      if (path[1] === "browsers" && path.length === 2) return route.fulfill({ json: { id: "new", name: "Chrome", platform: "Linux", added: NOW * 1000 } });
      if (path[1] === "browsers" && path[3] === "off") return route.fulfill({ json: { off: path[2] } });
      if (path[1] === "preferences") return route.fulfill({ json: route.request().postDataJSON() });
      if (path[1] === "test") return route.fulfill({ json: { sent: world.push?.browsers.length ?? 0, gone: 0, failed: 0 } });
    }
    return route.fulfill({ status: 404, json: { error: "not in this world" } });
  });
  await page.route("**/api/v2/**", (route) => {
    const url = new URL(route.request().url());
    if (url.pathname === "/api/v2/home") {
      if (!world.home || world.home === "signed-out") return route.fulfill({ status: 401, json: { error: "sign in to see what waits for you" } });
      return route.fulfill({ json: world.home });
    }
    if (url.pathname === "/api/v2/landing") return world.landing ? route.fulfill({ json: world.landing }) : route.fulfill({ status: 404, json: { error: "not found" } });
    if (url.pathname.startsWith("/api/v2/health/")) return world.health ? route.fulfill({ json: world.health }) : route.fulfill({ status: 404, json: { error: "not found" } });
    if (url.pathname.startsWith("/api/v2/viewer/")) return route.fulfill({ json: world.viewer ?? { login: null } });
    if (url.pathname.endsWith("/grant")) {
      const run = decodeURIComponent(url.pathname.split("/").at(-2) ?? "");
      return route.fulfill({ json: { files: world.runFiles?.[run] ? `/files/${run}/` : "/files/", expires: NOW + 3600 } });
    }
    if (url.pathname === "/api/v2/shares") return route.fulfill({ json: { shares: [] } });
    if (url.pathname.startsWith("/api/v2/admin/")) return world.admin ? route.fulfill({ json: world.admin }) : route.fulfill({ status: 401, json: { error: "sign in first" } });
    if (url.pathname === "/api/v2/check") return route.fulfill({ status: world.checked?.checked ? 200 : 202, json: world.checked ?? { checked: false } });
    if (url.pathname === "/api/v2/owed/send") return route.fulfill({ status: 202, json: { works: 1 } });
    if (url.pathname === "/api/v2/settings") return world.settings ? route.fulfill({ json: world.settings }) : route.fulfill({ status: 401, json: { error: "sign in first" } });
    if (url.pathname === "/api/v2/settings/sign-out") return route.fulfill({ json: { ended: 1 } });
    // A verdict is taken; the page then waits for the live event that carries it.
    if (url.pathname.endsWith("/verdicts") || url.pathname.endsWith("/notes")) return route.fulfill({ json: {} });
    return route.fulfill({ status: 404, json: { error: "not in this world" } });
  });
  // Signing out leaves the page: the host ends the session and sends the browser on. The world
  // ends there with a page that loads nothing, so a test never boots the app a second time from
  // the dev server, whose requests would still wait on these routes when the test closes.
  await page.route(
    (url) => url.pathname === "/logout",
    (route) => route.fulfill({ contentType: "text/html", body: "<!doctype html><title>Signed out</title>" }),
  );
  // An owner's avatar, as GitHub would serve one: a square of a colour its login picks.
  await page.route("https://avatars.githubusercontent.com/**", (route) => {
    const owner = decodeURIComponent(new URL(route.request().url()).pathname.slice(1));
    const hue = [...owner].reduce((n, c) => n + c.charCodeAt(0), 0) % 360;
    const body = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><rect width="40" height="40" fill="hsl(${hue} 55% 45%)"/><circle cx="20" cy="16" r="7" fill="hsl(${hue} 60% 85%)"/><rect x="8" y="26" width="24" height="14" rx="7" fill="hsl(${hue} 60% 85%)"/></svg>`;
    return route.fulfill({ contentType: "image/svg+xml", body });
  });
  // The files origin's paths only: the page's own fonts load from a folder named `files` too.
  await page.route((url) => url.pathname.startsWith("/files/"), (route) => {
    const path = decodeURIComponent(new URL(route.request().url()).pathname.slice("/files/".length));
    const [run, ...rest] = path.split("/");
    const file = world.runFiles?.[run!]?.[rest.join("/")] ?? world.files?.[path];
    if (!file) return route.fulfill({ status: 404 });
    // A range, as the files origin answers it (ee/host/src/files.rs): a browser seeks a film
    // only in one whose origin does.
    const body = typeof file.body === "string" ? Buffer.from(file.body) : file.body;
    const range = /^bytes=(\d+)-(\d*)$/.exec(route.request().headers()["range"] ?? "");
    if (!range) return route.fulfill({ contentType: file.type, body, headers: { "Accept-Ranges": "bytes" } });
    const from = Number(range[1]);
    const to = Math.min(range[2] ? Number(range[2]) : body.length - 1, body.length - 1);
    return route.fulfill({
      status: 206,
      contentType: file.type,
      body: body.subarray(from, to + 1),
      headers: { "Accept-Ranges": "bytes", "Content-Range": `bytes ${from}-${to}/${body.length}` },
    });
  });
  return {
    send: (message) => {
      const text = JSON.stringify(message);
      if (open) open.send(text);
      else waiting.push(text);
    },
  };
}

/** Waits until the page drew what it was told: its fonts, for a run with pictures every picture
 * it shows loaded from the files, and nothing it works on itself still busy (`aria-busy`, such
 * as comparing a picture with its look), unless it is `connecting` to the host on purpose. A
 * still taken sooner catches whichever of those happened to finish first. */
export async function settled(page: Page, pictures: boolean, connecting = false): Promise<void> {
  await page.locator("main > *").first().waitFor();
  if (pictures) await page.locator('img[src^="/files/"]').first().waitFor();
  // A lazy thumbnail below the fold would never load, yet a still of the whole page shows it.
  await page.waitForFunction(() =>
    [...document.images].every((i) => {
      i.loading = "eager";
      return i.complete;
    }),
  );
  await page.evaluate(() => document.fonts.ready);
  if (!connecting) await page.waitForFunction(() => document.querySelector('[aria-busy="true"]') === null);
}

/** Waits until the picture on the review's stage is loaded and drawn, as a person sees it before
 * they say it looks right. */
export async function onScreen(page: Page): Promise<void> {
  await page.waitForFunction(() => {
    const stage = document.querySelector("[data-stage]");
    const loaded = (e: HTMLImageElement | HTMLVideoElement) => (e instanceof HTMLImageElement ? e.complete : e.readyState >= HTMLMediaElement.HAVE_CURRENT_DATA);
    return !!stage && [...stage.querySelectorAll<HTMLImageElement | HTMLVideoElement>("img, video")].every(loaded);
  });
  await page.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => done())))));
}

/** Picks a picture of the review by its key, as a person would: on a phone the sheet index is
 * pulled up from the bottom first, and closes once a picture is picked. */
export async function pick(page: Page, key: string): Promise<void> {
  const shown = page.locator(`[data-picture="${key}"]`);
  if (!(await shown.isVisible())) await page.locator("[data-open-index]").click();
  await shown.click();
}

/** Pulls up the sheet index on a phone, where it waits in a sheet at the bottom; elsewhere it
 * is always shown. */
export async function openIndex(page: Page): Promise<void> {
  const handle = page.locator("[data-open-index]");
  if ((await handle.isVisible()) && (await handle.getAttribute("aria-expanded")) !== "true") await handle.click();
}

/** Stands in for this browser's push: a service worker whose subscription has `endpoint`, there
 * from the start when `subscribed`, else made when the page subscribes; notifications allowed. */
export async function pushIn(page: Page, endpoint: string, subscribed: boolean): Promise<void> {
  await page.addInitScript(
    ({ endpoint, subscribed }) => {
      let held = subscribed;
      const subscription = {
        endpoint,
        toJSON: () => ({ endpoint, expirationTime: null, keys: { p256dh: "BPHONE", auth: "AUTH" } }),
        unsubscribe: async () => {
          held = false;
          return true;
        },
      };
      const registration = {
        pushManager: {
          getSubscription: async () => (held ? subscription : null),
          subscribe: async () => {
            held = true;
            return subscription;
          },
        },
      };
      Object.defineProperty(navigator, "serviceWorker", {
        configurable: true,
        value: { getRegistration: async () => registration, register: async () => registration, ready: Promise.resolve(registration) },
      });
      Object.defineProperty(Notification, "permission", { configurable: true, get: () => "granted" });
      Notification.requestPermission = async () => "granted";
    },
    { endpoint, subscribed },
  );
}
