// 6. Admin: what the automation could not settle by itself. Stuck work, a weaker proof to
// accept, what GitHub is owed and who may review, each sub block designed when it is empty, and
// one all clear strip when nothing waits. Check again (R) and Accept (A) act on the first row of
// their block; a person who may not use a tool sees it dashed with why. Every tool is also a /
// command.

import {
  For,
  type JSX,
  type Setter,
  type Signal,
  Match,
  Show,
  Switch,
  createComputed,
  createEffect,
  createResource,
  createSignal,
  onCleanup,
  onMount,
} from "solid-js";
import { createStore, reconcile, unwrap } from "solid-js/store";
import {
  type Admin,
  type AdminRead,
  type Checked,
  agoShort,
  allClear,
  bare,
  cannot,
  checkedLine,
  label,
  nextTry,
  owedCount,
  owes,
  stuckLine,
  SWEEP_SENTENCE,
} from "./admin";
import { post } from "./api";
import { DiffLines } from "./DiffLines";
import { keepFocus } from "./focus";
import { Fill } from "./Ghost";
import { Icon } from "./icons";
import { Button, LinkButton } from "./parts/Button";
import { Card } from "./parts/Card";
import { Loader } from "./parts/Loader";
import { Mark } from "./parts/Mark";
import { Measure } from "./parts/Measure";
import { whileSeen } from "./reading";
import { NO_ACCEPT, type Weakened, accept } from "./review";
import { commands } from "./shell/commands";
import { paletteOpen, typing } from "./shell/Palette";
import "./admin.css";

/** What the host says of the admin section: its answer, or that the person must sign in. */
type Read = { kind: "admin"; admin: Admin } | { kind: "signed-out" };

async function adminOf(repository: string): Promise<Read> {
  const answer = await fetch(`/api/v2/admin/${repository}`, {
    credentials: "same-origin",
  });
  if (answer.status === 401) return { kind: "signed-out" };
  if (!answer.ok) throw new Error(`the host answered ${answer.status}`);
  return { kind: "admin", admin: (await answer.json()) as Admin };
}

/** How long a shown page keeps what the host said of Admin, in milliseconds. */
const EVERY = 60_000;

/** Keeps what was read as one store, so that reading it again changes only what differs: a row
 * stays, and so does the focus on it. */
function kept<T>(first: T): Signal<T> {
  const [store, setStore] = createStore<{ said: T }>({ said: first });
  const set = (next: unknown) => {
    const said = (typeof next === "function" ? next(unwrap(store.said)) : next) as T;
    setStore("said", reconcile(said, { key: "path" }));
    return store.said;
  };
  return [() => store.said, set as Setter<T>];
}

/** What an accept of `w` is of: its run, its commit and exactly what it weakens. */
const proofOf = (w: Admin["weaker"][number]) =>
  JSON.stringify([w.run, w.head, w.weakened]);

/** What answers Enter by itself when it has the focus. */
const CONTROL = "a[href], button, input, textarea, select, summary, [contenteditable]";

/** The roles GitHub gives and what each may do here. */
const ROLES: {
  role: "admin" | "write" | "read";
  github: string;
  here: string;
}[] = [
  {
    role: "admin",
    github: "admin",
    here: "all a writer may, and accept a weaker proof",
  },
  {
    role: "write",
    github: "write",
    here: "verdicts, notes, shares, Check again",
  },
  { role: "read", github: "read", here: "look only" },
];

/** The keys the section answers while it has rows to act on, for the page's foot. */
export function adminKeys(admin: Admin | undefined): [string, string][] {
  if (!admin) return [];
  const keys: [string, string][] = [];
  if (admin.stuck.length && !cannot(admin.role, "write"))
    keys.push(["R", "check again"]);
  if (admin.weaker[0]?.run && !cannot(admin.role, "admin"))
    keys.push(["A", "accept"]);
  return keys;
}

export function AdminSection(props: {
  repository: string;
  now: number;
  /** Told what the section knows, each time that changes. */
  onRead?: (read: AdminRead) => void;
  sheet: (
    title: string,
    sum: JSX.Element | undefined,
    body: JSX.Element,
  ) => JSX.Element;
}) {
  // Whether the last read, one nobody asked for, failed: what is shown is then from before.
  const [old, setOld] = createSignal(false);
  const [read, { refetch, mutate }] = createResource(
    () => props.repository,
    async (repository) => {
      const said = await adminOf(repository);
      setOld(false);
      return said;
    },
    { storage: kept },
  );
  const admin = () => {
    const r = read.error ? undefined : read();
    return r?.kind === "admin" ? r.admin : undefined;
  };
  // Nothing to show until the host answers. While it is asked again the resource keeps its error,
  // and also what it answered before that; read again after a good answer, that stays shown.
  const asking = () => read.loading && (!!read.error || !read.latest);
  const known = (): AdminRead => {
    if (asking()) return { kind: "loading" };
    if (read.error) return { kind: "failed" };
    const said = read() ?? { kind: "loading" };
    return said.kind === "admin" && old() ? { ...said, old: true } : said;
  };
  createEffect(() => props.onRead?.(known()));
  // Asks the host again. That takes Try again away, whoever asked: the focus it had goes on to
  // its section.
  let asked = 0;
  const reload = () => {
    asked++;
    const section = document.getElementById("section-admin");
    if (document.activeElement?.matches("[data-retry]") && section?.contains(document.activeElement)) section.focus({ preventScroll: true });
    void refetch();
  };
  // What Check again said last, by the work it checked, and what is being sent now.
  const [checked, setChecked] = createSignal<{
    path: string;
    said: Checked | { error: string };
  }>();
  const [busy, setBusy] = createSignal("");
  const [error, setError] = createSignal("");

  const checkAgain = async (branch: string | undefined, path: string) => {
    setBusy(path);
    setError("");
    const said = await post<Checked>(
      "/api/v2/check",
      branch
        ? { repository: props.repository, branch }
        : { repository: props.repository },
    );
    setBusy("");
    if (!said.ok) setError(said.error);
    else if (branch) setChecked({ path, said: said.answer });
    reload();
  };
  const sendNow = async () => {
    setBusy("owed");
    setError("");
    const said = await post("/api/v2/owed/send", {
      repository: props.repository,
    });
    setBusy("");
    if (!said.ok) setError(said.error);
    reload();
  };
  const acceptOf = async (run: string, path: string, shown: Weakened) => {
    setBusy(path);
    setError((await accept(run, shown)) ?? "");
    setBusy("");
    reload();
  };

  // Accepting a weaker proof is asked first, in place, with the TOML still in view: A, the
  // button and /accept only ask, with the focus on Cancel. Only Accept itself accepts, by a click or
  // by Enter while it has the focus; Esc or Enter on Cancel takes the ask back. The question is of
  // the proof shown when it was asked, copied since reading again changes a row in
  // place, and only that run is ever accepted, for what was shown of it.
  const [confirming, setConfirming] = createSignal<{
    path: string;
    run: string;
    proof: string;
    shown: Weakened;
  }>();
  const askAccept = (w: Admin["weaker"][number]) => {
    if (!w.run) return;
    const shown = { head: w.head, weakened: structuredClone(unwrap(w.weakened)) };
    setConfirming({ path: w.path, run: w.run, proof: proofOf(w), shown });
    const row = document.querySelector(`[data-weaker-work="${CSS.escape(w.branch)}"]`);
    row?.querySelector<HTMLElement>("[data-accept-no]")?.focus({ preventScroll: true });
    row?.scrollIntoView({ block: "nearest" });
  };
  // Ends a question: the focus its buttons had goes on to the section.
  const endQuestion = () => {
    if (document.activeElement?.closest("[data-accept-confirm]"))
      document.getElementById("section-admin")?.focus({ preventScroll: true });
    setConfirming(undefined);
  };
  // The question ends once that very proof is no longer shown, whoever had Admin read again, and
  // does not come back with it. Computed, so before the page takes its buttons away: an effect
  // comes after, when the focus is lost already.
  createComputed(() => {
    const c = confirming();
    if (c && !admin()?.weaker.some((w) => w.path === c.path && proofOf(w) === c.proof))
      endQuestion();
  });
  // The row asked about may move while Cancel has the focus.
  keepFocus(() => admin()?.weaker.map((w) => w.path).join("\n"));
  // Read again by itself, one read at a time, so that the top of the page stays true. It changes
  // what is shown only once it answers. An answer is let go of when a read somebody asked for
  // overtook it. Failed or loading, the section has its own way on.
  let reading = false;
  whileSeen(
    () => {
      if (reading || read.loading || read.error) return;
      const before = asked;
      const late = () => asked !== before;
      reading = true;
      adminOf(props.repository)
        .then(
          (said) => {
            if (late()) return;
            setOld(false);
            mutate(said);
          },
          () => {
            if (late()) return;
            // What is shown stays, but may no longer be what waits.
            endQuestion();
            setOld(true);
          },
        )
        .finally(() => (reading = false));
    },
    () => EVERY,
  );
  const confirmed = () => {
    const c = confirming();
    if (!c) return;
    // Some browsers give a button no focus when it is clicked, so it may be nowhere already.
    if (document.activeElement === document.body)
      document.getElementById("section-admin")?.focus({ preventScroll: true });
    endQuestion();
    void acceptOf(c.run, c.path, c.shown);
  };
  createEffect(() => {
    if (!confirming()) return;
    // Taken before the page's own keys, so Esc never also leaves the page.
    const keys = (e: KeyboardEvent) => {
      if (paletteOpen() || e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key !== "Enter" && e.key !== "Escape") return;
      // Enter is of the control that has the focus: only one of the question's own answers it.
      // With the focus nowhere, as when the button that had it went away, it answers nothing.
      const control = e.target instanceof Element ? e.target.closest(CONTROL) : null;
      if (e.key === "Enter" && control && !control.closest("[data-accept-confirm]")) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      // A held key repeats, also the Enter that asked: only a press of its own answers.
      if (e.repeat) return;
      if (e.key === "Escape" || control?.matches("[data-accept-no]")) endQuestion();
      else if (control?.matches("[data-accept-yes]")) confirmed();
    };
    document.addEventListener("keydown", keys, true);
    onCleanup(() => document.removeEventListener("keydown", keys, true));
  });

  // R checks the first stuck work again, A asks to accept the first weaker proof: what the
  // buttons with those keys press.
  onMount(() => {
    const keys = (e: KeyboardEvent) => {
      if (
        paletteOpen() ||
        e.defaultPrevented ||
        e.metaKey ||
        e.ctrlKey ||
        e.altKey ||
        typing(e.target)
      )
        return;
      // Only the plain letters: Shift+A or a stray capital never accepts a weaker proof.
      const button =
        e.key === "r"
          ? "[data-check-again]"
          : e.key === "a"
            ? "[data-admin-accept]"
            : undefined;
      const pressed =
        button &&
        document.querySelector<HTMLButtonElement>(`${button}:not(:disabled)`);
      if (!pressed) return;
      e.preventDefault();
      pressed.click();
    };
    document.addEventListener("keydown", keys);
    onCleanup(() => document.removeEventListener("keydown", keys));
  });

  // Every tool is also a / command, saying why when the person may not run it.
  createEffect(() => {
    const a = admin();
    if (!a) return;
    const write = cannot(a.role, "write");
    const adminOnly = cannot(a.role, "admin");
    const entries = [
      ...a.stuck.map((s) => ({
        id: `check-again:${s.path}`,
        kind: "command" as const,
        title: `/check again ${s.pull ?? s.branch}`,
        detail: write ?? label(s),
        words: "stuck",
        ...(write ? { why: write } : {}),
        run: () => void checkAgain(s.branch, s.path),
      })),
      {
        id: "check-all-again",
        kind: "command" as const,
        title: "/check all again",
        detail: write ?? `every open work of ${props.repository}`,
        ...(write ? { why: write } : {}),
        run: () => void checkAgain(undefined, "all"),
      },
      ...a.weaker.map((w) => ({
        id: `accept:${w.path}`,
        kind: "command" as const,
        title: `/accept ${w.pull ?? w.branch}`,
        detail: adminOnly ?? `the weaker proof of ${label(w)}`,
        ...(adminOnly || !w.run ? { why: adminOnly ?? "no CI run can be accepted now" } : {}),
        run: () => askAccept(w),
      })),
      {
        id: "owed",
        kind: "command" as const,
        title: "/owed",
        detail: owes(a.owed)
          ? `${owedCount(a.owed) || "refused records"} owed to GitHub`
          : "nothing owed to GitHub",
        run: () =>
          document
            .getElementById("section-admin")
            ?.querySelector<HTMLElement>("[data-owed]")
            ?.scrollIntoView({ block: "center" }),
      },
    ];
    onCleanup(commands.add(...entries));
  });

  return (
    <Switch>
      <Match when={asking()}>
        {props.sheet("Admin", undefined, <Loader rows={3} label="Loading" />)}
      </Match>
      <Match when={read.error}>
        {props.sheet(
          "Admin",
          undefined,
          <Fill
            pen
            icon={<Icon name="alert" />}
            action={
              <Button kind="text" onClick={reload} data-retry>
                Try again
              </Button>
            }
          >
            What waits here could not be loaded.
          </Fill>,
        )}
      </Match>
      <Match when={read()?.kind === "signed-out"}>
        {props.sheet(
          "Admin",
          "What the automation could not settle by itself.",
          <Fill
            icon={<Icon name="eye" />}
            action={
              <LinkButton
                kind="text"
                href={`/login?next=${encodeURIComponent(location.pathname)}`}
              >
                Sign in
              </LinkButton>
            }
          >
            Sign in to see what waits on this repository.
          </Fill>,
        )}
      </Match>
      <Match when={admin()}>
        {(a) => (
          <div class="ad" data-admin data-clear={String(allClear(a()))}>
            <Show
              when={!allClear(a())}
              fallback={
                <Clear
                  admin={a()}
                  now={props.now}
                  busy={busy() === "all"}
                  onCheckAll={() => void checkAgain(undefined, "all")}
                />
              }
            >
              <header class="ad-head">
                <h2>
                  <span class="rp-n">6</span>Admin
                </h2>
                <p>What the automation could not settle by itself.</p>
              </header>
              <Stuck
                admin={a()}
                now={props.now}
                busy={busy()}
                checked={checked()}
                onCheck={(s) => void checkAgain(s.branch, s.path)}
              />
              <Weaker
                admin={a()}
                busy={busy()}
                confirming={confirming()?.path}
                onAccept={askAccept}
                onConfirm={confirmed}
                onCancel={endQuestion}
              />
              <Owed
                admin={a()}
                now={props.now}
                busy={busy() === "owed"}
                onSend={() => void sendNow()}
              />
            </Show>
            <Show when={error()}>
              <p class="ad-error" role="alert">
                {error()}
              </p>
            </Show>
            <Roles admin={a()} now={props.now} />
          </div>
        )}
      </Match>
    </Switch>
  );
}

/** Nothing stuck, nothing owed, nothing to accept: one strip says so, with when the sweep last
 * looked, and Check all again. */
function Clear(props: {
  admin: Admin;
  now: number;
  busy: boolean;
  onCheckAll: () => void;
}) {
  const why = () => cannot(props.admin.role, "write");
  const swept = () => {
    const { at, open } = props.admin.swept;
    const works = `${open} open ${open === 1 ? "work" : "works"}`;
    return at == null
      ? "Fearlezz has not looked yet."
      : `Last looked ${agoShort(props.now - at)}, at ${works}.`;
  };
  return (
    <section class="ad-clear" data-all-clear>
      <h2 class="ad-strip">
        <span>
          <span class="rp-n">6</span>Admin
        </span>
        <Mark level="strong" tone="ok" seed="all clear">
          all clear
        </Mark>
      </h2>
      <div class="ad-clear-in">
        <p>
          <b>Nothing stuck, nothing owed, nothing to accept.</b>
          <span class="ad-soft">{swept()}</span>
        </p>
        <span class="ad-act">
          <Button
            kind="outline"
            disabled={!!why() || props.busy}
            onClick={() => props.onCheckAll()}
            data-check-all
            title={why()}
          >
            {props.busy ? "Asking GitHub" : "Check all again"}
          </Button>
          <Show when={why()}>{(w) => <span class="ad-soft">{w()}</span>}</Show>
        </span>
      </div>
    </section>
  );
}

function Stuck(props: {
  admin: Admin;
  now: number;
  busy: string;
  checked: { path: string; said: Checked | { error: string } } | undefined;
  onCheck: (s: Admin["stuck"][number]) => void;
}) {
  const why = () => cannot(props.admin.role, "write");
  const n = () => props.admin.stuck.length;
  return (
    <Show
      when={n() > 0}
      fallback={
        <Card
          level="quiet"
          title="Stuck work"
          count={<code>/check again</code>}
        >
          <p class="ad-empty" data-stuck-empty>
            Nothing stuck: every review settled once GitHub said its CI ended.
          </p>
        </Card>
      }
    >
      <Card
        level="needs"
        title="Stuck work"
        count={
          <Mark level="strong" seed="stuck">
            {n()} stuck
          </Mark>
        }
      >
        <ol class="ad-rows" data-stuck>
          <For each={props.admin.stuck}>
            {(s, i) => (
              <li class="ad-row" data-stuck-work={s.branch}>
                <div class="ad-row-main">
                  <a class="ad-name" href={s.path}>
                    {label(s)}
                  </a>
                  <span class="ad-why">{stuckLine(s.stuck, props.now)}</span>
                </div>
                <span class="ad-act">
                  <Show
                    when={i() === 0}
                    fallback={
                      <Button
                        kind="outline"
                        disabled={!!why() || props.busy === s.path}
                        onClick={() => props.onCheck(s)}
                        title={why()}
                      >
                        Check again
                      </Button>
                    }
                  >
                    <Button
                      kind="filled"
                      keyHint={why() ? undefined : "R"}
                      disabled={!!why() || props.busy === s.path}
                      onClick={() => props.onCheck(s)}
                      data-check-again
                      title={why()}
                    >
                      {props.busy === s.path ? "Asking GitHub" : "Check again"}
                    </Button>
                  </Show>
                </span>
              </li>
            )}
          </For>
        </ol>
        <p class="ad-note">
          {why() ?? "Check again asks GitHub right now."} {SWEEP_SENTENCE}
        </p>
        <Show when={props.checked}>
          {(c) => <CheckedLine said={c().said} />}
        </Show>
      </Card>
    </Show>
  );
}

/** What the last Check again found, on the repository page. */
function CheckedLine(props: { said: Checked | { error: string } }) {
  const line = () => {
    const said = props.said;
    if ("error" in said) return undefined;
    if (!said.checked || !said.review)
      return {
        mark: "asked",
        tone: "quiet" as const,
        says: "GitHub has not answered yet; the page updates when it does.",
      };
    return checkedLine(said.review.state, said.review.stuck);
  };
  return (
    <Show when={line()}>
      {(l) => (
        <p class="ad-checked" data-checked role="status">
          <span class="ad-soft">Checked again, just now:</span>
          <Mark
            level={l().tone === "quiet" ? "quiet" : "strong"}
            tone={l().tone === "ok" ? "ok" : "pen"}
            seed="checked"
          >
            {l().mark}
          </Mark>
          <span>{l().says}</span>
        </p>
      )}
    </Show>
  );
}

function Weaker(props: {
  admin: Admin;
  busy: string;
  confirming: string | undefined;
  onAccept: (w: Admin["weaker"][number]) => void;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const why = () => cannot(props.admin.role, "admin");
  return (
    <Show
      when={props.admin.weaker.length > 0}
      fallback={
        <Card
          level="quiet"
          title="Weaker proof to accept"
          count={<code>/accept</code>}
        >
          <p class="ad-empty" data-weaker-empty>
            Nothing to accept: no open work weakens the proof its base branch
            asks for.
          </p>
        </Card>
      }
    >
      <Card
        level="normal"
        title="Weaker proof to accept"
        count={
          <code>
            /accept{" "}
            {props.admin.weaker[0]?.pull ?? props.admin.weaker[0]?.branch}
          </code>
        }
      >
        <ol
          class="ad-rows"
          data-weaker
          // Once a question is answered a link takes its buttons' place, of its own work or, on a
          // narrow page, of the next: the second click of a double click on one follows neither.
          onClick={(e) => {
            if (e.detail > 1 && e.target.closest("a")) e.preventDefault();
          }}
        >
          <For each={props.admin.weaker}>
            {(w, i) => (
              <li class="ad-row ad-weaker" data-weaker-work={w.branch}>
                <div class="ad-row-main">
                  <span class="ad-line">
                    <a class="ad-name" href={w.path}>
                      {label(w)}
                    </a>
                    <Mark level="normal" seed={`weaker ${w.path}`}>
                      weaker
                    </Mark>
                  </span>
                  <For each={w.weakened}>
                    {(part) => (
                      <div class="ad-part">
                        <code class="ad-part-name">
                          {"check" in part ? part.check : part.setting}
                        </code>
                        <span class="ad-soft">{part.hows.map(bare).join(", ")}</span>
                        <DiffLines was={part.was} now={part.now} />
                      </div>
                    )}
                  </For>
                  <p class="ad-means">
                    Fearlezz can't tell if it still proves as much. Accept only if
                    it does.
                  </p>
                  <Show when={!w.run}>
                    <p class="ad-means" data-accept-none>
                      {NO_ACCEPT}
                    </p>
                  </Show>
                </div>
                <Show
                  when={props.confirming !== w.path}
                  fallback={
                    <span
                      class="ad-act ad-act-col ad-confirm"
                      data-accept-confirm
                      role="alertdialog"
                      aria-label="Accept the weaker proof"
                      aria-describedby="accept-means"
                      // A press beside its buttons, as the second of two where the one that asked
                      // was, leaves the focus on them.
                      onMouseDown={(e) =>
                        !e.target.closest("button") && e.preventDefault()
                      }
                    >
                      <span class="ad-confirm-ask" id="accept-means">
                        Sure? Its proof job runs again.
                      </span>
                      <span class="ad-act ad-confirm-acts">
                        <Button
                          kind="filled"
                          // It lies apart from the button that asked (admin.css); should they ever
                          // meet, the second click of a double click is still no answer, and
                          // leaves the focus on Cancel.
                          onMouseDown={(e) => e.detail > 1 && e.preventDefault()}
                          onClick={(e) => e.detail < 2 && props.onConfirm()}
                          data-accept-yes
                        >
                          Accept
                        </Button>
                        <Button
                          kind="text"
                          keyHint="Esc"
                          onClick={() => props.onCancel()}
                          data-accept-no
                        >
                          Cancel
                        </Button>
                      </span>
                    </span>
                  }
                >
                  <span class="ad-act ad-act-col">
                    <Button
                      kind={i() === 0 ? "filled" : "outline"}
                      keyHint={i() === 0 && !why() && w.run ? "A" : undefined}
                      disabled={!!why() || !w.run || props.busy === w.path}
                      onClick={() => props.onAccept(w)}
                      title={why()}
                      {...(i() === 0 ? { "data-admin-accept": "" } : {})}
                    >
                      Accept
                    </Button>
                    <LinkButton kind="text" href={w.path}>
                      Open the work
                    </LinkButton>
                  </span>
                </Show>
              </li>
            )}
          </For>
        </ol>
        <Show when={why()}>{(w) => <p class="ad-note">{w()}</p>}</Show>
      </Card>
    </Show>
  );
}

function Owed(props: {
  admin: Admin;
  now: number;
  busy: boolean;
  onSend: () => void;
}) {
  const owed = () => props.admin.owed;
  const why = () => cannot(props.admin.role, "write");
  return (
    <Show
      when={owes(owed())}
      fallback={
        <Card level="quiet" title="Owed to GitHub" count={<code>/owed</code>}>
          <p class="ad-empty" data-owed data-owed-empty>
            Nothing owed: GitHub confirmed every check run and comment.
          </p>
        </Card>
      }
    >
      <Card level="normal" title="Owed to GitHub" count={<code>/owed</code>}>
        <div class="ad-owed" data-owed>
          <Show when={owedCount(owed())}>
            {(count) => (
              <p>
                <b>{count()}</b>
                <Show when={owed().error}>
                  {(error) => (
                    <span class="ad-soft">
                      {" "}
                      · last try{" "}
                      {agoShort(
                        props.now - (owed().tried_at ?? props.now),
                      )}: {error()}
                    </span>
                  )}
                </Show>
              </p>
            )}
          </Show>
          <Show when={nextTry(owed(), props.now)}>
            {(next) => <Measure>{next()}</Measure>}
          </Show>
          {/* Not of a refused one: it is not tried again by itself. */}
          <Show when={owedCount(owed())}>
            <p class="ad-note">
              Nothing is lost. Fearlezz tries until GitHub confirms it.
            </p>
          </Show>
          <For each={owed().blocked}>
            {(b) => (
              <p class="ad-blocked">
                <Mark level="normal" seed={`blocked ${b.pull}`}>
                  refused
                </Mark>
                <span>
                  The {b.kind === "check_run" ? "check run" : "comment"} of pull{" "}
                  {b.pull}: {b.why}
                </span>
              </p>
            )}
          </For>
          <span class="ad-act">
            <Button
              kind="outline"
              disabled={!!why() || props.busy}
              onClick={() => props.onSend()}
              data-send-now
              title={why()}
            >
              {props.busy ? "Sending" : "Send now"}
            </Button>
            <Show when={why()}>
              {(w) => <span class="ad-soft">{w()}</span>}
            </Show>
          </span>
        </div>
      </Card>
    </Show>
  );
}

function Roles(props: { admin: Admin; now: number }) {
  const read = () => props.admin.roles?.read_at;
  return (
    <Card
      level="quiet"
      title="Who may review"
      count={
        <span>
          {read() != null
            ? `from GitHub, read ${agoShort(props.now - read()!)}`
            : "from GitHub"}
        </span>
      }
    >
      <Show
        when={props.admin.roles}
        fallback={
          <p class="ad-empty" data-roles-hidden>
            GitHub shows who may review to people with write access.
          </p>
        }
      >
        {(roles) => (
          <>
            <table class="ad-table" data-roles>
              <thead>
                <tr>
                  <th scope="col">role on GitHub</th>
                  <th scope="col">may here</th>
                  <th scope="col">who</th>
                </tr>
              </thead>
              <tbody>
                <For each={ROLES}>
                  {(r) => (
                    <tr data-role={r.role}>
                      <th scope="row">{r.github}</th>
                      <td>{r.here}</td>
                      <td class="ad-who">
                        {roles()[r.role].length ? (
                          roles()[r.role].join(", ")
                        ) : (
                          <span class="ad-soft">nobody</span>
                        )}
                      </td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
            <p class="ad-note">
              Roles are GitHub's. Change them on GitHub; this page reads them
              again within 5 minutes.
            </p>
          </>
        )}
      </Show>
    </Card>
  );
}
