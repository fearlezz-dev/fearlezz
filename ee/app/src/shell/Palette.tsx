// The palette: `/` on any page opens one list that jumps (to a page, a work, a repository) and
// runs commands. Typing filters it, the arrows move its current line, Enter runs that line and
// Esc closes it. The same keys answer on every page: with nothing open, Esc returns to the
// overview. `Commands` mounts it once for the whole app.

import { For, Show, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup, onMount } from "solid-js";
import { type Layer, Sketch, type Size } from "../draw/Sketch";
import { Icon } from "../icons";
import { Button } from "../parts/Button";
import { type Rng, box } from "../draw/pencil";
import { type HomeState, homeOf } from "../home";
import { placeOf } from "../place";
import { post, signedOut } from "../api";
import { type Entry, type Kind, commands, jumps, matching, mending, personal } from "./commands";
import { kept, leadsHome, opensPalette } from "./keys";
import "../parts/drawing.css";
import "./shell.css";
import { stopped } from "../words";
import { signOutHere } from "../signout";

const [open, setOpen] = createSignal(false);

/** What the host said of the person signed in, once it did. */
const [known, setKnown] = createSignal<HomeState>();

/** Hears that the sign in here ended, so the palette offers a new one and none of the person's works
 * from then on. */
export function signInEnded() {
  setKnown({ kind: "signed-out" });
}

/** Asks who is signed in, and says when the host could not tell; the page asks the host once, and
 * after that only when the palette opens again or the person tries again. */
async function ask(): Promise<string | undefined> {
  const state = await homeOf();
  // An answer from before the sign in ended does not bring the person's works back: that takes a
  // page loaded anew, as signing in here does.
  if (known()?.kind === "signed-out") return undefined;
  setKnown(state);
  return state.kind === "failed" ? "Still not loaded. Try again in a moment." : undefined;
}

/** Whether the palette is open, so other keys of the page wait while it is. */
export const paletteOpen = open;

/** Opens the palette, as `/` does; for a button that says so. */
export function openPalette() {
  setOpen(true);
}

/** Whether a person is typing into `target`, where keys are words, not commands. */
export function typing(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest("input, textarea, select, [contenteditable]") !== null;
}

/** Whether a dialog lies over the page, which then has its keys. */
export const dialogOpen = () => document.querySelector('dialog[open], [role="dialog"]:not([hidden])') !== null;

/** Whether something holds the page that Esc must not leave: a dialog or the browser's full
 * screen, which Esc closes first, or words a person wrote and has not sent yet. */
function covered(): boolean {
  const unsent = [...document.querySelectorAll("textarea")].some((t) => t.value.trim() !== "");
  return open() || unsent || document.fullscreenElement !== null || dialogOpen();
}

/** A quiet pencil frame: it sets the palette and its field apart from what is behind them,
 * barely wobbling and hardly running past its corners. */
function light({ w, h }: Size, r: Rng): Layer[] {
  return [{ strokes: [{ d: box(r, 0, 0, w, h, 1.5, 0.35), width: 1.4, color: "var(--soft)" }] }];
}

/** How far down a swipe pulls the sheet before letting go closes it. */
const SWIPE = 90;

const KINDS: Record<Kind, string> = { page: "Page", work: "Work", repository: "Repository", command: "Command" };

/** The palette and the keys every page shares; mount once. */
export function Commands() {
  onMount(() => {
    onCleanup(
      commands.add({
        id: "copy-link",
        kind: "command",
        title: "Copy the link to this page",
        run: () => void navigator.clipboard?.writeText(location.href).catch(() => {}),
      }),
    );
    void ask();
    const keys = (e: KeyboardEvent) => {
      if (open()) return;
      if (opensPalette(e, placeOf(location.pathname), { typing: typing(e.target) })) {
        e.preventDefault();
        setOpen(true);
      } else if (leadsHome(e, placeOf(location.pathname), { typing: typing(e.target), covered: covered() })) {
        e.preventDefault();
        location.assign("/");
      }
    };
    // On the window, so a page's own handler on the document sees the key first and can take it.
    window.addEventListener("keydown", keys);
    onCleanup(() => window.removeEventListener("keydown", keys));
  });
  return (
    <Show when={open()}>
      <Palette onClose={() => setOpen(false)} />
    </Show>
  );
}

/** Ends every other sign in; what the palette says came of it. The settings list the sign ins, so
 * they are drawn anew. When the sign in here ended, the palette offers a new one from then on. */
async function signOutElsewhere(): Promise<string> {
  const said = await post("/api/v2/settings/sign-out", { others: true });
  if (signedOut(said)) signInEnded();
  // One whose answer got lost may have signed them out all the same.
  if (!said.ok && said.status === undefined) return `Not known whether it signed out elsewhere: ${stopped(said.error)}`;
  if (!said.ok) return `Not signed out elsewhere: ${stopped(said.error)}`;
  if (placeOf(location.pathname).kind === "settings") location.reload();
  return "Signed out everywhere else.";
}

function Palette(props: { onClose: () => void }) {
  const id = createUniqueId();
  const [query, setQuery] = createSignal("");
  const [at, setAt] = createSignal(0);
  // What an entry that keeps the palette open is doing, and what it came to.
  const [working, setWorking] = createSignal(false);
  const [said, setSaid] = createSignal("");
  let input!: HTMLInputElement;
  let list!: HTMLUListElement;
  // A page left behind keeps the focus it had, so closing puts it back.
  const before = document.activeElement as HTMLElement | null;
  const go = (path: string) => (path === "/logout" ? void signOutHere() : location.assign(path));
  const entries = createMemo(() => {
    const state = known();
    const mend = mending(state, `${location.pathname}${location.search}`, go, ask);
    // The person's own commands come once it is known whether they are signed in.
    return [...jumps(state?.kind === "home" ? state.home : undefined, go, mend), ...commands.list(), ...personal(state, go, signOutElsewhere)];
  });
  const shown = createMemo(() => matching(entries(), query()));
  // Typing starts at the first line; a list that changes by itself keeps the line a person is on.
  createEffect(
    on([shown, query] as const, ([list, words], was) => {
      const line = was?.[1] === words ? was[0][at()]?.id : undefined;
      setAt(Math.max(0, list.findIndex((e) => e.id === line)));
    }),
  );
  const close = () => {
    props.onClose();
    before?.focus?.();
  };
  const run = (entry: Entry | undefined) => {
    // A command the person may not run stays in the list, saying why.
    if (!entry || entry.why || working()) return;
    if (!entry.stays) {
      close();
      entry.run();
      return;
    }
    setWorking(true);
    setSaid("");
    void entry.run().then((words) => {
      setWorking(false);
      setSaid(words ?? "");
    });
  };
  const move = (by: number) => {
    const n = shown().length;
    if (n > 0) setAt((at() + by + n) % n);
  };
  // The current line stays in view as it moves.
  createEffect(() => {
    const line = list?.querySelector<HTMLElement>(`[data-at="${at()}"]`);
    if (!line) return;
    list.scrollTop = kept({ top: list.scrollTop, height: list.clientHeight }, { top: line.offsetTop, height: line.offsetHeight }, 6);
  });
  onMount(() => {
    input.focus();
    // The host may be able to say by now who is signed in.
    if (known()?.kind === "failed") void ask();
  });
  // How far the sheet is pulled down by its handle, and where the pull started.
  const [drag, setDrag] = createSignal(0);
  // The pull follows the one finger that started it.
  const [from, setFrom] = createSignal<{ y: number; pointer: number }>();
  const mine = (e: PointerEvent) => from()?.pointer === e.pointerId;
  const letGo = (e: PointerEvent) => {
    if (!mine(e)) return;
    setFrom(undefined);
    if (drag() > SWIPE) close();
    else setDrag(0);
  };
  // A pull the system takes over (a call, an edge gesture) puts the sheet back.
  const cancel = (e: PointerEvent) => {
    if (!mine(e)) return;
    setFrom(undefined);
    setDrag(0);
  };
  const keys = (e: KeyboardEvent) => {
    // The page's own keys wait while the palette is open.
    e.stopPropagation();
    const ctrl = e.ctrlKey && !e.metaKey && !e.altKey;
    if (e.key === "ArrowDown" || (ctrl && e.key === "n")) move(1);
    else if (e.key === "ArrowUp" || (ctrl && e.key === "p")) move(-1);
    else if (e.key === "Enter") run(shown()[at()]);
    else if (e.key === "Escape") close();
    else if (e.key === "Tab") {
      // The focus stays in the palette: it holds one field.
    } else return;
    e.preventDefault();
  };
  return (
    <div
      class="bp-drawing bp-palette-back"
      onKeyDown={keys}
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) close();
        // The field keeps the focus, so the keys keep working after a click anywhere in it.
        else if (e.target !== input) e.preventDefault();
      }}
    >
      <div
        class="bp-palette"
        classList={{ "is-dragged": from() !== undefined }}
        style={drag() ? { transform: `translateY(${drag()}px)` } : {}}
        role="dialog"
        aria-modal="true"
        aria-label="Jump or run"
      >
        <Sketch seed="palette" pad={6} draw={light} />
        {/* On a phone the palette is a sheet from the bottom: its handle swipes it down, and Close
            closes it, since a phone has no Esc. */}
        <div
          class="bp-palette-grab"
          onPointerDown={(e) => {
            if ((e.target as Element).closest("button") || from()) return;
            setFrom({ y: e.clientY, pointer: e.pointerId });
            e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerMove={(e) => {
            const start = from();
            if (start && mine(e)) setDrag(Math.max(0, e.clientY - start.y));
          }}
          onPointerUp={letGo}
          onPointerCancel={cancel}
        >
          <span class="bp-palette-handle" aria-hidden="true" />
          <Button kind="text" class="bp-palette-close" onClick={close} aria-label="Close" data-close>
            <Icon name="cross" size={22} />
          </Button>
        </div>
        <label class="bp-palette-ask">
          <span class="bp-palette-field">
            <Sketch seed="palette field" pad={6} draw={light} />
            <Icon name="search" size={18} class="over" />
            <input
              ref={input}
              role="combobox"
              aria-expanded="true"
              aria-controls={`${id}-list`}
              aria-activedescendant={shown().length ? `${id}-${at()}` : undefined}
              aria-label="Jump to a page, a work or a repository, or run a command"
              placeholder="Jump or run"
              autocomplete="off"
              spellcheck={false}
              value={query()}
              onInput={(e) => setQuery(e.currentTarget.value)}
              class="over"
            />
          </span>
        </label>
        <p class="bp-palette-said" role="status">
          {said()}
        </p>
        <ul ref={list} class="bp-palette-list" id={`${id}-list`} role="listbox" aria-label="Jumps and commands">
          <For each={shown()}>
            {(entry, i) => (
              <li
                id={`${id}-${i()}`}
                class="bp-palette-line"
                role="option"
                aria-selected={i() === at()}
                aria-disabled={entry.why ? "true" : undefined}
                classList={{ "is-off": !!entry.why }}
                data-at={i()}
                onPointerMove={() => setAt(i())}
                onClick={() => run(entry)}
              >
                <Show when={i() === at()}>
                  <Sketch seed={entry.id} pad={6} draw={({ w, h }, r) => [{ strokes: [{ d: box(r, 0, 0, w, h, 3, 1.1), width: 2, color: "var(--chalk)" }] }]} />
                </Show>
                <span class={`over bp-palette-title is-${entry.kind}`}>{entry.title}</span>
                <Show when={entry.detail}>
                  {(detail) => <span class="over bp-palette-detail">{detail()}</span>}
                </Show>
                {/* A command the person may not run says why where its kind would be. */}
                <span class="over bp-palette-kind" classList={{ "is-why": !!entry.why }}>
                  {entry.why ?? KINDS[entry.kind]}
                </span>
              </li>
            )}
          </For>
        </ul>
        <Show when={shown().length === 0}>
          <p class="bp-palette-none">Nothing matches “{query().trim()}”.</p>
        </Show>
        <footer class="bp-palette-keys">
          <span>
            <kbd>↑ ↓</kbd> move
          </span>
          <span>
            <kbd>Enter</kbd> go or run
          </span>
          <span>
            <kbd>Esc</kbd> close
          </span>
        </footer>
      </div>
    </div>
  );
}
