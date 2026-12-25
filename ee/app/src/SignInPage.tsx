// Where GitHub sends a person back to when their sign in did not finish: why, in the host's own
// words, and one press that starts it again and leads to where it began. A sign in that did
// finish never shows it: the host sends the person on.

import { Fill } from "./Ghost";
import { Icon } from "./icons";
import { inlined } from "./inline";
import { LinkButton } from "./parts/Button";
import { Frame } from "./shell/Frame";
import { signInFrom } from "./place";
import { sentence } from "./sentence";
import "./settings.css";

/** What the host puts in the page: why the sign in did not finish, and the path it began at. */
type Failed = { kind: "sign-in-failed"; why: string; next: string };

export function SignInPage() {
  // Read before the frame asks who is signed in, which looks for its own data in the page.
  const said = inlined<Failed>();
  const failed = said?.kind === "sign-in-failed" ? said : undefined;
  // The code and state GitHub sent along are used up; no link copied from here holds them.
  history.replaceState(history.state, "", location.pathname);
  document.title = "Sign in · Fearlezz";
  return (
    <Frame
      page="sign-in"
      head={
        <header class="st-head">
          <h1 data-headline>The sign in did not finish</h1>
        </header>
      }
    >
      <div class="st-alone" data-sign-in-failed>
        <Fill
          pen
          icon={<Icon name="alert" />}
          action={
            <LinkButton kind="text" href={signInFrom(failed?.next ?? "/")}>
              Sign in again
            </LinkButton>
          }
        >
          {sentence(failed?.why ?? "GitHub did not say who you are")}
        </Fill>
      </div>
    </Frame>
  );
}
