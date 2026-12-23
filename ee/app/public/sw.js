// The proof host's service worker, served at /sw.js so its scope is the whole app: it shows
// what the host pushes (ee/host/src/push.rs). A push is JSON: `show` a notification (its title,
// body, tag and where Open leads), or `close` the one with a tag, since what it said no longer
// waits for the person. A later notification with the same tag replaces the earlier one, and
// sounds again only when it says `alert`: something new waits.

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(self.clients.claim()));

self.addEventListener("push", (event) => {
  let message;
  try {
    message = event.data ? event.data.json() : undefined;
  } catch {
    message = undefined;
  }
  if (!message) return;
  event.waitUntil(handle(message));
});

async function handle(message) {
  if (message.kind === "close") {
    for (const shown of await self.registration.getNotifications({ tag: message.tag })) shown.close();
    return;
  }
  if (message.kind !== "show") return;
  const actions = [{ action: "open", title: "Open" }];
  if (message.later) actions.push({ action: "later", title: "Later" });
  await self.registration.showNotification(message.title, {
    body: message.body,
    tag: message.tag,
    renotify: message.alert,
    data: { url: message.url },
    actions,
  });
}

// Open, or the notification itself, leads to where it says, in a window of the app that is
// already open when there is one; Later only closes it.
self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  if (event.action === "later") return;
  const url = new URL(event.notification.data?.url ?? "/", self.location.origin).href;
  event.waitUntil(open(url));
});

async function open(url) {
  const windows = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
  const near = windows.find((w) => new URL(w.url).origin === self.location.origin);
  if (near) {
    await near.focus();
    // A window this worker does not control (a hard reload) cannot be sent elsewhere.
    const went = await near.navigate(url).catch(() => null);
    if (went) return went;
  }
  return self.clients.openWindow(url);
}

// A browser may end or renew a subscription by itself: subscribe again with the host's key and
// hand the host the new one; the old one answers 410 and is forgotten.
self.addEventListener("pushsubscriptionchange", (event) => {
  event.waitUntil(resubscribe(event.oldSubscription?.options.applicationServerKey));
});

async function resubscribe(had) {
  let key = had;
  if (!key) {
    const answer = await fetch("/api/v2/push/key");
    if (!answer.ok) return;
    const text = (await answer.json()).key.replace(/-/g, "+").replace(/_/g, "/");
    key = Uint8Array.from(atob(text + "=".repeat((4 - (text.length % 4)) % 4)), (c) => c.charCodeAt(0));
  }
  const subscription = await self.registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
  await fetch("/api/v2/push/browsers", {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(subscription.toJSON()),
  });
}
