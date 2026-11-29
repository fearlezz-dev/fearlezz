// What the repository page and the home page share: a group of works with its name and what it
// asks of a person in a column of its own, each work's row, its standing as an icon whose shape
// and colour both say it, and a repository's name with its owner quieter than its own.

import { For, type JSX, Show } from "solid-js";
import { ago } from "./ago";
import { Icon, type IconName } from "./icons";
import type { Listed, ListedStanding } from "./proof";
import "./groups.css";

const ICONS: Record<ListedStanding, IconName> = {
  passed: "check",
  failed: "cross",
  waits: "eye",
  running: "spinner",
  cancelled: "stop",
  none: "minus",
};

/** Where a work stands, as an icon in its colour; `word` is what it says to a screen reader. */
export function StateIcon(props: { standing: ListedStanding; word: string; size?: "big" }) {
  return (
    <span class={`r-state is-${props.standing} ${props.size === "big" ? "r-big" : ""}`} role="img" aria-label={props.word} title={props.word}>
      <Icon name={ICONS[props.standing]} size={props.size === "big" ? 20 : 15} />
    </span>
  );
}

/** `owner/name` with the owner quieter. */
export function RepoName(props: { repository: string }) {
  const parts = () => {
    const at = props.repository.indexOf("/");
    return at < 0 ? ["", props.repository] : [props.repository.slice(0, at + 1), props.repository.slice(at + 1)];
  };
  return (
    <span class="r-repo">
      <span class="r-owner">{parts()[0]}</span>
      {parts()[1]}
    </span>
  );
}

/** A group: its name, count and what it asks of a person beside it, its contents to the right.
 * `tone` colours its mark as the works in it stand. */
export function Group(props: {
  title: JSX.Element;
  count?: number | undefined;
  ask?: string | undefined;
  tone?: ListedStanding | "closed" | "plain";
  data?: Record<string, string>;
  id?: string;
  children: JSX.Element;
}) {
  return (
    <section class="r-group" id={props.id} {...(props.data ?? {})}>
      <div class="r-gutter">
        <h2>
          <Show when={props.tone && props.tone !== "plain"}>
            <span class={`r-swatch is-${props.tone}`} aria-hidden="true" />
          </Show>
          {props.title}
          <Show when={props.count !== undefined}>
            <span class="r-count">{props.count}</span>
          </Show>
        </h2>
        <Show when={props.ask}>
          <p>{props.ask}</p>
        </Show>
      </div>
      <div class="r-body">{props.children}</div>
    </section>
  );
}

/** One work, leading to its page: its standing, title, branch, and what it asks of a person;
 * with `repository` its repository is named too. */
export function Row(props: { listed: Listed; now: number; repository?: boolean | undefined }) {
  const standing = () => props.listed.standing;
  const pull = () => props.listed.work.pull;
  const local = () => (props.listed.latest?.source.kind === "local" ? props.listed.latest.source.login || "a developer" : "");
  const failedSoFar = () => (props.listed.latest && props.listed.latest.failed > 0 && standing() !== "failed" ? props.listed.latest.failed : 0);
  return (
    <li class="r-row" data-listed={props.listed.path} data-state={standing()}>
      <a href={props.listed.path}>
        <StateIcon standing={standing()} word={props.listed.word} />
        <span class="r-what">
          <span class="r-title">
            <Show when={pull()} fallback={<span class="r-mono">{props.listed.work.branch}</span>}>
              {(p) => (
                <>
                  <span class="r-num">#{p().number}</span> {p().title}
                </>
              )}
            </Show>
          </span>
          <span class="r-sub">
            <Show when={props.repository}>
              <span class="r-in">
                <RepoName repository={props.listed.work.repository} />
              </span>
            </Show>
            <Show when={pull()}>
              <span class="r-branch">
                <Icon name="branch" size={13} />
                {props.listed.work.branch}
              </span>
            </Show>
            <Show when={local()}>
              <span class="r-tag" data-unproven title="The newest run is a local run: the agent's word, never reviewed">
                local run by {local()}
              </span>
            </Show>
            <Show when={failedSoFar()}>
              <span class="r-tag is-bad">{failedSoFar()} failed so far</span>
            </Show>
          </span>
        </span>
        <span class="r-side">
          <For each={props.listed.waits}>{(w) => <span class="r-ask">{w}</span>}</For>
          <Show when={!props.listed.waits.length}>
            <span class={`r-word is-${standing()}`}>{props.listed.word}</span>
          </Show>
          <span class="r-ago">{ago(props.now - props.listed.active)}</span>
        </span>
      </a>
    </li>
  );
}

/** Works as rows, in one card. */
export function Rows(props: { label: string; works: Listed[]; now: number; repository?: boolean }) {
  return (
    <ol class="r-list" aria-label={props.label}>
      <For each={props.works}>{(listed) => <Row listed={listed} now={props.now} repository={props.repository} />}</For>
    </ol>
  );
}
