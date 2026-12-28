// Your settings, in the shell: where you are signed in (this browser and each CLI, with when each
// ends) with sign out per CLI and everywhere else, the share links you made with revoke, browser
// push (`PushSettings.tsx`). Only you see it. Its head says so, or the one thing that needs
// mending; what went wrong with a press is said on the card it was made on.

import { For, Match, type ResourceFetcherInfo, Show, Switch, createResource, createSignal, onCleanup } from "solid-js";
import { type Said, isGone, post, signedOut } from "./api";
import { Fill } from "./Ghost";
import { Icon } from "./icons";
import { keepFocus } from "./keepFocus";
import { Button, LinkButton } from "./parts/Button";
import { Card } from "./parts/Card";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { nextStep } from "./push";
import { PushBrowsers, PushLooks, Refused, WhatPushes, pushState } from "./PushSettings";
import { type Settings, cliName, cliWords, sessionEnds, shareWords, shareWork } from "./settings";
import { Frame } from "./shell/Frame";
import { signInEnded } from "./shell/Palette";
import { signInFrom } from "./place";
import { retrying } from "./retrying";
import { sentence } from "./words";
import { signOutHere } from "./signout";
import "./settings.css";

/** What the host answers: the settings, or that the person must sign in first. */
type Read = { kind: "settings"; settings: Settings } | { kind: "signed-out" };

/** What a press signs out: one CLI, or everywhere but here. */
type SignOut = { cli: number } | { others: true };

/** What the host answers now. Asked again to `keep` what the page shows, a read that fails answers
 * that. */
async function settingsOf(_: true, { value, refetching }: ResourceFetcherInfo<Read, "keep">): Promise<Read> {
  if (refetching !== "keep" || !value) return readSettings();
  return readSettings().catch(() => value);
}

async function readSettings(): Promise<Read> {
  const answer = await fetch("/api/v2/settings", { credentials: "same-origin" });
  if (answer.status === 401) {
    signInEnded();
    return { kind: "signed-out" };
  }
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return { kind: "settings", settings: (await answer.json()) as Settings };
}

export function SettingsPage() {
  const [read, { refetch }] = createResource(settingsOf);
  const retry = retrying(async () => refetch(), () => !!read.error);
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 30_000);
  onCleanup(() => clearInterval(tick));
  document.title = "Your settings · Fearlezz";
  // Reading the settings again says that the sign in ended, and leads to a new one.
  const push = pushState(() => {
    signInEnded();
    void refetch();
  });
  const [error, setError] = createSignal<{ card: "signed-in" | "shares"; why: string }>();
  const errorOn = (card: "signed-in" | "shares") => (error()?.card === card ? error()?.why : undefined);
  const [busy, setBusy] = createSignal("");
  /** Keeps why the host refused to end what `card` lists. When it is gone, now or already before,
   * or the sign in here ended, the page is read again; any other refusal leaves it as it stands.
   * One whose answer got lost may have ended it all the same: then what the host lists says
   * whether it is `over`, and the press is never sent again. */
  const settle = async (card: "signed-in" | "shares", said: Said<unknown>, over: (settings: Settings) => boolean) => {
    const listed = !said.ok && said.status === undefined ? await refetch("keep") : undefined;
    setBusy("");
    const gone = isGone(said) || (listed?.kind === "settings" && over(listed.settings));
    setError(said.ok || gone ? undefined : { card, why: sentence(said.error) });
    if (signedOut(said)) signInEnded();
    if (isGone(said) || signedOut(said)) await refetch();
  };
  const signOut = async (body: SignOut, which: string) => {
    setBusy(which);
    // Of everywhere else the host lists only the CLIs, so no list says that it is over.
    const over = ({ clis }: Settings) => "cli" in body && !clis.some((c) => c.id === body.cli);
    await settle("signed-in", await post("/api/v2/settings/sign-out", body), over);
  };
  const revoke = async (id: string) => {
    setBusy(id);
    await settle("shares", await post(`/api/v2/shares/${id}/revoke`, {}), ({ shares }) => !shares.some((s) => s.id === id));
  };
  const step = () => (!read.error && read()?.kind === "settings" ? nextStep(push.here(), push.failed()) : undefined);
  return (
    <Frame
      page="settings"
      head={
        <header class="st-head">
          <h1 tabindex="-1" data-headline>
            Your settings
          </h1>
          <Show when={step()} fallback={<p>Only you see this page.</p>}>
            {(what) => (
              <p class="st-step" data-next-step>
                {what()} <a href="#push">Go to notifications</a>
              </p>
            )}
          </Show>
        </header>
      }
    >
      <Switch>
        <Match when={read.error}>
          <div class="st-alone">
            <Fill pen icon={<Icon name="alert" />} action={<Button kind="text" onClick={() => void keepFocus(retry.again)}>Try again</Button>}>
              <span role="status">{retry.went() ?? "Your settings could not be loaded."}</span>
            </Fill>
          </div>
        </Match>
        <Match when={read()?.kind === "signed-out"}>
          <div class="st-alone">
            <Fill icon={<Icon name="eye" />} action={<LinkButton kind="text" href={signInFrom("/settings")}>Sign in</LinkButton>}>
              Sign in to see your settings.
            </Fill>
          </div>
        </Match>
        <Match when={read()?.kind === "settings" && (read() as { settings: Settings }).settings}>
          {(settings) => (
            <div class="st-grid" data-settings>
              <div class="st-col">
                <SignedIn settings={settings()} now={now()} busy={busy()} refused={errorOn("signed-in")} onSignOut={(body, which) => void keepFocus(() => signOut(body, which))} />
                <PushBrowsers state={push} />
                <Shares settings={settings()} now={now()} busy={busy()} refused={errorOn("shares")} onRevoke={(id) => void keepFocus(() => revoke(id))} />
              </div>
              <div class="st-col">
                <WhatPushes state={push} />
                <PushLooks />
              </div>
            </div>
          )}
        </Match>
        <Match when={true}>
          <Loader rows={4} label="Loading" />
        </Match>
      </Switch>
    </Frame>
  );
}

function SignedIn(props: { settings: Settings; now: number; busy: string; refused: string | undefined; onSignOut: (body: SignOut, which: string) => void }) {
  return (
    <section class="st-signed" tabindex="-1" aria-label="Signed in places" data-signed-in>
      <Card level="normal" title="Signed in places" count={<code>/sign out</code>}>
        <ul class="st-rows">
          <li class="st-row" data-place="browser">
            <span class="st-what">
              <b>This browser</b>
              <Mark level="quiet" seed="this one">
                this one
              </Mark>
            </span>
            <span class="st-soft">{sessionEnds(props.settings.session.ends, props.now)}</span>
            <LinkButton
              kind="text"
              href="/logout"
              onClick={(e) => {
                e.preventDefault();
                void signOutHere();
              }}
            >
              Sign out
            </LinkButton>
          </li>
          <For each={props.settings.clis}>
            {(cli) => (
              <li class="st-row" data-place="cli" data-cli={cli.id}>
                <span class="st-what">
                  <b>CLI</b>
                  <code>{cliName(cli)}</code>
                </span>
                <span class="st-soft">{cliWords(cli, props.now)}</span>
                <Button kind="text" disabled={props.busy === `cli:${cli.id}`} onClick={() => props.onSignOut({ cli: cli.id }, `cli:${cli.id}`)} data-sign-out-cli>
                  Sign out
                </Button>
              </li>
            )}
          </For>
        </ul>
        <Show when={props.settings.clis.length === 0}>
          <p class="st-empty" data-no-cli>
            No CLI signed in. Run <code>fearlezz setup login</code> so your agent reads your notes on its pictures.
          </p>
        </Show>
        <p class="st-note">A CLI stays signed in until it has been quiet for 30 days. It can only read: notes and where review stands.</p>
        <Refused why={props.refused} />
        <span class="st-act">
          <Button kind="outline" disabled={props.busy === "others"} onClick={() => props.onSignOut({ others: true }, "others")} data-sign-out-others>
            Sign out everywhere else
          </Button>
        </span>
      </Card>
    </section>
  );
}

function Shares(props: { settings: Settings; now: number; busy: string; refused: string | undefined; onRevoke: (id: string) => void }) {
  return (
    <section class="st-shares" id="shares" tabindex="-1" aria-label="Shares you made" data-shares>
      <Card level="normal" title="Shares you made" count={<code>/shares</code>}>
        <Refused why={props.refused} />
        <Show
          when={props.settings.shares.length > 0}
          fallback={
            <p class="st-empty" data-no-shares>
              No shares yet. Press <kbd>S</kbd> on a work page to make a link anyone can open, view only. It shows up here so you can take it back.
            </p>
          }
        >
          <ul class="st-rows">
            <For each={props.settings.shares}>
              {(share) => (
                <li class="st-row st-share" data-share={share.id} data-hidden={share.hidden ? "" : undefined}>
                  <span class="st-what">
                    <Show when={!share.hidden && share} fallback={<span class="st-hidden">{shareWork(share)}</span>}>
                      {(seen) => (
                        <>
                          <a href={seen().path}>{shareWork(seen())}</a>
                          <span class="st-soft">{seen().repository}</span>
                        </>
                      )}
                    </Show>
                  </span>
                  <span class="st-soft">{shareWords(share, props.now)}</span>
                  <Button kind="text" class="st-revoke" disabled={props.busy === share.id} onClick={() => props.onRevoke(share.id)} data-revoke>
                    Revoke
                  </Button>
                </li>
              )}
            </For>
          </ul>
          <p class="st-note">
            Anyone with a link sees that work live, view only, until you revoke it. The host keeps no copy of a link, so it cannot show one again to copy: make a new one on the work page.
          </p>
        </Show>
      </Card>
    </section>
  );
}
