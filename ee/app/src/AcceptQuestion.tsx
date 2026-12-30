// The question before a weaker proof is accepted, in place of the button that asked it, on the
// repository page's Admin and on a work's page. It opens with the focus on Cancel. Only Accept in it
// accepts, by a click or by Enter or Space while it has the focus; Esc, or either on Cancel, takes it
// back. Whoever shows it keeps what was shown when it was asked, and ends it once that is no longer
// shown, or the page cannot tell that this person may accept it.

import { For, Show, createSignal, onCleanup, onMount } from "solid-js";
import { bare } from "./admin";
import { Button } from "./parts/Button";
import type { Weakened } from "./review";
import { dialogOpen, paletteOpen } from "./shell/Palette";
import { short } from "./short";
import "./accept.css";

const [open, setOpen] = createSignal(false);

/** Whether the question is open on the page, which then has Esc: for the keys along its foot. */
export const questionOpen = open;

/** What answers Enter by itself when it has the focus. */
const CONTROL = "a[href], button, input, textarea, select, summary, [contenteditable]";

/** Keeps what takes an answer's place, a link or another button, from the rest of a double click
 * on that answer: lets the next click through that is not the second or later of one. */
function spareTheRest() {
  const rest = (e: MouseEvent) => {
    if (e.detail < 2) return document.removeEventListener("click", rest, true);
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  document.addEventListener("click", rest, true);
}

/** Asks to accept `shown`, naming its commit, and with `list` each weaker part, where the page does
 * not show them beside it; one at a time on a page. */
export function AcceptQuestion(props: { class: string; shown: Weakened; list?: boolean; onAccept: () => void; onCancel: () => void }) {
  let cancel!: HTMLButtonElement;
  // The button Space went down on, null for anywhere else, while it is down.
  let spaceOn: Element | null | undefined;
  /** Lets Space press a button only when it went down on that very button. The browser presses, as
   * Space comes up, the button it last went down on, and a held one goes down again wherever the
   * focus went meanwhile. Not every system marks that as a repeat, and with a modifier some keyboards
   * say another space. */
  const space = (e: KeyboardEvent & { target: Element }) => {
    if (e.key !== " " && e.code !== "Space") return;
    const on = e.target.closest("button");
    if (e.type === "keyup") {
      if (on !== spaceOn) e.preventDefault();
      spaceOn = undefined;
    } else if (!e.repeat && spaceOn === undefined) spaceOn = on;
    else e.preventDefault();
  };
  const answer = (said: () => void) => {
    spareTheRest();
    said();
  };
  onMount(() => {
    cancel.focus({ preventScroll: true });
    // Taken before the page's own keys, so Esc never also leaves the page.
    const keys = (e: KeyboardEvent) => {
      // What lies over the page has the keys while it is open.
      if (paletteOpen() || dialogOpen()) return;
      if (e.key !== "Enter" && e.key !== "Escape") return;
      // With another key held they are the browser's, which may press a button by such an Enter too:
      // that is an answer when pressed, but not as it repeats.
      if ((e.metaKey || e.ctrlKey || e.altKey) && !(e.key === "Enter" && e.repeat)) return;
      // Enter is of the control that has the focus: only one of the question's own answers it.
      // With the focus nowhere, as when the button that had it went away, it answers nothing.
      const control = e.target instanceof Element ? e.target.closest(CONTROL) : null;
      if (e.key === "Enter" && control && !control.closest("[data-accept-confirm]")) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      // A held key repeats, also the Enter that asked: only a press of its own answers.
      if (e.repeat) return;
      if (e.key === "Escape" || control?.matches("[data-accept-no]")) props.onCancel();
      else if (control?.matches("[data-accept-yes]")) props.onAccept();
    };
    document.addEventListener("keydown", keys, true);
    setOpen(true);
    onCleanup(() => {
      document.removeEventListener("keydown", keys, true);
      setOpen(false);
    });
  });
  const parts = () => props.shown.weakened;
  return (
    <div
      class={props.class}
      data-accept-confirm
      role="alertdialog"
      aria-label="Accept the weaker proof"
      aria-describedby={props.list ? "accept-means accept-parts" : "accept-means"}
      // A press beside its buttons, as the second of two where the one that asked was, leaves the
      // focus on them.
      onMouseDown={(e) => !e.target.closest("button") && e.preventDefault()}
      onKeyDown={space}
      onKeyUp={space}
      // Once the focus leaves the question, also with the window, Space may come up unseen.
      onFocusOut={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) spaceOn = undefined;
      }}
    >
      <span class="accept-ask" id="accept-means">
        Accept {parts().length} weaker {parts().length === 1 ? "part" : "parts"} of {short(props.shown.head)}? Its proof job runs again.
      </span>
      <Show when={props.list}>
        <ul class="accept-parts" id="accept-parts">
          <For each={parts()}>
            {(w) => (
              <li>
                <code class="wk-check">{"check" in w ? w.check : w.setting}</code> {w.hows.map(bare).join(", ")}
              </li>
            )}
          </For>
        </ul>
      </Show>
      <span class="accept-acts">
        <Button
          kind="filled"
          // It lies apart from the button that asked (accept.css); should they ever meet, the second
          // click of a double click is still no answer, and leaves the focus on Cancel.
          onMouseDown={(e) => e.detail > 1 && e.preventDefault()}
          onClick={(e) => e.detail < 2 && answer(props.onAccept)}
          data-accept-yes
        >
          Accept
        </Button>
        <Button ref={cancel} kind="text" keyHint="Esc" onClick={() => answer(props.onCancel)} data-accept-no>
          Cancel
        </Button>
      </span>
    </div>
  );
}
