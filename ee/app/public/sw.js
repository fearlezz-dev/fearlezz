// The proof host's service worker, served at /sw.js so its scope is the whole app: it shows
// what the host pushes (ee/host/src/push.rs). A push is JSON: `show` a notification (its title,
// body, tag and where Open leads), or `close` the one with a tag, since what it said no longer
// waits for the person. A later notification with the same tag replaces the earlier one.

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
    renotify: true,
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
    return near.navigate(url);
  }
  return self.clients.openWindow(url);
}
