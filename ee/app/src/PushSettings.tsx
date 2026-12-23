// Browser push on the settings page: the browsers push is on in, with Turn on push here (P),
// Turn off per browser and Send a test (T); which kinds of ask push; and how a push looks. What
// this browser can do is read from its own service worker and permission; the rest from the host
// (`GET /api/v2/push`).

import { For, Match, Show, Switch, createResource, createSignal, onCleanup, onMount } from "solid-js";
import { post } from "./api";
import { Button } from "./parts/Button";
import { Card, Inner } from "./parts/Card";
import { CheckBox } from "./parts/CheckBox";
import { Mark } from "./parts/Mark";
import { type Browser, type Here, KINDS, type Push, browserWords, idOf, keyBytes, toggled, whyNot } from "./push";
import { paletteOpen, typing } from "./shell/Palette";
import type { AskKind } from "./proof";

/** The host's public key, or null when it does not push. */
async function keyOf(): Promise<string | null> {
  const answer = await fetch("/api/v2/push/key");
  if (answer.status === 404) return null;
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return ((await answer.json()) as { key: string }).key;
}

async function pushOf(): Promise<Push> {
  const answer = await fetch("/api/v2/push", { credentials: "same-origin" });
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return (await answer.json()) as Push;
}

const apple = () => /iPhone|iPad/.test(navigator.userAgent);

/** What this browser can do about push, given the browsers the host pushes to. */
async function hereOf(push: Push, key: string | null): Promise<Here> {
  if (key == null) return { kind: "host-off" };
  if (!("serviceWorker" in navigator) || !("PushManager" in window) || !("Notification" in window)) {
    return apple() ? { kind: "home-screen" } : { kind: "unsupported" };
  }
  if (Notification.permission === "denied") return { kind: "blocked" };
  const registration = await navigator.serviceWorker.getRegistration("/");
  const subscription = await registration?.pushManager.getSubscription();
  if (subscription) {
    const id = await idOf(subscription.endpoint);
    if (push.browsers.some((b) => b.id === id)) return { kind: "on", id };
  }
  return { kind: "off" };
}

/** Whether `subscription` was made with the host's key `key`: one made with a key the host no
 * longer has takes no push. */
function madeWith(subscription: PushSubscription, key: string): boolean {
  const had = subscription.options.applicationServerKey;
  if (!had) return false;
  const mine = keyBytes(key);
  const theirs = new Uint8Array(had);
  return theirs.length === mine.length && theirs.every((b, i) => b === mine[i]);
}

/** Turns push on in this browser: asks to show notifications, subscribes with the host's key
 * (anew when the one it has was made with another) and hands the host the subscription. */
async function turnOn(key: string): Promise<string | undefined> {
  const permission = await Notification.requestPermission();
  if (permission !== "granted") return "Notifications were not allowed, so this browser cannot show a push.";
  const registration = await navigator.serviceWorker.register("/sw.js", { scope: "/" });
  await navigator.serviceWorker.ready;
  let subscription = await registration.pushManager.getSubscription();
  if (subscription && !madeWith(subscription, key)) {
    await subscription.unsubscribe();
    subscription = null;
  }
  subscription ??= await registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: keyBytes(key) });
  const said = await post("/api/v2/push/browsers", subscription.toJSON());
  return said.ok ? undefined : said.error;
}

/** Turns push off in this browser itself too, so it stops taking pushes at all. */
async function forgetHere(): Promise<void> {
  const registration = await navigator.serviceWorker.getRegistration("/");
  await (await registration?.pushManager.getSubscription())?.unsubscribe();
}

/** The push state the settings page's push cards share, with what each can do; P and T are
 * bound once, for the page. */
export function pushState(onError: (error: string) => void) {
  const props = { onError };
  const [key] = createResource(keyOf);
  const [push, { refetch, mutate }] = createResource(pushOf);
  const [here, { refetch: recheck }] = createResource(
    () => (push() && key.state === "ready" ? { push: push()!, key: key() ?? null } : undefined),
    ({ push, key }) => hereOf(push, key),
  );
  const [busy, setBusy] = createSignal("");
  const [said, setSaid] = createSignal("");
  const nowMs = () => Date.now();

  const on = async () => {
    const k = key();
    if (busy() || here()?.kind !== "off" || !k) return;
    setBusy("on");
    const error = await turnOn(k).catch((e: unknown) => `Push could not be turned on: ${e instanceof Error ? e.message : String(e)}`);
    setBusy("");
    props.onError(error ?? "");
    await refetch();
    recheck();
  };
  const off = async (browser: Browser) => {
    setBusy(browser.id);
    const mine = here()?.kind === "on" && (here() as { id: string }).id === browser.id;
    if (mine) await forgetHere().catch(() => {});
    const said = await post(`/api/v2/push/browsers/${browser.id}/off`, {});
    setBusy("");
    props.onError(said.ok ? "" : said.error);
    await refetch();
    recheck();
  };
  const test = async () => {
    if (busy() || !push()?.browsers.length) return;
    setBusy("test");
    const answer = await post<{ sent: number; gone: number; failed: number }>("/api/v2/push/test", {});
    setBusy("");
    if (!answer.ok) return props.onError(answer.error);
    props.onError("");
    const { sent, gone, failed } = answer.answer;
    const parts = [sent === 1 ? "Sent to 1 browser." : `Sent to ${sent} browsers.`];
    if (gone) parts.push(gone === 1 ? "1 had turned push off and is gone." : `${gone} had turned push off and are gone.`);
    if (failed) parts.push(failed === 1 ? "1 could not be reached." : `${failed} could not be reached.`);
    setSaid(parts.join(" "));
    if (gone) refetch();
  };
  const choose = async (kind: AskKind, value: boolean) => {
    const before = push();
    if (!before) return;
    const next = toggled(before.off, kind, value);
    mutate({ ...before, off: next });
    const answer = await post("/api/v2/push/preferences", { off: next });
    props.onError(answer.ok ? "" : answer.error);
    if (!answer.ok) mutate(before);
  };

  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      if (e.key === "p" || e.key === "P") {
        if (here()?.kind !== "off") return;
        e.preventDefault();
        void on();
      } else if (e.key === "t" || e.key === "T") {
        if (!push()?.browsers.length) return;
        e.preventDefault();
        void test();
      }
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });

  const thisOne = (b: Browser) => here()?.kind === "on" && (here() as { id: string }).id === b.id;
  return { push, here, busy, said, nowMs, on, off, test, choose, thisOne };
}

export type PushState = ReturnType<typeof pushState>;

/** The browsers push is on in, with Turn on push here, Turn off and Send a test. */
export function PushBrowsers(props: { state: PushState }) {
  const { push, here, busy, said, nowMs, on, off, test, thisOne } = props.state;
  return (
      <section class="st-push" id="push" data-push>
        <Card level="normal" title="Push to your browsers" count={<code>/notify</code>}>
          <Switch>
            <Match when={push.error}>
              <p class="st-empty">Your browsers could not be loaded.</p>
            </Match>
            <Match when={push()}>
              {(p) => (
                <>
                  <Show
                    when={p().browsers.length > 0}
                    fallback={
                      <p class="st-empty" data-no-browsers>
                        Push tells you here, at once, when a pull request starts to wait for you: once each, and gone again when it is handled. Only what needs you, never what merely happened.
                      </p>
                    }
                  >
                    <ul class="st-rows">
                      <For each={p().browsers}>
                        {(browser) => (
                          <li class="st-row" data-browser={browser.id}>
                            <span class="st-what">
                              <b>{browser.name}</b>
                              <Show when={thisOne(browser)}>
                                <Mark level="quiet" seed={`here ${browser.id}`}>
                                  this one
                                </Mark>
                              </Show>
                            </span>
                            <span class="st-soft">{browserWords(browser, nowMs())}</span>
                            <Button kind="text" disabled={busy() === browser.id} onClick={() => void off(browser)} data-turn-off>
                              Turn off
                            </Button>
                          </li>
                        )}
                      </For>
                    </ul>
                    <p class="st-note" data-phone-note>
                      For your phone: add this page to its home screen, open it there, and turn push on.
                    </p>
                  </Show>
                  <Show when={here() && whyNot(here()!)}>{(why) => <p class="st-note st-why" data-why>{why()}</p>}</Show>
                  <Show when={said()}>
                    <p class="st-note" role="status" data-test-said>
                      {said()}
                    </p>
                  </Show>
                  <span class="st-act st-acts">
                    <Show when={here()?.kind === "off"}>
                      <Button kind="filled" keyHint="P" disabled={busy() === "on"} onClick={() => void on()} data-turn-on>
                        Turn on push here
                      </Button>
                    </Show>
                    <Show when={p().browsers.length > 0}>
                      <Button kind="outline" keyHint="T" disabled={busy() === "test"} onClick={() => void test()} data-send-test>
                        Send a test
                      </Button>
                    </Show>
                  </span>
                </>
              )}
            </Match>
          </Switch>
        </Card>
      </section>
  );
}

/** Which kinds of ask push, a drawn box each. */
export function WhatPushes(props: { state: PushState }) {
  const { push, choose } = props.state;
  return (
      <section class="st-what-pushes" data-what-pushes>
        <Card level="normal" title="What pushes" count={<span class="st-soft">only what needs you</span>}>
          <table class="st-table st-kinds">
            <tbody>
              <For each={KINDS}>
                {(row) => (
                  <tr data-kind={row.kind}>
                    <td>
                      <CheckBox
                        checked={!(push()?.off ?? []).includes(row.kind)}
                        disabled={!push()}
                        onChange={(value) => void choose(row.kind, value)}
                        seed={`kind ${row.kind}`}
                        aria-label={`Push for ${row.name}`}
                      >
                        {""}
                      </CheckBox>
                    </td>
                    <th scope="row">
                      {row.name}
                      <span class="st-when">{row.when}</span>
                    </th>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </Card>
      </section>
  );
}

/** How a push looks, drawn as a browser shows one. */
export function PushLooks() {
  return (
      <section class="st-looks" data-push-looks>
        <Card level="quiet" title="How a push looks">
          <div class="st-looks-in">
            <Inner>
              <div class="st-toast" data-toast="ask">
                <span class="st-toast-head">Fearlezz</span>
                <b>Merge “Settings and admin”?</b>
                <span>fearlezz-dev/fearlezz #137 · Checks passed.</span>
                <span class="st-toast-actions">
                  <span>Open</span>
                  <span>Later</span>
                </span>
              </div>
            </Inner>
            <p class="st-note">Open goes straight to the pull request. There is one push per pull request, and it goes away by itself once nothing there waits for you. In Safari and on an iPhone it stays until you open it.</p>
          </div>
        </Card>
      </section>
  );
}

