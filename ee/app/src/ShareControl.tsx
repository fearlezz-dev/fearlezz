// The share control on a work's page, for a person with write access, as a cell of its title
// block: make a link that shows anyone the work live, view only, see the live links, and revoke
// one. S opens it, as the settings page says.

import { For, Show, createSignal, onCleanup, onMount } from "solid-js";
import { paletteOpen, typing } from "./shell/Palette";
import type { Share, Work } from "./proof";
import { listShares, makeShare, revokeShare } from "./share";
import { ago } from "./ago";
import { Button } from "./parts/Button";

export function ShareControl(props: { work: Work }) {
  const [open, setOpen] = createSignal(false);
  const [shares, setShares] = createSignal<Share[]>([]);
  const [made, setMade] = createSignal("");
  const [copied, setCopied] = createSignal(false);
  const [error, setError] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const load = async () => {
    const listed = await listShares(props.work);
    if ("error" in listed) setError(listed.error);
    else setShares(listed.shares);
  };
  const toggle = () => {
    const next = !open();
    setOpen(next);
    setError("");
    if (next) void load();
    else setMade("");
  };
  const make = async () => {
    setBusy(true);
    const answer = await makeShare(props.work);
    setBusy(false);
    if ("error" in answer) {
      setError(answer.error);
      return;
    }
    setError("");
    setCopied(false);
    setMade(answer.url);
    await load();
  };
  const revoke = async (id: string) => {
    const refused = await revokeShare(id);
    setError(refused ?? "");
    await load();
  };
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.key !== "s" || paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      // The picture review over the page has keys of its own.
      if (document.querySelector('[role="dialog"]:not([hidden])')) return;
      e.preventDefault();
      toggle();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(made());
      setCopied(true);
    } catch {
      document.querySelector<HTMLInputElement>("[data-made] input")?.select();
    }
  };
  return (
    <div class="wk-cell wk-share">
      <span class="wk-cell-label">share</span>
      <Button kind="text" keyHint="S" data-share aria-expanded={open()} onClick={toggle}>
        Share
      </Button>
      <Show when={open()}>
        <section class="wk-share-panel" data-shares aria-label="Share links">
          <p class="wk-soft">Anyone with a link sees this work live, view only, until someone revokes it.</p>
          <Show
            when={made()}
            fallback={
              <div class="wk-act">
                <Button kind="outline" data-make-share disabled={busy()} onClick={() => void make()}>
                  Make a link
                </Button>
              </div>
            }
          >
            <div class="wk-made" data-made>
              <input readonly value={made()} aria-label="The new link" onFocus={(e) => e.currentTarget.select()} />
              <Button kind="outline" onClick={() => void copy()}>
                {copied() ? "Copied" : "Copy"}
              </Button>
            </div>
            <p class="wk-soft">Copy it now: it is shown only once.</p>
          </Show>
          <Show when={shares().length}>
            <ul class="wk-share-list">
              <For each={shares()}>
                {(share) => (
                  <li data-share-id={share.id}>
                    <span>
                      Made by <b>{share.made_by}</b>, {ago(Date.now() / 1000 - share.made_at)}
                    </span>
                    <Button kind="text" data-revoke onClick={() => void revoke(share.id)}>
                      Revoke
                    </Button>
                  </li>
                )}
              </For>
            </ul>
          </Show>
          <Show when={error()}>
            <p class="wk-error" role="alert">
              {error()}
            </p>
          </Show>
        </section>
      </Show>
    </div>
  );
}
