// Your settings, in the shell: where you are signed in (this browser and each CLI, with when each
// ends) with sign out per CLI and everywhere else, the share links you made with revoke, and
// notifications and quiet time, shown but marked as coming later. Only you see it; every row is
// also a / command.

import { For, Match, Show, Switch, createResource, createSignal, onCleanup } from "solid-js";
import { post } from "./api";
import { Fill } from "./Ghost";
import { Icon } from "./icons";
import { Button, LinkButton } from "./parts/Button";
import { Card } from "./parts/Card";
import { CheckBox } from "./parts/CheckBox";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { type Settings, cliName, cliWords, sessionEnds, shareWords, shareWork } from "./settings";
import { Frame } from "./shell/Frame";
import "./settings.css";

/** What the host answers: the settings, or that the person must sign in first. */
type Read = { kind: "settings"; settings: Settings } | { kind: "signed-out" };

async function settingsOf(): Promise<Read> {
  const answer = await fetch("/api/v2/settings", { credentials: "same-origin" });
  if (answer.status === 401) return { kind: "signed-out" };
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return { kind: "settings", settings: (await answer.json()) as Settings };
}

export function SettingsPage() {
  const [read, { refetch }] = createResource(settingsOf);
  const [now, setNow] = createSignal(Date.now() / 1000);
  const tick = setInterval(() => setNow(Date.now() / 1000), 30_000);
  onCleanup(() => clearInterval(tick));
  document.title = "Your settings · Fearlezz";
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal("");
  const signOut = async (body: object, which: string) => {
    setBusy(which);
    const said = await post("/api/v2/settings/sign-out", body);
    setBusy("");
    setError(said.ok ? "" : said.error);
    refetch();
  };
  const revoke = async (id: string) => {
    setBusy(id);
    const said = await post(`/api/v2/shares/${id}/revoke`, {});
    setBusy("");
    setError(said.ok ? "" : said.error);
    refetch();
  };
  return (
    <Frame
      page="settings"
      head={
        <header class="st-head">
          <h1 data-headline>Your settings</h1>
          <p>Only you see this page. Every row here is also a / command.</p>
        </header>
      }
    >
      <Switch>
        <Match when={read.error}>
          <div class="st-alone">
            <Fill pen icon={<Icon name="alert" />} action={<Button kind="text" onClick={() => refetch()}>Try again</Button>}>
              Your settings could not be loaded.
            </Fill>
          </div>
        </Match>
        <Match when={read()?.kind === "signed-out"}>
          <div class="st-alone">
            <Fill icon={<Icon name="eye" />} action={<LinkButton kind="text" href="/login?next=%2Fsettings">Sign in</LinkButton>}>
              Sign in to see your settings.
            </Fill>
          </div>
        </Match>
        <Match when={read()?.kind === "settings" && (read() as { settings: Settings }).settings}>
          {(settings) => (
            <div class="st-grid" data-settings>
              <Show when={error()}>
                <p class="st-error" role="alert">
                  {error()}
                </p>
              </Show>
              <SignedIn settings={settings()} now={now()} busy={busy()} onSignOut={signOut} />
              <Notifications />
              <Quiet />
              <Shares settings={settings()} now={now()} busy={busy()} onRevoke={(id) => void revoke(id)} />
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

function SignedIn(props: { settings: Settings; now: number; busy: string; onSignOut: (body: object, which: string) => void }) {
  return (
    <section class="st-signed" data-signed-in>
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
            <LinkButton kind="text" href="/logout">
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
        <span class="st-act">
          <Button kind="outline" disabled={props.busy === "others"} onClick={() => props.onSignOut({ others: true }, "others")} data-sign-out-others>
            Sign out everywhere else
          </Button>
        </span>
      </Card>
    </section>
  );
}

/** Notifications, as they will be: shown, marked as coming later, and not yet to be changed. */
function Notifications() {
  const rows = ["Something needs me", "A proof of mine failed", "Each week, how my repositories held up"];
  return (
    <section class="st-notify" data-later="notify">
      <Card
        level="quiet"
        title="Notifications"
        count={
          <span class="st-later">
            <code>/notify</code>
            <Mark level="quiet" seed="comes later notify">
              comes later
            </Mark>
          </span>
        }
      >
        <div class="st-later-in" aria-disabled="true">
          <table class="st-table">
            <thead>
              <tr>
                <th scope="col">
                  <span class="visually-hidden">What</span>
                </th>
                <th scope="col">Push to this browser</th>
                <th scope="col">Email</th>
              </tr>
            </thead>
            <tbody>
              <For each={rows}>
                {(row, i) => (
                  <tr>
                    <th scope="row">{row}</th>
                    <td>
                      <CheckBox checked={i() < 2} disabled seed={`push ${i()}`} aria-label={`${row}: push to this browser`}>
                        {""}
                      </CheckBox>
                    </td>
                    <td>
                      <CheckBox checked={i() === 2} disabled seed={`email ${i()}`} aria-label={`${row}: email`}>
                        {""}
                      </CheckBox>
                    </td>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
          <p class="st-note">Nothing is sent yet: notifications come with a later version of the host.</p>
        </div>
      </Card>
    </section>
  );
}

/** Quiet time, as it will be: shown, marked as coming later, and not yet to be changed. */
function Quiet() {
  return (
    <section class="st-quiet" data-later="quiet">
      <Card
        level="quiet"
        title="Quiet time"
        count={
          <span class="st-later">
            <code>/quiet 19:00 08:00</code>
            <Mark level="quiet" seed="comes later quiet">
              comes later
            </Mark>
          </span>
        }
      >
        <div class="st-later-in" aria-disabled="true">
          <div class="st-times">
            <label>
              from <input type="text" value="19:00" disabled size={5} />
            </label>
            <label>
              to <input type="text" value="08:00" disabled size={5} />
            </label>
            <CheckBox checked disabled seed="weekend">
              and all weekend
            </CheckBox>
          </div>
          <p class="st-note">What waited arrives together at 08:00, as one message. Something that blocks a release still comes through.</p>
        </div>
      </Card>
    </section>
  );
}

function Shares(props: { settings: Settings; now: number; busy: string; onRevoke: (id: string) => void }) {
  return (
    <section class="st-shares" id="shares" data-shares>
      <Card level="normal" title="Shares you made" count={<code>/shares</code>}>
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
