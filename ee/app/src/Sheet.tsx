// What the repositories page and a repository's page share: a sheet under its title strip, where
// a work stands as a mark, a repository's name with its owner quieter, and the jump to a section
// of the page's one scrolling region.

import { type JSX, Show } from "solid-js";
import { Mark, type MarkLevel, type MarkTone } from "./parts/Mark";
import type { Listed } from "./proof";
import { conflictOf, wordOf } from "./repository";
import "./repository.css";

/** A sheet with its title strip: the section's number in chalk, its title, and a summary. */
export function Sheet(props: { n?: number | undefined; title: string; sum?: JSX.Element; children: JSX.Element }) {
  return (
    <div class="rp-sheet">
      <h2 class="rp-strip">
        <span>
          <Show when={props.n}>
            <span class="rp-n">{props.n}</span>
          </Show>
          {props.title}
        </span>
        <Show when={props.sum}>
          <span class="rp-sum">{props.sum}</span>
        </Show>
      </h2>
      <div class="rp-in">{props.children}</div>
    </div>
  );
}

/** How a work's label is drawn, by the style's marks: filled in pen for what asks for attention
 * (it waits on a person, or it failed, stopped or conflicts), filled in ok when it passed, and
 * corner ticks for what is not important yet (running, nothing yet). */
function standingMark(standing: Listed["standing"]): { level: MarkLevel; tone: MarkTone } {
  if (standing === "passed") return { level: "strong", tone: "ok" };
  if (standing === "running" || standing === "none") return { level: "quiet", tone: "pen" };
  return { level: "strong", tone: "pen" };
}

/** Where a work stands, as a mark, which says so when it is only how a local run went. */
export function Standing(props: { listed: Listed }) {
  const mark = () => standingMark(props.listed.standing);
  return (
    <Mark level={mark().level} tone={mark().tone} seed={props.listed.path}>
      {wordOf(props.listed)}
    </Mark>
  );
}

/** The mark of what only a local run says: that it is one, never how it went, since it proves nothing. */
export function LocalRun(props: { seed: string }) {
  return (
    <Mark level="quiet" seed={props.seed}>
      local run
    </Mark>
  );
}

/** The mark that CI failed a pull request's newest commit, beside a newest run that is a local one. */
export function FailedCi(props: { seed: string }) {
  return (
    <Mark level="quiet" seed={props.seed}>
      CI failed
    </Mark>
  );
}

/** The base a work conflicts with, as a mark beside where it stands; nothing when it merges. */
export function Conflict(props: { listed: Listed }) {
  return (
    <Show when={conflictOf(props.listed)}>
      {(base) => (
        <span class="rp-conflict" data-conflict={base()} title={`GitHub cannot merge it into ${base()} until a push resolves the conflict`}>
          <Mark level="strong" seed={`${props.listed.path} conflict`}>
            conflicts with {base()}
          </Mark>
        </span>
      )}
    </Show>
  );
}

/** `owner/name` with the owner quieter. */
export function RepositoryName(props: { repository: string }) {
  const at = () => props.repository.indexOf("/") + 1;
  return (
    <>
      <span class="rp-owner">{props.repository.slice(0, at())}</span>
      {props.repository.slice(at())}
    </>
  );
}

/** Scrolls the page's region to section `id` and hands it the focus, so a screen reader says
 * where it is; at once under reduced motion. */
export function jump(id: string) {
  const section = document.getElementById(`section-${id}`);
  const region = section?.closest<HTMLElement>(".bp-shell-content");
  if (!section || !region) return;
  const top = section.getBoundingClientRect().top - region.getBoundingClientRect().top + region.scrollTop;
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  region.scrollTo({ top, behavior: still ? "auto" : "smooth" });
  section.focus({ preventScroll: true });
}

/** Slides the row of `link` until all of it shows, once the keyboard is on it: a browser leaves a
 * link that shows in part where it is. A press never slides it, so nothing moves under a finger. */
function slideTo(link: HTMLElement) {
  const row = link.parentElement;
  if (!row || !link.matches(":focus-visible")) return;
  const [at, room] = [link.getBoundingClientRect(), row.getBoundingClientRect()];
  if (at.left < room.left) row.scrollLeft -= Math.ceil(room.left - at.left);
  else if (at.right > room.right) row.scrollLeft += Math.ceil(at.right - room.right);
}

/** The page's sections as links beside its name, each with the key that jumps to it. */
export function Jumps(props: { sections: readonly { id: string; short: string }[] }) {
  return (
    <nav class="rp-jumps" aria-label="Sections">
      {props.sections.map((s, i) => (
        <a
          href={`#section-${s.id}`}
          data-jump={s.id}
          onFocus={(e) => slideTo(e.currentTarget)}
          onClick={(e) => {
            e.preventDefault();
            jump(s.id);
          }}
        >
          <kbd>{i + 1}</kbd>
          {s.short}
        </a>
      ))}
    </nav>
  );
}
