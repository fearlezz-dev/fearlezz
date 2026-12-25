// Browser push on the settings page: the browsers push is on in, with Turn on push here (P),
// Turn off per browser and Send a test (T); which kinds of ask push; and how a push looks. What
// this browser can do is read from its own service worker and permission; the rest from the host
// (`GET /api/v2/push`).

import { For, Match, Show, Switch, createResource, createSignal, onCleanup, onMount } from "solid-js";
import { type Said, isGone, post, signedOut } from "./api";
import { keepFocus } from "./keepFocus";
import { Button } from "./parts/Button";
import { Card, Inner } from "./parts/Card";
import { CheckBox } from "./parts/CheckBox";
import { Mark } from "./parts/Mark";
import { type Browser, type Here, KINDS, type Push, type Tested, browserWords, idOf, keyBytes, testWords, toggled, whyNot } from "./push";
import { retrying } from "./retrying";
import { sentence } from "./sentence";
import { paletteOpen, typing } from "./shell/Palette";
import type { AskKind } from "./proof";

/** The host's public key, or null when it does not push. */
async function keyOf(): Promise<string | null> {
  const answer = await fetch("/api/v2/push/key");
  if (answer.status === 404) return null;
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return ((await answer.json()) as { key: string }).key;
}

/** The host says nobody is signed in on this page any more. */
class SignInEnded extends Error {}

async function pushOf(): Promise<Push> {
  const answer = await fetch("/api/v2/push", { credentials: "same-origin" });
  if (answer.status === 401) throw new SignInEnded("the sign in ended");
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return (await answer.json()) as Push;
}

const apple = () => /iPhone|iPad/.test(navigator.userAgent);

/** What this browser can do about push, given the browsers the host pushes to. A browser that
 * will not even say, as some do in a private window, cannot. */
const hereOf = (push: Push, key: string | null): Promise<Here> => askHere(push, key).catch(() => ({ kind: "unsupported" }));

async function askHere(push: Push, key: string | null): Promise<Here> {
  if (key == null) return { kind: "host-off" };
  if (!("serviceWorker" in navigator) || !("PushManager" in window) || !("Notification" in window)) {
    return apple() ? { kind: "home-screen" } : { kind: "unsupported" };
  }
  if (Notification.permission === "denied") return { kind: "blocked" };
  const registration = await navigator.serviceWorker.getRegistration("/");
  const subscription = await registration?.pushManager.getSubscription();
  if (subscription) {
    const id = await idOf(subscription.endpoint);
    if (push.browsers.some((b) => b.id === id)) return { kind: madeWithAnother(subscription, key) ? "stale" : "on", id };
  }
  return { kind: "off" };
}

/** Whether `subscription` was made with the host's key `key`, or nothing when its browser does
 * not say: one made with a key the host no longer has takes no push. */
function madeWith(subscription: PushSubscription, key: string): boolean | undefined {
  const had = subscription.options.applicationServerKey;
  if (!had) return undefined;
  const mine = keyBytes(key);
  const theirs = new Uint8Array(had);
  return theirs.length === mine.length && theirs.every((b, i) => b === mine[i]);
}

/** Whether `subscription` is known to be made with another key than the host's. */
const madeWithAnother = (subscription: PushSubscription, key: string) => madeWith(subscription, key) === false;

/** Turns push on in this browser: asks to show notifications, subscribes with the host's key
 * (anew when the one it has was made with another) and hands the host the subscription. Subscribed
 * anew a browser has another id, so the host first forgets the one it had (`old`), which never
 * takes a push again. What the host said, or nothing when the person blocked notifications, which
 * the card then says itself. */
async function turnOn(key: string, old: string | undefined): Promise<Said<Browser> | undefined> {
  const permission = await Notification.requestPermission();
  if (permission === "denied") return undefined;
  if (permission !== "granted") return { ok: false, error: "this browser was not allowed to show notifications; turn push on again and choose Allow" };
  if (old) {
    const forgot = await post(`/api/v2/push/browsers/${old}/off`, {});
    if (!forgot.ok && !isGone(forgot)) return forgot;
  }
  const registration = await navigator.serviceWorker.register("/sw.js", { scope: "/" });
  await navigator.serviceWorker.ready;
  let subscription = await registration.pushManager.getSubscription();
  if (subscription && !madeWith(subscription, key)) {
    await subscription.unsubscribe();
    subscription = null;
  }
  subscription ??= await registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: keyBytes(key) });
  return post<Browser>("/api/v2/push/browsers", subscription.toJSON());
}

/** Turns push off in this browser itself too, so it stops taking pushes at all. */
async function forgetHere(): Promise<void> {
  const registration = await navigator.serviceWorker.getRegistration("/");
  await (await registration?.pushManager.getSubscription())?.unsubscribe();
}

/** The push state the settings page's push cards share, with what each can do; P and T are
 * bound once, for the page. `onSignedOut` hears that the sign in ended, from a write or from
 * Try again. */
export function pushState(onSignedOut: () => void) {
  const [key, { refetch: rekey }] = createResource(keyOf);
  const [asked, { refetch, mutate }] = createResource(pushOf);
  // A resource that failed throws when it is read, so its cards ask here.
  const push = () => (asked.error ? undefined : asked());
  const failed = () => !!(asked.error || key.error);
  /** Reads the browsers again; one that finds the sign in ended says so. */
  const reread = async () => {
    await refetch();
    if (asked.error instanceof SignInEnded) onSignedOut();
  };
  const [here, { refetch: recheck }] = createResource(
    () => {
      const known = push();
      return known && key.state === "ready" ? { push: known, key: key() ?? null } : undefined;
    },
    ({ push, key }) => hereOf(push, key),
  );
  const [busy, setBusy] = createSignal("");
  const [said, setSaid] = createSignal("");
  // Why the last write was refused, on the card it was made on.
  const [error, setError] = createSignal<{ card: "browsers" | "kinds"; why: string }>();
  const nowMs = () => Date.now();
  /** Keeps why the host refused a write made on `card`, or that it took it. */
  const settle = (card: "browsers" | "kinds", answer: Said<unknown> | undefined) => {
    setError(!answer || answer.ok ? undefined : { card, why: sentence(answer.error) });
    if (answer && signedOut(answer)) onSignedOut();
  };
  const errorOn = (card: "browsers" | "kinds") => (error()?.card === card ? error()?.why : undefined);
  const retry = retrying(() => Promise.all([asked.error ? reread() : undefined, key.error ? rekey() : undefined]), failed);
  /** Asks again for what could not be loaded. What is loaded then shows where a write refused
   * before stands. */
  const again = () => {
    setError(undefined);
    return retry.again();
  };
  /** What could not be loaded, or how trying again went. */
  const failedWords = () => retry.went() ?? (push() ? "This browser's notifications could not be loaded." : "Your browsers could not be loaded.");
  /** Whether push can be turned on here: for the first time, or again. Not while the browsers are
   * not known, when what this one can do is from before. */
  const canTurnOn = () => !!push() && (here()?.kind === "off" || here()?.kind === "stale");

  const on = async () => {
    const k = key();
    if (busy() || !canTurnOn() || !k) return;
    const was = here();
    const old = was?.kind === "stale" ? was.id : undefined;
    setBusy("on");
    setSaid("");
    const answer = await turnOn(k, old).catch((): Said<Browser> => ({ ok: false, error: "this browser could not turn push on; try again" }));
    await reread();
    // An answer that got lost may have turned it on all the same: then the host lists this browser.
    // Asked anew, since `here` may be asking again just now, as it does when the page is back in
    // front.
    const known = push();
    const isOn = !!known && (await hereOf(known, k)).kind === "on";
    setBusy("");
    settle("browsers", isOn ? undefined : answer);
    await recheck();
  };
  const off = async (browser: Browser) => {
    // Turning push on may be making this browser's subscription anew just now.
    if (busy()) return;
    setBusy(browser.id);
    const here = thisOne(browser);
    // The host first: a browser that forgot its push while the host kept it would leave a row
    // behind that nothing here turns off.
    const answer = await post(`/api/v2/push/browsers/${browser.id}/off`, {});
    await reread();
    // An answer that got lost may have turned it off all the same: then the host lists it no more.
    const known = push();
    const gone = isGone(answer) || (!!known && !known.browsers.some((b) => b.id === browser.id));
    if (here && gone) await forgetHere().catch(() => {});
    setBusy("");
    settle("browsers", gone ? undefined : answer);
    await recheck();
  };
  const test = async () => {
    if (busy() || !push()?.browsers.length) return;
    setBusy("test");
    setSaid("");
    const answer = await post<Tested>("/api/v2/push/test", {});
    setBusy("");
    settle("browsers", answer);
    if (!answer.ok) return;
    setSaid(testWords(answer.answer));
    if (answer.answer.gone) await reread();
  };
  const choose = async (kind: AskKind, value: boolean) => {
    const before = push();
    if (!before) return;
    const next = toggled(before.off, kind, value);
    mutate({ ...before, off: next });
    const answer = await post("/api/v2/push/preferences", { off: next });
    if (answer.ok) return settle("kinds", answer);
    // One the host refused goes back, and nothing else that changed meanwhile. One whose answer got
    // lost may have been kept all the same: then the host says so.
    const lost = answer.status === undefined;
    if (lost) await reread();
    const known = push();
    if (known && !lost) mutate({ ...known, off: toggled(known.off, kind, !value) });
    const kept = lost && known?.off.includes(kind) === !value;
    settle("kinds", kept ? undefined : answer);
  };

  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      if (e.key === "p" || e.key === "P") {
        if (!canTurnOn()) return;
        e.preventDefault();
        void keepFocus(on);
      } else if (e.key === "t" || e.key === "T") {
        if (!push()?.browsers.length) return;
        e.preventDefault();
        void keepFocus(test);
      }
    };
    // Notifications are allowed or blocked outside the page, so a person who comes back to it
    // finds it knows.
    const back = () => void recheck();
    document.addEventListener("keydown", keys);
    window.addEventListener("focus", back);
    onCleanup(() => {
      document.removeEventListener("keydown", keys);
      window.removeEventListener("focus", back);
    });
  });

  const thisOne = (b: Browser) => {
    const h = here();
    return (h?.kind === "on" || h?.kind === "stale") && h.id === b.id;
  };
  return { push, failed, failedWords, again, here, canTurnOn, busy, said, errorOn, nowMs, on, off, test, choose, thisOne };
}

export type PushState = ReturnType<typeof pushState>;

/** The browsers push is on in, with Turn on push here, Turn off and Send a test. */
export function PushBrowsers(props: { state: PushState }) {
  const { push, failed, failedWords, again, here, canTurnOn, busy, said, errorOn, nowMs, on, off, test, thisOne } = props.state;
  return (
      <section class="st-push" id="push" tabindex="-1" aria-label="Push to your browsers" data-push>
        <Card level="normal" title="Push to your browsers" count={<code>/notify</code>}>
          <Show when={failed()}>
            <p class="st-failed" role="status" data-push-failed>
              {failedWords()}
              <Button kind="text" onClick={() => void keepFocus(again)}>
                Try again
              </Button>
            </p>
          </Show>
          <Switch>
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
                            <Button kind="text" disabled={busy() !== ""} onClick={() => void keepFocus(() => off(browser))} data-turn-off>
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
                  <Refused why={errorOn("browsers")} />
                  <span class="st-act st-acts">
                    <Show when={canTurnOn()}>
                      <Button kind="filled" keyHint="P" disabled={busy() !== ""} onClick={() => void keepFocus(on)} data-turn-on>
                        {here()?.kind === "stale" ? "Turn push on again" : "Turn on push here"}
                      </Button>
                    </Show>
                    <Show when={p().browsers.length > 0}>
                      <Button kind="outline" keyHint="T" disabled={busy() === "test"} onClick={() => void keepFocus(test)} data-send-test>
                        Send a test
                      </Button>
                    </Show>
                  </span>
                </>
              )}
            </Match>
            {/* A write that failed as the browsers did says so without them. */}
            <Match when={failed()}>
              <Refused why={errorOn("browsers")} />
            </Match>
          </Switch>
        </Card>
      </section>
  );
}

/** Why a write was refused, on the card it was made on. */
export function Refused(props: { why: string | undefined }) {
  return (
    <Show when={props.why}>
      <p class="st-error" role="alert">
        {props.why}
      </p>
    </Show>
  );
}

/** Which kinds of ask push, a drawn box each; none while what the person chose is not known. */
export function WhatPushes(props: { state: PushState }) {
  const { push, failed, choose, errorOn } = props.state;
  return (
      <section class="st-what-pushes" data-what-pushes>
        <Card level="normal" title="What pushes" count={<span class="st-soft">only what needs you</span>}>
          <Refused why={errorOn("kinds")} />
          <Show when={push() || !failed()} fallback={<p class="st-empty">What pushes could not be loaded.</p>}>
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
          </Show>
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

