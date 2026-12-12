// A work's review that has not settled though GitHub says its CI ended: once past its grace, a
// needs you sheet says so with the cause in one sentence, Check again (R) for a person with
// write access, and the run on GitHub; without write access the button is dashed and the sweep
// sentence says what happens by itself. What Check again found stays in a sheet after it, as the
// review it settled arrives live.
//
// R checks again only while this sheet offers it; otherwise R keeps opening the picture review
// (`PicturesPanel`), which stays on its button and in the palette.

import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { type Checked, SWEEP_SENTENCE, checkedLine, span } from "./admin";
import { post } from "./api";
import { Button, LinkButton } from "./parts/Button";
import { Card } from "./parts/Card";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import type { Review, Run, Stuck, Work } from "./proof";
import { type Looker, canSay, signedIn } from "./review";
import { commands } from "./shell/commands";
import { paletteOpen, typing } from "./shell/Palette";
import "./parts/drawing.css";
import "./admin.css";

/** Whether R checks again now: the sheet offers it, so it takes R from the picture review. */
export const checksAgainOnR = () => document.querySelector("[data-stuck-sheet][data-offers-r]") !== null;

/** The review's stuck, once past its grace: what the sheet shows, and what keeps the status
 * banner from saying the work still proves. */
export function stuckShown(review: Review | null | undefined, now: number): Stuck | undefined {
  const s = review?.stuck;
  return s && now - s.since >= STUCK_GRACE ? s : undefined;
}

export function StuckSheet(props: { work: Work; review: Review | null | undefined; runs: Run[]; viewer: Looker | undefined; now: number }) {
  const [checked, setChecked] = createSignal<Checked>();
  const [asking, setAsking] = createSignal(false);
  const [error, setError] = createSignal("");
  const stuck = () => stuckShown(props.review, props.now);
  const may = () => canSay(props.viewer);
  // The newest CI run of the head, whose page on GitHub shows how its job ended.
  const runUrl = () => {
    const run = props.runs.find((r) => r.head === props.review?.head && r.source.kind === "ci");
    return run?.source.kind === "ci" ? run.source.run_url : undefined;
  };
  const checkAgain = async () => {
    // One ask at a time, from the button, R or the palette.
    if (asking()) return;
    setAsking(true);
    setError("");
    const said = await post<Checked>("/api/v2/check", { repository: props.work.repository, branch: props.work.branch });
    setAsking(false);
    if (said.ok) setChecked(said.answer);
    else setError(said.error);
  };
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.key !== "r" || paletteOpen() || e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
      // The picture review over the page has keys of its own.
      if (document.querySelector('[role="dialog"]:not([hidden])')) return;
      if (!checksAgainOnR()) return;
      // R stays Check again while an ask runs, so a second press never opens the review.
      e.preventDefault();
      void checkAgain();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });
  createEffect(() => {
    if (!stuck()) return;
    const why = may() ? undefined : signedIn(props.viewer) ? "Needs write access on GitHub." : "Sign in with write access on GitHub first.";
    onCleanup(
      commands.add({
        id: "check-again",
        kind: "command",
        title: "/check again",
        detail: props.work.pull ? `pull ${props.work.pull.number}` : props.work.branch,
        ...(why ? { why } : {}),
        run: () => void checkAgain(),
      }),
    );
  });
  const result = () => {
    const c = checked();
    if (!c) return undefined;
    if (!c.checked || !c.review) return { mark: "asked", tone: "quiet" as const, says: "GitHub has not answered yet; this page updates when it does." };
    return checkedLine(c.review.state, c.review.stuck);
  };
  return (
    <div class="bp-drawing ad-stuck" data-stuck-sheet data-offers-r={stuck() && may() ? "" : undefined}>
      <Show when={stuck()}>
        {(s) => (
          <>
            <Measure>stuck for {span(props.now - s().since)}</Measure>
            <Card
              level="needs"
              title="Review is stuck"
              count={
                <Mark level="strong" seed="needs you">
                  needs you
                </Mark>
              }
            >
              <div class="ad-stuck-in">
                <p class="ad-cause" data-cause>
                  {s().said}.
                </p>
                <span class="ad-act">
                  <Button kind="filled" keyHint={may() ? "R" : undefined} disabled={!may() || asking()} onClick={() => void checkAgain()} data-check-again>
                    {asking() ? "Asking GitHub" : "Check again"}
                  </Button>
                  <Show when={runUrl()}>
                    {(url) => (
                      <LinkButton kind="text" href={url()} target="_blank" rel="noopener noreferrer">
                        Open the run on GitHub
                      </LinkButton>
                    )}
                  </Show>
                </span>
                <Show when={!may()}>
                  <p class="ad-soft" data-cannot-check>
                    {signedIn(props.viewer) ? "Needs write access on GitHub." : "Check again needs write access on GitHub."} {SWEEP_SENTENCE}
                  </p>
                </Show>
                <Show when={error()}>
                  <p class="ad-error" role="alert">
                    {error()}
                  </p>
                </Show>
              </div>
            </Card>
          </>
        )}
      </Show>
      <Show when={result()}>
        {(r) => (
          <Card
            level="normal"
            title="Checked again, just now"
            count={
              <Mark level={r().tone === "quiet" ? "quiet" : "strong"} tone={r().tone === "ok" ? "ok" : "pen"} seed="checked">
                {r().mark}
              </Mark>
            }
          >
            <div class="ad-result" data-checked role="status">
              <p>{r().says}</p>
              <Show when={props.review?.title}>{(title) => <p class="ad-soft">Review now: {title()[roleOf(props.viewer)]}.</p>}</Show>
            </div>
          </Card>
        )}
      </Show>
    </div>
  );
}

/** How long after GitHub said its CI ended a review counts as stuck, in seconds: the proof
 * model's `STUCK_GRACE`. */
const STUCK_GRACE = 120;

/** Which title of the review a person reads: the one their role can act on. */
function roleOf(viewer: Looker | undefined): "read" | "write" | "admin" {
  const role = signedIn(viewer)?.role;
  return role === "admin" ? "admin" : role === "write" ? "write" : "read";
}
