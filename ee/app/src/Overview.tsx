// The overview at `/`, where every page's Esc leads: what needs a signed in person, or what
// Fearlezz is for anyone else.

import { Match, Switch, createResource } from "solid-js";
import { homeOf } from "./home";
import { Landing } from "./Landing";
import { NeedsPage } from "./NeedsPage";

export function Overview() {
  const [home] = createResource(homeOf);
  return (
    <Switch>
      <Match when={home()?.kind === "signed-out"}>
        <Landing />
      </Match>
      <Match when={home()}>
        <NeedsPage />
      </Match>
    </Switch>
  );
}
