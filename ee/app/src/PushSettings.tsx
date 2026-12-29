// Browser push on the settings page: the browsers push is on in, with Turn on push here (P),
// Turn off per browser and Send a test (T); which kinds of ask push; and how a push looks. What
// this browser can do is read from its own service worker and permission; the rest from the host
// (`GET /api/v2/push`).

import { For, Match, Show, Switch, createEffect, createResource, createSignal, onCleanup, onMount } from "solid-js";
import { type Said, isGone, post, signedOut } from "./api";
import { keepFocus } from "./keepFocus";
import { Button } from "./parts/Button";
import { Card, Inner } from "./parts/Card";
import { CheckBox } from "./parts/CheckBox";
import { Mark } from "./parts/Mark";
import { type Browser, type Here, KINDS, type Push, type Tested, browserWords, idOf, keyBytes, testWords, toggled, whyNot } from "./push";
import { retrying } from "./retrying";
import { sentence } from "./words";
import { paletteOpen, typing } from "./shell/Palette";
import { until } from "./until";
import type { AskKind } from "./proof";
import { turnsIn } from "./turns";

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

/** What this browser can do about push, given the `browsers` the host pushes to. A browser that
 * will not even say, as some do in a private window, cannot. */
const hereOf = (browsers: Browser[], key: string | null): Promise<Here> => askHere(browsers, key).catch(() => ({ kind: "unsupported" }));

async function askHere(browsers: Browser[], key: string | null): Promise<Here> {
  if (key == null) return { kind: "host-off" };
  if (!("serviceWorker" in navigator) || !("PushManager" in window) || !("Notification" in window)) {
    return apple() ? { kind: "home-screen" } : { kind: "unsupported" };
  }
  if (Notification.permission === "denied") return { kind: "blocked" };
  const registration = await navigator.serviceWorker.getRegistration("/");
  const subscription = await registration?.pushManager.getSubscription();
  if (subscription) {
    const id = await idOf(subscription.endpoint);
    if (browsers.some((b) => b.id === id)) return { kind: madeWithAnother(subscription, key) ? "stale" : "on", id };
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

/** Asks the person whether this browser may show notifications. */
const mayShow = async () => Notification.requestPermission();

/** Turns push on in this browser, which may show notifications: subscribes with the host's key
 * (anew when the one it has was made with another) and hands the host the subscription. Subscribed
 * anew a browser has another id, so the host first forgets the one it had (`old`), which never
 * takes a push again. What the host said. */
async function turnOn(key: string, old: string | undefined): Promise<Said<Browser>> {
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

const NOT_ON: Said<never> = { ok: false, error: "this browser could not turn push on; try again" };
const NOT_ALLOWED: Said<never> = { ok: false, error: "this browser was not allowed to show notifications; turn push on again and choose Allow" };

/** Turns push off in this browser itself too, so it stops taking pushes at all. */
async function forgetHere(): Promise<void> {
  const registration = await navigator.serviceWorker.getRegistration("/");
  await (await registration?.pushManager.getSubscription())?.unsubscribe();
}

/** A kind of ask the person ticked, or unticked, to push. */
type Tick = { kind: AskKind; value: boolean };

/** The push state the settings page's push cards share, with what each can do; P and T are
 * bound once, for the page. `onSignedOut` hears that the sign in ended, from a write or from
 * Try again. */
export function pushState(onSignedOut: () => void) {
  const [key, { refetch: rekey }] = createResource(keyOf);
  // The kinds that do not push, as the host last said, and the person's ticks it has not answered
  // yet, oldest first. One request is with the host at a time, with every tick that waits by then on
  // top of what it kept, so one it did not keep changes nothing of the next.
  const [kept, setKept] = createSignal<AskKind[]>([]);
  const [ticks, setTicks] = createSignal<Tick[]>([]);
  // How many requests carried ticks, and whether one is with the host now: a list read meanwhile
  // may be from before it.
  let sent = 0;
  let sending = false;
  // How many reads of the list began, and which of them last said what is kept: one that ends after
  // a newer one is from before it too.
  let reads = 0;
  let heard = 0;
  const [asked, { refetch }] = createResource(async (_: true, { value }: { value: Browser[] | undefined }) => {
    const before = sent;
    const during = sending;
    const read = ++reads;
    const said = await pushOf();
    if (!during && sent === before && read > heard) {
      heard = read;
      setKept(said.off);
    }
    // A browser that did not change keeps its row, and so the focus on its button.
    return said.browsers.map((b) => value?.find((had) => had.id === b.id && had.name === b.name && had.platform === b.platform && had.added === b.added) ?? b);
  });
  // A resource that failed throws when it is read, so its cards ask here.
  const browsers = () => (asked.error ? undefined : asked());
  const failed = () => !!(asked.error || key.error);
  /** Whether `kind` pushes, as the person last ticked it. */
  const pushes = (kind: AskKind) => ticks().filter((t) => t.kind === kind).at(-1)?.value ?? !kept().includes(kind);
  let newest: ReturnType<typeof refetch>;
  /** Reads the browsers again: what this read found, or when it failed, what one begun meanwhile
   * did, which is what the page then shows; nothing when that failed too. One that finds the sign in
   * ended says so. */
  const reread = async (): Promise<Browser[] | undefined> => {
    // One asked for just as another began is that one.
    newest = refetch() ?? newest;
    let found: Browser[] | undefined;
    for (let seen; !found && seen !== newest; ) found = (await (seen = newest)) ?? undefined;
    if (asked.error instanceof SignInEnded) onSignedOut();
    return found;
  };
  const [here, { refetch: recheck }] = createResource(
    () => {
      const known = browsers();
      return known && key.state === "ready" ? { browsers: known, key: key() ?? null } : undefined;
    },
    ({ browsers, key }) => hereOf(browsers, key),
  );
  const [busy, setBusy] = createSignal("");
  // While the person is asked whether this browser may show notifications, which some browsers
  // leave open for as long as nobody answers, so nothing else waits for it.
  const [asking, setAsking] = createSignal(false);
  const [said, setSaid] = createSignal("");
  // Why the last write made on each card failed, and whether it `worked` all the same by what the
  // host shows now: one whose answer got lost may have, also once a later read says so.
  type Failed = { why: string; worked: () => boolean };
  const [errors, setErrors] = createSignal<{ browsers?: Failed; kinds?: Failed }>({});
  const errorOn = (card: "browsers" | "kinds") => errors()[card]?.why;
  // One that worked is over for good, whatever a later read says or cannot say.
  createEffect(() => {
    for (const card of ["browsers", "kinds"] as const) {
      if (errors()[card]?.worked()) setErrors((had) => ({ ...had, [card]: undefined }));
    }
  });
  const nowMs = () => Date.now();
  /** Keeps why a write made on `card` failed, for as long as it has not `worked`, or that the host
   * took it. One that worked already leaves what the card says of an earlier one. */
  const settle = (card: "browsers" | "kinds", answer: Said<unknown> | undefined, worked = () => false) => {
    if (answer && signedOut(answer)) onSignedOut();
    if (answer && !answer.ok && worked()) return;
    setErrors((had) => ({ ...had, [card]: !answer || answer.ok ? undefined : { why: sentence(answer.error), worked } }));
  };
  const retry = retrying(() => Promise.all([asked.error ? reread() : undefined, key.error ? rekey() : undefined]), failed);
  /** Asks again for what could not be loaded. What is loaded then shows where a write refused
   * before stands. */
  const again = () => {
    setErrors({});
    return retry.again();
  };
  /** What could not be loaded, or how trying again went. */
  const failedWords = () => retry.went() ?? (browsers() ? "This browser's notifications could not be loaded." : "Your browsers could not be loaded.");
  /** Whether push can be turned on here: for the first time, or again. Not while the browsers are
   * not known, when what this one can do is from before. */
  const canTurnOn = () => !!browsers() && (here()?.kind === "off" || here()?.kind === "stale");

  const on = async () => {
    if (busy() || asking() || !canTurnOn()) return;
    setAsking(true);
    setSaid("");
    settle("browsers", undefined);
    const permission = await mayShow().catch(() => undefined);
    // Another press may be at work since, or have changed what this browser can do.
    await until(() => busy() === "");
    setBusy("on");
    setAsking(false);
    const k = key();
    const before = browsers() ?? (await reread());
    const was = k && before ? await hereOf(before, k) : undefined;
    let answer: Said<Browser> | undefined;
    if (!was) answer = NOT_ON;
    else if (k && permission === "granted" && (was.kind === "off" || was.kind === "stale")) {
      answer = await turnOn(k, was.kind === "stale" ? was.id : undefined).catch(() => NOT_ON);
    } else if (permission === undefined) answer = NOT_ON;
    else if (permission === "default") answer = NOT_ALLOWED;
    const known = await reread();
    // An answer that got lost may have turned it on all the same: then the host lists this browser.
    // Asked anew, since `here` may be asking again just now, as it does when the page is back in
    // front.
    const isOn = !!k && !!known && (await hereOf(known, k)).kind === "on";
    setBusy("");
    // What a Turn off meanwhile came to stands beside it.
    if (answer && !answer.ok && !isOn) settle("browsers", answer, () => !!browsers() && here()?.kind === "on");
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
    const known = await reread();
    // An answer that got lost may have turned it off all the same: then the host lists it no more.
    const without = (list: Browser[] | undefined) => !!list && !list.some((b) => b.id === browser.id);
    const gone = isGone(answer) || without(known);
    if (here && gone) await forgetHere().catch(() => {});
    setBusy("");
    settle("browsers", gone ? undefined : answer, () => without(browsers()));
    await recheck();
  };
  const test = async () => {
    if (busy() || !browsers()?.length) return;
    setBusy("test");
    setSaid("");
    const answer = await post<Tested>("/api/v2/push/test", {});
    setBusy("");
    settle("browsers", answer);
    if (!answer.ok) return;
    setSaid(testWords(answer.answer, here()));
    if (answer.answer.gone) await reread();
  };
  const turns = turnsIn(() => sessionStorage);
  /** Has the host keep `off` as the kinds that do not push; what it keeps then. */
  const prefer = async (off: AskKind[]) => {
    const turn = turns.next();
    const said = await post<Pick<Push, "off">>("/api/v2/push/preferences", { off, turn });
    if (said.ok) turns.took(turn);
    return said;
  };
  /** What the host keeps once it took `ticks` too. */
  const withTicks = (ticks: Tick[]) => ticks.reduce((off, { kind, value }) => toggled(off, kind, value), kept());
  /** Sends the host `ticks`, on top of what it kept. Whether that is known to be kept or not, so the
   * ticks after them can go on. */
  const send = async (ticks: Tick[]): Promise<boolean> => {
    const next = withTicks(ticks);
    sent += 1;
    sending = true;
    const answer = await prefer(next);
    sending = false;
    if (answer.ok) {
      setKept(answer.answer.off ?? next);
      return true;
    }
    // One whose answer got lost, or that the host failed on, may have been kept all the same: then
    // the host says so.
    const known = answer.unsure ? await reread() : browsers();
    settle("kinds", answer, () => !!browsers() && ticks.every(({ kind }) => kept().includes(kind) === next.includes(kind)));
    return !!known && !signedOut(answer);
  };
  // What went out early, as the page was put away. The next request waits for all of it and
  // carries those ticks again, so it has the last word.
  let early: Promise<unknown> = Promise.resolve();
  const earlyDone = async () => {
    for (let seen; seen !== early; ) await (seen = early);
  };
  /** Sends the ticks that wait for the answer to an earlier request at once, since a page put away
   * may end without another word. They are sent again in their turn when it does not. */
  const sendEarly = () => {
    if (ticks().length > underway) early = Promise.all([early, prefer(withTicks(ticks()))]);
  };
  // How many of the ticks are with the host now.
  let underway = 0;
  const choose = async (kind: AskKind, value: boolean) => {
    if (!browsers()) return;
    settle("kinds", undefined);
    setTicks((had) => [...had, { kind, value }]);
    // The first one sends those that come after it too.
    if (ticks().length > 1) return;
    while (ticks().length) {
      await earlyDone();
      const now = ticks();
      underway = now.length;
      const goOn = await send(now);
      underway = 0;
      setTicks((had) => (goOn ? had.slice(now.length) : []));
    }
  };

  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      if (e.key === "p" || e.key === "P") {
        if (!canTurnOn()) return;
        e.preventDefault();
        void keepFocus(on);
      } else if (e.key === "t" || e.key === "T") {
        if (!browsers()?.length) return;
        e.preventDefault();
        void keepFocus(test);
      }
    };
    // Notifications are allowed or blocked outside the page, so a person who comes back to it
    // finds it knows.
    const back = () => void recheck();
    const hidden = () => void (document.visibilityState === "hidden" && sendEarly());
    document.addEventListener("keydown", keys);
    window.addEventListener("focus", back);
    document.addEventListener("visibilitychange", hidden);
    // A page the browser put away and shows again goes on as a new one.
    const shown = (e: PageTransitionEvent) => void (e.persisted && turns.start());
    // What waits goes out once more after this, as the page is hidden for good.
    const leave = () => turns.leave(ticks().length > 0);
    window.addEventListener("pagehide", leave);
    window.addEventListener("pageshow", shown);
    onCleanup(() => {
      document.removeEventListener("keydown", keys);
      window.removeEventListener("focus", back);
      document.removeEventListener("visibilitychange", hidden);
      window.removeEventListener("pagehide", leave);
      window.removeEventListener("pageshow", shown);
    });
  });

  const thisOne = (b: Browser) => {
    const h = here();
    return (h?.kind === "on" || h?.kind === "stale") && h.id === b.id;
  };
  return { browsers, failed, failedWords, again, here, canTurnOn, busy, asking, said, errorOn, nowMs, on, off, test, pushes, choose, thisOne };
}

export type PushState = ReturnType<typeof pushState>;

/** The browsers push is on in, with Turn on push here, Turn off and Send a test. */
export function PushBrowsers(props: { state: PushState }) {
  const { browsers, failed, failedWords, again, here, canTurnOn, busy, asking, said, errorOn, nowMs, on, off, test, thisOne } = props.state;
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
            <Match when={browsers()}>
              {(list) => (
                <>
                  <Show
                    when={list().length > 0}
                    fallback={
                      <p class="st-empty" data-no-browsers>
                        Push tells you here, at once, when a pull request starts to wait for you: once each, and gone again when it is handled. Only what needs you, never what merely happened.
                      </p>
                    }
                  >
                    <ul class="st-rows">
                      <For each={list()}>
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
                      <Button kind="filled" keyHint="P" disabled={busy() !== "" || asking()} onClick={() => void keepFocus(on)} data-turn-on>
                        {here()?.kind === "stale" ? "Turn push on again" : "Turn on push here"}
                      </Button>
                    </Show>
                    <Show when={list().length > 0}>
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
  const { browsers, failed, pushes, choose, errorOn } = props.state;
  return (
      <section class="st-what-pushes" tabindex="-1" aria-label="What pushes" data-what-pushes>
        <Card level="normal" title="What pushes" count={<span class="st-soft">only what needs you</span>}>
          <Refused why={errorOn("kinds")} />
          <Show when={browsers() || !failed()} fallback={<p class="st-empty">What pushes could not be loaded.</p>}>
            <table class="st-table st-kinds">
              <tbody>
                <For each={KINDS}>
                  {(row) => (
                    <tr data-kind={row.kind}>
                      <td>
                        <CheckBox
                          checked={pushes(row.kind)}
                          disabled={!browsers()}
                          onChange={(value) => void keepFocus(() => choose(row.kind, value))}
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

