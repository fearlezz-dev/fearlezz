import { For, Match, Show, Switch, createEffect, createMemo, createSignal, on, onCleanup, onMount } from "solid-js";
import { type Kept, type Left, countOf, screensIn, stillLeft, varyingWait } from "./left";
import type { Shown } from "./pictures";
import type { Refused } from "./review";
import { Button } from "./parts/Button";
import { paletteOpen, typing } from "./shell/Palette";

/** Where saying it of everything else stands: asked, of what was left then; said, of `list`, but for
 * those the host refused; or taken back, but for those it refused. `run`: they are of that one,
 * which is no longer the run shown. */
export type Everything =
  | { step: "ask"; kept: Kept[] }
  | { step: "said"; list: Shown[]; refused: Refused[]; run?: string }
  | { step: "undone"; refused: Refused[]; run?: string };

/** A refusal nobody heard yet, of run `of` of work `work`: its review was closed, or a newer run
 * took its place, before the host answered or before a person closed what it said. The next review of
 * the work that has nothing else open says it. */
type Unheard = { work: string; of: string; now: Exclude<Everything, { step: "ask" }> };
const [unheard, setUnheard] = createSignal<Unheard[]>([]);

/** Keeps `it` until a review of its work says it. */
export const keepUnheard = (it: Unheard) => setUnheard((all) => [...all, it]);

/** The first refusal of work `work` nobody heard yet, which is then heard: for the review of `run`. */
export function hear(work: string, run: string): Everything | undefined {
  const it = unheard().find((u) => u.work === work);
  if (!it) return undefined;
  setUnheard((all) => all.filter((u) => u !== it));
  const { run: _, ...now } = it.now;
  return it.of === run ? now : { ...now, run: it.of };
}

/** How many screens the panel names before it only counts them. */
const NAMED = 6;

/** The panel over the review that says all that is left looks right. It first says exactly what
 * that is, and only its own button says it, never Y; then it says how it went and takes it back.
 * It is of the run shown: another run draws the review anew, with only a refusal nobody closed. */
export function EverythingElse(props: {
  now: Everything;
  /** What is left of the run shown. */
  left: Left;
  /** Those it was said of on which that stands, for Undo. */
  own: Shown[];
  /** What the pictures are of, in words. */
  where: string;
  onSay: (list: Shown[]) => void;
  onAgain: () => void;
  onUndo: () => void;
  onClose: () => void;
}) {
  const asks = () => (props.now.step === "ask" ? props.now : undefined);
  const said = () => (props.now.step === "said" ? props.now : undefined);
  const undone = () => (props.now.step === "undone" ? props.now : undefined);
  const still = createMemo(() => stillLeft(asks()?.kept ?? [], props.left));
  const screens = createMemo(() => screensIn(still().list));
  const out = () =>
    (
      [
        [props.left.noted, "with an open note"],
        [props.left.unsent, "with a note you have not sent"],
        [props.left.missing, "still arriving"],
      ] as const
    ).filter(([n]) => n > 0);
  let panel!: HTMLDivElement;
  let main: HTMLButtonElement | undefined;
  // Once said, the focus is on no button, so an Enter pressed twice never takes it back. An answer that
  // opens the panel again leaves the focus in the words being typed.
  createEffect(
    on(
      () => props.now.step,
      (step) =>
        queueMicrotask(() => {
          if (step !== "ask" && typing(document.activeElement)) return;
          ((step === "ask" && main?.isConnected && main) || panel).focus({ preventScroll: true });
        }),
    ),
  );

  /** Those of `refused` that do not look right by the person's own word after all. */
  const not = (refused: Refused[]) => refused.filter((r) => !props.own.some((p) => p.key === r.shown.key));
  const Undo = (of: { again: boolean }) => (
    <Show when={props.own.length}>
      <Button kind="outline" keyHint="U" data-everything-undo onClick={() => props.onUndo()}>
        {of.again ? "Try again" : `Undo ${props.own.length > 1 ? `all ${props.own.length}` : ""}`}
      </Button>
    </Show>
  );
  /** Tab stays among the panel's buttons while it asks. */
  const within = (e: KeyboardEvent) => {
    const buttons = [...panel.querySelectorAll("button")];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const to = at < 0 ? 0 : at + (e.shiftKey ? -1 : 1);
    buttons.at(to % buttons.length)?.focus();
    e.preventDefault();
    e.stopImmediatePropagation();
  };

  onMount(() => {
    // The review's own keys rest while it asks, so a quick Y says nothing here. Once said, only
    // Undo and Esc are its own. A key typed in a box, or in the palette over it, is that one's.
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || typing(e.target) || e.metaKey || e.ctrlKey || e.altKey || e.key === "Shift") return;
      if (e.key === "Tab") return asks() && within(e);
      if (e.key === "Escape" || (asks() && e.key === "E" && !e.repeat)) props.onClose();
      else if (!asks() && props.own.length && e.key === "u") !e.repeat && props.onUndo();
      else if (!asks()) return;
      // A button under the focus is pressed as any button, once per press.
      else if ((e.key === "Enter" || e.key === " ") && !e.repeat) return e.stopImmediatePropagation();
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    document.addEventListener("keydown", keys, true);
    onCleanup(() => document.removeEventListener("keydown", keys, true));
  });

  return (
    <div ref={panel} class="rv-else" data-everything={props.now.step} role="dialog" aria-modal={asks() ? "true" : undefined} aria-label="Everything else looks right" aria-describedby="rv-else-count rv-else-of rv-else-screens rv-else-out" tabIndex={-1}>
      <p class="say-head">
        Everything else <span class="esc">Esc closes</span>
      </p>
      <div class="rv-else-body">
        <Switch>
          <Match when={said()}>
            {(s) => (
              <>
                <Show when={!s().run}>
                  <p class="rv-else-count" role="status" data-everything-count>
                    <b>{countOf(props.own)}</b> {props.own.length === 1 ? "looks" : "look"} right
                  </p>
                </Show>
                <Show when={not(s().refused)[0]}>
                  {(first) => (
                    <p class="said bad" role="alert">
                      Not on {countOf(not(s().refused).map((r) => r.shown))}{s().run ? " of another run" : ""}: {first().error}
                    </p>
                  )}
                </Show>
                {/* Never where the button that said it was: a second click must not take it back. */}
                <div class="act rv-else-after">
                  <Button kind="text" onClick={() => props.onClose()}>
                    Close
                  </Button>
                  <Undo again={false} />
                </div>
              </>
            )}
          </Match>
          <Match when={undone()}>
            {(u) => (
              <>
                <p class="said bad" role="alert">
                  Could not take back {countOf(u().refused.map((r) => r.shown))}{u().run ? " of another run" : ""}: {u().refused[0]!.error}
                </p>
                <div class="act rv-else-after">
                  <Button kind="text" onClick={() => props.onClose()}>
                    Close
                  </Button>
                  <Undo again />
                </div>
              </>
            )}
          </Match>
          <Match when={!still().list.length}>
            <p class="rv-else-count" role="status">
              Nothing of it is left to look at.
            </p>
            <div class="act">
              <Show when={props.left.list.length}>
                <Button ref={(el: HTMLButtonElement) => (main = el)} kind="outline" data-everything-again onClick={() => props.onAgain()}>
                  Count again
                </Button>
              </Show>
              <Button kind="text" onClick={() => props.onClose()}>
                Close
              </Button>
            </div>
          </Match>
          <Match when={asks()}>
            <p class="rv-else-count" id="rv-else-count" data-everything-count>
              <b>{countOf(still().list)}</b> on {screens().length} {screens().length === 1 ? "screen" : "screens"}
            </p>
            <p class="hint" id="rv-else-of">
              All that is left of {props.where}, in Changes and Rest, also what you have not opened.
            </p>
            <p class="rv-else-screens" id="rv-else-screens">
              {screens().slice(0, NAMED).join(", ")}
              <Show when={screens().length > NAMED}> and {screens().length - NAMED} more</Show>
            </p>
            <Show when={still().out || still().more}>
              <p class="said again" role="status" data-everything-moved>
                <Show when={still().out}>{still().out} changed or got an answer since you opened this and {still().out === 1 ? "is" : "are"} left out. </Show>
                <Show when={still().more}>{still().more} came since and {still().more === 1 ? "is" : "are"} not in it.</Show>
              </p>
            </Show>
            <Show when={out().length || props.left.varying}>
              {/* No name of its own: a screen reader would say that in place of the lines, which the
                  panel is described by. */}
              <ul class="rv-else-out" id="rv-else-out">
                <For each={out()}>{([n, why]) => <li>{n} {why}: left as {n === 1 ? "it is" : "they are"}</li>}</For>
                <Show when={props.left.varying}>{(n) => <li>{varyingWait(n())}</li>}</Show>
              </ul>
            </Show>
            <div class="act">
              {/* The second click of a double click on what opened it says nothing. */}
              <Button ref={(el: HTMLButtonElement) => (main = el)} kind="filled" data-everything-say onClick={(e: MouseEvent) => e.detail < 2 && props.onSay(still().list)}>
                {still().list.length === 1 ? "It looks right" : `All ${still().list.length} look right`}
              </Button>
              <Button kind="text" onClick={() => props.onClose()}>
                Cancel
              </Button>
            </div>
          </Match>
        </Switch>
      </div>
    </div>
  );
}
