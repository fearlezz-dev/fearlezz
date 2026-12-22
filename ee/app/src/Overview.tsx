// The overview at `/`, where every page's Esc leads: what needs a signed in person, or what
// Fearlezz is for anyone else.

import { Show, createResource } from "solid-js";
import { homeOf } from "./home";
import { Landing } from "./Landing";
import { NeedsPage } from "./NeedsPage";

export function Overview() {
  const [home] = createResource(homeOf);
  return (
    <Show when={home()} keyed>
      {(state) => (state.kind === "signed-out" ? <Landing /> : <NeedsPage first={state} />)}
    </Show>
  );
}
