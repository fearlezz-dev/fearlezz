// The person's space as the needs you screens, the board's tree and an effort's page are shown
// it: agent sessions at work on a redesign, a release and a home server, their asks, the efforts
// they are attached to and what happened in them. Times are milliseconds, as the track model
// keeps them; every world shares the same clock (`NOW`).

import type { Detail, Worked } from "../src/effort";
import type { Shown } from "../src/space";
import type { Event, Row, Tree, Wait, WaitKind } from "../src/track";
import { NOW, type World } from "./host";
import { SVG, screen } from "./screens";
import { HOME_STATES } from "./states";

const MS = NOW * 1000;
const MIN = 60_000;
const HOUR = 60 * MIN;
const FEARLEZZ = "seamlezz/fearlezz";

const session = (id: string, title: string, more: Partial<Shown> & Pick<Shown, "standing">): Shown =>
  ({
    key: { agent: "claude_code", id },
    place: { repository: FEARLEZZ, branch: `feat/${id}`, folder: "fearlezz" },
    title,
    started: MS - 5 * HOUR,
    last: MS - 2 * MIN,
    since: MS - 2 * MIN,
    turns: 6,
    ...more,
  }) as Shown;

const said = (id: string, words: string, ago: number, agent: Shown["key"]["agent"] = "claude_code") => ({ word: { session: { agent, id }, words, at: MS - ago } });

export const SETTINGS = session("settings", "Settings and admin", {
  standing: "needs_you",
  why: "input",
  since: MS - 2 * HOUR,
  last: MS - 2 * HOUR,
  work: `/${FEARLEZZ}/pull/137`,
  ...said(
    "settings",
    "CI passed on #137 and I checked its 126 pictures against the mockups. Merging needs your OK, since it's a new PR.",
    2 * HOUR,
  ),
});
const FLAKY = session("flaky", "Flaky host tests", { standing: "needs_you", why: "input", since: MS - 14 * MIN, work: `/${FEARLEZZ}/pull/138`, ...said("flaky", "400 of 400 green, PR 138 open.", 14 * MIN) });
export const REDRAW = session("redraw", "Work page redraw", { standing: "working", last: MS - 3 * MIN, work: `/${FEARLEZZ}/pull/140`, ...said("redraw", "Drawing the stuck sheet in pen.", 3 * MIN) });
export const NOTIFY = session("notify", "Notifications design", { standing: "needs_you", why: "input", since: MS - 25 * MIN, ...said("notify", "Email per ask, or a digest?", 25 * MIN) });
const WAITS = session("waits", "Waits and inbox", { standing: "working", last: MS - MIN, ...said("waits", "Waits table and MCP tool done, inbox next.", MIN) });
export const RELEASE = {
  ...session("release", "Release 0.10", { standing: "needs_you", why: "input", since: MS - 5 * MIN }),
  key: { agent: "codex", id: "release" },
} as Shown;
const PICTURES = session("pictures", "Work page pictures", { standing: "needs_you", why: "input", since: MS - HOUR, work: `/${FEARLEZZ}/pull/141` });
const DOCS = session("docs", "Docs site header", { standing: "needs_you", why: "input", since: MS - 40 * MIN, place: { repository: "seamlezz/site", branch: "feat/header", folder: "site" } });
const BUMP = session("bump", "Nix shell bump", { standing: "needs_you", why: "input", since: MS - 8 * MIN, place: { repository: "seamlezz/nix-config", branch: "chore/shell", folder: "nix-config" } });
const COMPARE = session("compare", "Drop old compare test", {
  standing: "needs_you",
  why: "input",
  since: MS - HOUR,
  work: `/${FEARLEZZ}/pull/139`,
  ...said("compare", "The old compare test duplicates the fixture test; dropping it makes the tests check read one file fewer.", HOUR),
});
export const HOME = session("home", "Home server apply", {
  standing: "needs_you",
  why: "input",
  since: MS - HOUR,
  place: { repository: "seamlezz/nix-config", branch: "main", folder: "nix-config" },
  ...said("home", "Pushed, needs sudo to apply.", HOUR),
});
export const ROUTER = session("router", "Router firmware", {
  standing: "quiet",
  since: MS - HOUR,
  last: MS - HOUR,
  place: { repository: "seamlezz/nix-config", branch: "feat/router", folder: "nix-config" },
  ...said("router", "Firmware built; flashing needs the router in reach.", HOUR),
});
export const ENDED = session("shipped", "Release 0.9.1", { standing: "ended", since: MS - 3 * HOUR, last: MS - 3 * HOUR, ...said("shipped", "Released 0.9.1 and its notes.", 3 * HOUR) });

const SESSIONS = [SETTINGS, FLAKY, REDRAW, NOTIFY, WAITS, RELEASE, PICTURES, DOCS, BUMP, COMPARE, HOME, ROUTER, ENDED];

let ids = 0;
const wait = (s: Shown, kind: WaitKind, words: string, ago: number, more: Partial<Wait> = {}): Wait =>
  ({
    id: ++ids,
    by: "session",
    session: s.key,
    n: ids,
    kind,
    ask: { words },
    since: MS - ago,
    closes: kind === "question" ? "choice" : "yes_no",
    version: 1,
    ...more,
  }) as Wait;

/** An ask of the pull request `pull` that session `s` works on, as the host's asks from works
 * open it: no session asked, so no message of its own. */
const ofWork = (s: Shown, pull: number, title: string, kind: WaitKind, words: string, ago: number): Wait => {
  const repository = s.place.repository!;
  return {
    id: ++ids,
    by: "work",
    work: { work: `w${pull}`, repository, branch: s.place.branch!, pull, title, head: `${pull}`.padEnd(40, "a"), path: `/${repository}/pull/${pull}` },
    kind,
    ask: { words },
    since: MS - ago,
    closes: "yes_no",
    version: 1,
  };
};

export const MERGE = ofWork(SETTINGS, 137, "Settings and admin", "merge", "Merge “Settings and admin”", 2 * HOUR);
const MERGE_FLAKY = ofWork(FLAKY, 138, "Flaky host tests", "merge", "Merge “Flaky host tests”", 14 * MIN);
const LOOK = ofWork(PICTURES, 141, "Work page pictures", "look", "84 pictures changed: 12 groups and 9 on their own.", HOUR);
const LOOK_DOCS = ofWork(DOCS, 12, "Docs site header", "look", "Header colours changed in 6 pictures.", 40 * MIN);
const LOOK_BUMP = ofWork(BUMP, 31, "Nix shell bump", "look", "Terminal prompt changed in 2 pictures.", 8 * MIN);
const ACCEPT = ofWork(COMPARE, 139, "Drop old compare test", "accept", "Weaker proof: one check's tests run fewer files.", HOUR);
export const QUESTION = wait(NOTIFY, "question", "Email per ask, or one digest per hour?", 25 * MIN, {
  ask: {
    words: "Email per ask, or one digest per hour?",
    options: [{ label: "Per ask" }, { label: "Digest per hour" }, { label: "Blockers at once, rest batched", about: "A merge never waits an hour; the rest comes once an hour." }],
    recommended: 2,
  },
  last_message:
    "Per ask is fast but noisy on a busy day (yesterday had 31 asks). A digest is calm, but a merge could wait an hour. I'd send blockers at once and batch the rest.",
});
const QUESTION_RELEASE = wait(RELEASE, "question", "Tag now or wait for 138?", 5 * MIN, {
  ask: { words: "Tag now or wait for 138?", options: [{ label: "Tag now" }, { label: "Wait for 138" }], recommended: 1 },
});
export const BY_HAND = wait(HOME, "by_hand", "Run sudo nixos-rebuild switch. It needs your password.", HOUR, {
  last_message: "The config is pushed and builds. Applying it needs sudo on the server, which I can't do from here.",
});
export const PERMISSION = wait(WAITS, "permission", "Bash: git push --force-with-lease origin feat/waits", 2 * MIN, {
  last_message: "Rebased onto main after the merge; pushing the branch again.",
});
export const FULL_SEND = wait(RELEASE, "full_send", "full send", 30_000, {
  last_message: "The release is a dozen small steps that each need a yes. Full send would let me finish it while you are away.",
});

const WAITED = [MERGE, MERGE_FLAKY, LOOK, LOOK_DOCS, LOOK_BUMP, ACCEPT, QUESTION, QUESTION_RELEASE, BY_HAND];

const row = (id: number, title: string, standing: Row["standing"], sessions: Shown[], parts: Row[] = [], more: Partial<Row["effort"]> = {}): Row => ({
  effort: { id, title, done: "landed", made: MS - 9 * 24 * HOUR, by: "person", ...more },
  standing,
  sessions: sessions.map((session) => ({ session, by: "told" })),
  parts,
});

const U7 = row(5, "u7 settings and admin", "needs_you", [SETTINGS], [], { parent: 2 });
const LANDED = row(7, "u1 to u6, u8", "ended", [], [], { parent: 2 });
const U9 = row(8, "u9 needs you", "idle", [], [], { parent: 2 });
const UX = row(2, "UX overhaul", "needs_you", [REDRAW, FLAKY, NOTIFY], [LANDED, U7, U9], { parent: 1 });
const WAITS_ROW = row(3, "s5 waits and inbox", "working", [WAITS], [], { parent: 1 });
const HOST = row(1, "Host redesign", "needs_you", [], [UX, WAITS_ROW]);
const NIX = row(4, "Nix config", "needs_you", [HOME, ROUTER]);
const SHIPPED = row(6, "Release 0.9.1", "ended", [ENDED], [], { done: "released" });

export const TREE: Tree = { now: MS, efforts: [HOST, NIX, SHIPPED] };

type Happened = import("../src/track").Happened;
const event = (ago: number, e: Happened): Event => ({ at: MS - ago, ...e });

const U7_EVENTS: Event[] = [
  event(2 * HOUR, { what: "waited", wait: MERGE }),
  event(2 * HOUR + 5 * MIN, { what: "reported", report: { session: SETTINGS.key, words: "Proof passed, round 2.", at: MS - 2 * HOUR - 5 * MIN } }),
  event(3 * HOUR, { what: "reported", report: { session: SETTINGS.key, words: "Fixed the 4 notes on pictures.", at: MS - 3 * HOUR } }),
  event(5 * HOUR, { what: "linked", link: { from: 5, link: "came_from", to: 3, by: "told", at: MS - 5 * HOUR } }),
  event(5 * HOUR, { what: "attached", attachment: { session: SETTINGS.key, effort: 5, by: "told", at: MS - 5 * HOUR } }),
];

const detail = (r: Row, links: Detail["links"], events: Event[], works: Worked[] = []): Detail => ({ now: MS, row: r, links, events, works });

/** The pictures the works' thumbnails show, served under `/files/`. */
const THUMBS = ["Work page", "Stuck sheet", "Pictures panel", "Review"];
const THUMB_FILES: NonNullable<World["files"]> = Object.fromEntries(
  THUMBS.map((title, i) => [`looks/pages/${i}.svg`, { type: SVG, body: screen({ accent: ["#4f46e5", "#be185d", "#0f766e", "#b45309"][i]!, rows: [title, "Checks", "Pictures"] }) }]),
);

/** A work the host joined to a session: its pull request open, its newest run and pictures. */
const worked = (s: Shown, pull: number, title: string, run: Worked["run"], runs: number, pictures: Worked["pictures"]): Worked => ({
  repository: s.place.repository!,
  branch: s.place.branch!,
  page: `/${FEARLEZZ}/pull/${pull}`,
  pull: { number: pull, title, url: `https://github.com/${FEARLEZZ}/pull/${pull}`, open: true },
  run,
  runs,
  pictures,
});
const REDRAW_WORK = worked(REDRAW, 140, "The work page, redrawn in pen", { state: "passed", checks: 4, failed: 0, at: MS - 40 * MIN, took: 12 * MIN }, 2, {
  count: 12,
  files: "/files/",
  thumbs: THUMBS.map((_, i) => `looks/pages/${i}.svg`),
  // The signed in person of the fixtures' home.
  looked: { by: "mara", at: MS - HOUR },
});
const FLAKY_WORK = worked(FLAKY, 138, "Host tests that hold under load", { state: "failed", checks: 5, failed: 1, at: MS - 20 * MIN, took: 9 * MIN }, 3, null);
const SETTINGS_WORK = worked(SETTINGS, 137, "Settings and the repository's admin section", { state: "passed", checks: 6, failed: 0, at: MS - 3 * HOUR, took: 18 * MIN }, 1, {
  count: 126,
  files: "/files/",
  thumbs: THUMBS.slice(0, 3).map((_, i) => `looks/pages/${i}.svg`),
  looked: null,
});

export const EFFORTS: Record<number, Detail> = {
  2: detail(UX, [{ from: 2, link: "part_of", to: 1, by: "person", at: MS - 9 * 24 * HOUR }], [
    event(3 * MIN, { what: "reported", report: { session: REDRAW.key, words: "Drawing the stuck sheet in pen.", at: MS - 3 * MIN } }),
    event(14 * MIN, { what: "reported", report: { session: FLAKY.key, words: "400 of 400 green, PR 138 open.", at: MS - 14 * MIN } }),
    event(25 * MIN, { what: "waited", wait: QUESTION }),
  ], [REDRAW_WORK, FLAKY_WORK]),
  5: detail(U7, [{ from: 5, link: "came_from", to: 3, by: "told", at: MS - 5 * HOUR }], U7_EVENTS, [SETTINGS_WORK]),
  7: detail(LANDED, [], []),
  8: detail(U9, [{ from: 8, link: "waits_on", to: 3, by: "person", at: MS - 2 * 24 * HOUR }], []),
  4: detail(NIX, [], [event(HOUR, { what: "waited", wait: BY_HAND })]),
};

/** The board's first message with `waits` open and `marks` full send. */
const live = (waits: Wait[], marks: Shown["key"][] = [], answered: number | null = MS - 12 * MIN): NonNullable<World["live"]> => ({
  kind: "board",
  now: MS,
  sessions: SESSIONS,
  inbox: { now: MS, groups: [...new Set(waits.map((w) => w.kind))].map((kind) => ({ kind, waits: waits.filter((w) => w.kind === kind) })) },
  full_send: marks,
  answered,
});

/** A world of the space: the board, the tree and the efforts, signed in. */
const world = (waits: Wait[], marks: Shown["key"][] = []): World => ({
  ...HOME_STATES.waits!,
  live: live(waits, marks),
  track: { tree: TREE, efforts: EFFORTS },
});

/** The needs you screens' states. */
export const NEEDS: Record<string, World> = {
  asks: world(WAITED),
  empty: {
    ...HOME_STATES.waits!,
    live: { kind: "board", now: MS, sessions: SESSIONS.map((s) => (s.standing === "needs_you" ? ({ ...s, standing: "working" } as Shown) : s)), inbox: { now: MS, groups: [] }, full_send: [], answered: MS - 12 * MIN },
    track: { tree: TREE, efforts: EFFORTS },
  },
  "full-send": world([FULL_SEND, ...WAITED]),
  permission: world([PERMISSION]),
  "one-ask": world([QUESTION]),
  // GitHub refused the merge the person asked for; the ask is open again with its reason.
  "merge-refused": world(WAITED.map((w) => (w.id === MERGE.id ? { ...w, refused: "the base branch requires a review from someone else" } : w))),
};

/** The board's states: plain, and with a session marked full send. */
export const TRACK_BOARD: Record<string, World> = {
  tree: world(WAITED),
  "full-send": world(WAITED, [REDRAW.key]),
};

/** The effort page's world: the board's, with a session marked full send and the files its
 * works' thumbnails show. */
export const TRACK_EFFORT: World = { ...world(WAITED, [REDRAW.key]), files: THUMB_FILES };

const DAY = 24 * HOUR;
type Line = import("../src/track").Line;
type Station = import("../src/track").Station;
const at = (ago: number, kind: Station["kind"], more: Partial<Station> = {}): Station => ({ at: MS - ago, kind, ...more });
const line = (effort: number, title: string, from: number, to: number | undefined, stations: Station[], parts: Line[] = []): Line => ({
  effort,
  title,
  from: MS - from,
  began: true,
  ...(to === undefined ? {} : { to: MS - to }),
  stations: [at(from, "started"), ...stations],
  parts,
});

/** A month of the redesign, the home server and a release, as the host draws Recent. */
const MONTH_LINES: Line[] = [
  line(
    1,
    "Host redesign",
    26 * DAY,
    undefined,
    [at(18 * DAY, "needs_you", { words: "Rust or TypeScript for the space?" }), at(0, "working")],
    [
      line(7, "u1 to u6, u8", 24 * DAY, 12 * DAY, [at(22 * DAY, "pull_opened", { words: "pull 124" }), at(20 * DAY, "proved"), at(14 * DAY, "proved"), at(12 * DAY, "merged", { words: "pull 124" }), at(12 * DAY - HOUR, "landed")]),
      line(2, "UX overhaul", 10 * DAY, undefined, [
        at(8 * DAY, "pull_opened", { words: "pull 137" }),
        at(5 * DAY, "proved"),
        at(2 * HOUR, "needs_you", { words: "Merge “Settings and admin”", open: true }),
        at(0, "working"),
      ]),
      line(3, "s5 waits and inbox", 6 * DAY, undefined, [at(4 * DAY, "pull_opened", { words: "pull 140" }), at(DAY, "proved"), at(0, "working")]),
    ],
  ),
  line(4, "Nix config", 15 * DAY, undefined, [
    at(3 * DAY, "needs_you", { words: "Run sudo nixos-rebuild switch." }),
    at(HOUR, "needs_you", { words: "Run sudo nixos-rebuild switch. It needs your password.", open: true }),
  ]),
  line(6, "Release 0.9.1", 9 * DAY, 3 * HOUR, [at(7 * DAY, "pull_opened", { words: "pull 131" }), at(2 * DAY, "proved"), at(4 * HOUR, "merged", { words: "pull 131" }), at(3 * HOUR, "landed")]),
];

/** `lines` cut to the window from `from`, as the host cuts them: a line shows when it began or
 * was done in it or something on it happened there. */
function clipped(lines: Line[], from: number): Line[] {
  return lines.flatMap((l) => {
    const stations = l.stations.filter((s) => s.at >= from);
    const shown = l.from >= from || (l.to != null && l.to >= from) || stations.length > 0;
    return shown ? [{ ...l, from: Math.max(l.from, from), began: l.from >= from, stations, parts: clipped(l.parts, from) }] : [];
  });
}

const recentOf = (days: number, lines: Line[]): import("../src/track").Recent => ({
  now: MS,
  days,
  from: MS - days * DAY,
  week: MS - 7 * DAY,
  lines: clipped(lines, MS - days * DAY),
});

/** Recent's states: a month and a week of efforts, and a space where nothing happened. */
export const TRACK_RECENT: Record<string, World> = {
  lines: { ...world(WAITED), track: { tree: TREE, efforts: EFFORTS, recent: { 7: recentOf(7, MONTH_LINES), 30: recentOf(30, MONTH_LINES) } } },
  empty: { ...world([]), track: { tree: { now: MS, efforts: [] }, recent: { 7: recentOf(7, []), 30: recentOf(30, []) } } },
};
