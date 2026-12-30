// The states the host's pages are shown in: one world each, built from a few plain pieces so a
// state reads as what makes it different. The types are the proof model's, so a change to the
// model that a state misses fails `tsc`.

import { readFileSync } from "node:fs";
import type {
  AskKind,
  AskedStanding,
  AskedStands,
  Home,
  Live,
  Merging,
  Check,
  Comparison,
  Health,
  Listed,
  Look,
  Marks,
  Note,
  Picture,
  PictureVerdict,
  Review,
  ReviewPicture,
  Run,
  RunCheck,
  Snapshot,
  Source,
  Viewer,
  Start,
  Waiting,
  Weakening,
} from "../src/proof";
import type { Admin } from "../src/admin";
import type { Push } from "../src/push";
import type { Release, Releases } from "../src/releases";
import type { Settings } from "../src/settings";
import { NOW, type World, browserId } from "./host";
import { SIZE, SVG, screen } from "./screens";

export const REPOSITORY = "seamlezz/fearlezz";
const HEAD = "8f3c2a1d9e7b4c6a5f0e1d2c3b4a59687f6e5d4c";
const OLD_HEAD = "2b7e91c04d8a3f6e5c1b0a9d8e7f6c5b4a392817";
const NEXT_HEAD = "5d1c07be92f4a6383b0e7c4d1a9f8e2b6c5d4a30";
export const WORK_PATH = `/${REPOSITORY}/pull/61`;
/** The work page with its pictures under review. */
export const REVIEW_PATH = `${WORK_PATH}#review`;
export const SHARE_PATH = "/-/share/k3x9q2";
export const REPOSITORY_PATH = `/${REPOSITORY}`;

export const SIGNED_OUT: Viewer = { login: null };
export const WRITER: Viewer = { login: "mara", role: "write" };
export const ADMIN: Viewer = { login: "jonas", role: "admin" };
export const READER: Viewer = { login: "ines", role: "read" };

const ci = (leg: string, run_id: number, job = leg === "linux" ? "proof" : `proof (${leg})`): Source => ({
  kind: "ci",
  job,
  run_url: `https://github.com/${REPOSITORY}/actions/runs/${run_id}`,
  run_id,
  run_attempt: 1,
  runner_name: "GitHub Actions 12",
  leg,
});

// The checks Fearlezz proves itself with, in the order a run plans them.
const IDS = ["settings", "rules", "commits", "secrets", "fmt", "clippy", "tests", "fmt/ee", "clippy/ee", "tests/ee", "ee-page-types", "ee-page-tests", "ee-page-look", "actionlint", "packaging"];
const SECONDS: Record<string, number> = { tests: 184.2, "tests/ee": 96.4, clippy: 41.7, "clippy/ee": 38.1, "ee-page-look": 22.9 };

function passed(id: string, extra: Partial<Check> = {}): Check {
  return { id, run: id, stage: "working", outcome: "passed", seconds: SECONDS[id] ?? 1.2 + id.length / 10, findings_elsewhere: 0, ...extra };
}

function run(id: string, head: string, state: Run["state"], checks: RunCheck[], source: Source = ci("linux", 1201), opened = NOW - 240): Run {
  return { id, head, base: "main", source, state, opened, checks };
}

/** Where a part of what was asked stands, by its one link: the check, the name and why. */
const stands = (standing: AskedStanding, link?: [string, string, string]): AskedStands => ({
  standing,
  ...(link ? { links: [{ link: { check: link[0], name: link[1] }, standing, why: link[2] }] } : {}),
});

/** Every check passed, `changes` replacing some. */
const allPassed = (changes: Record<string, Partial<RunCheck>> = {}): RunCheck[] =>
  IDS.map((id) => ({ id, started: NOW - 200, entry: passed(id), ...changes[id] }));

const work = { repository: REPOSITORY, branch: "feat/profile-save", pull: { number: 61, title: "feat: save the profile in one step", url: `https://github.com/${REPOSITORY}/pull/61` } };

function snapshot(runs: Run[], more: Partial<Snapshot> = {}): Snapshot {
  return { seq: 40, work, runs, ...more };
}

function review(state: Review["state"], title: string, more: Partial<Review> = {}): Review {
  return { head: HEAD, state, pictures: [], weakened: [], title: { read: title, write: title, admin: title }, ...more };
}

const live = (s: Snapshot): Live => ({ kind: "snapshot", ...s });

// The pictures of the look: a changed screen, a new one, a gone one, a changed text and some
// that stayed the same, each in light and dark where it has a theme.
const before = (dark = false) => screen({ accent: "#4b5563", rows: ["Name", "Email"], dark });
const after = (dark = false) => screen({ accent: "#4f46e5", rows: ["Name", "Email", "Time zone"], banner: "Saved. Your team sees the change now.", dark });
const FILES: NonNullable<World["files"]> = {
  "looks/profile/light/before.svg": { type: SVG, body: before() },
  "looks/profile/light/after.svg": { type: SVG, body: after() },
  "looks/profile/dark/before.svg": { type: SVG, body: before(true) },
  "looks/profile/dark/after.svg": { type: SVG, body: after(true) },
  "looks/team/after.svg": { type: SVG, body: screen({ accent: "#4f46e5", rows: ["Team name", "Invite by email", "Role"] }) },
  "looks/billing/before.svg": { type: SVG, body: screen({ accent: "#4b5563", rows: ["Card", "Billing email"] }) },
  "looks/security/light.svg": { type: SVG, body: screen({ accent: "#4b5563", rows: ["Password", "Two factor"] }) },
  "looks/security/dark.svg": { type: SVG, body: screen({ accent: "#4b5563", rows: ["Password", "Two factor"], dark: true }) },
  "looks/checkout/after.webm": { type: "video/webm", body: readFileSync(new URL("./fixtures/checkout.webm", import.meta.url)) },
};

// Real PNGs and VP9 films of the same made up screen, for what the page compares itself (runs
// other than the base), with the CLI's answers for them beside them.
const COMPARE = new URL("../../../crates/fearlezz/tests/fixtures/compare/", import.meta.url);
const fixture = (name: string) => readFileSync(new URL(name, COMPARE));
export const answerOf = (name: string): Comparison => JSON.parse(fixture(name).toString()) as Comparison;
const PNG = "image/png";
const WEBM = "video/webm";

function changedStill(name: string, at: string): Picture {
  return {
    name,
    kind: "still",
    change: "changed",
    summary: "Changed in 3 places.",
    before: `looks/${at}/before.svg`,
    after: `looks/${at}/after.svg`,
    comparison: {
      verdict: "changed",
      still: true,
      size_before: SIZE,
      size_after: SIZE,
      total_before: 0,
      total_after: 0,
      max_shift: 0,
      max_shift_at: null,
      states_before: 1,
      states_after: 1,
      // Each box is its left, top, right and bottom edge in pixels.
      moments: [
        { before: [0, 0], after: [0, 0], box: [312, 96, 968, 168], px: 21_000 },
        { before: [0, 0], after: [0, 0], box: [352, 444, 928, 518], px: 9_400 },
        { before: [0, 0], after: [0, 0], box: [352, 554, 500, 612], px: 5_544 },
      ],
      pairs: [],
    },
  };
}

/** A changed still whose comparison says its change: the parts `keys`, at the still's boxes, and
 * a spot for each of them. */
function keyedStill(name: string, at: string, keys: string[]): Picture {
  const still = changedStill(name, at);
  const boxes = still.comparison!.moments.map((m) => m.box);
  return { ...still, comparison: { ...still.comparison!, parts: keys.map((key, i) => ({ key, box: boxes[i % boxes.length]! })), spots: keys.map((key, i) => ({ change: key, boxes: [boxes[i % boxes.length]!] })) } };
}

const same = (name: string, file: string): Picture => ({ name, kind: "still", change: "same", summary: "The same as before.", before: file, after: file, comparison: null });

const LOOK: Look = {
  check: "ee-page-look",
  base_commit: OLD_HEAD,
  base_result: "passed",
  items: [
    changedStill("profile/desktop/light.png", "profile/light"),
    changedStill("profile/desktop/dark.png", "profile/dark"),
    changedStill("profile/mobile/light.png", "profile/light"),
    changedStill("profile/mobile/dark.png", "profile/dark"),
    { name: "team/desktop/light.png", kind: "still", change: "new", summary: "New: the base took no such picture.", before: null, after: "looks/team/after.svg", comparison: null },
    { name: "billing/desktop/light.png", kind: "still", change: "gone", summary: "Gone: this run took no such picture.", before: "looks/billing/before.svg", after: null, comparison: null },
    {
      name: "manifests/deployment.yaml",
      kind: "text",
      change: "changed",
      summary: "2 lines changed.",
      before: null,
      after: null,
      comparison: null,
      diff: [
        { kind: "fold", count: 12 },
        { kind: "same", text: "    spec:" },
        { kind: "same", text: "      containers:" },
        { kind: "same", text: "        - name: harbor" },
        { kind: "was", text: "          image: ghcr.io/seamlezz/harbor:1.8.2" },
        { kind: "now", text: "          image: ghcr.io/seamlezz/harbor:1.9.0" },
        { kind: "same", text: "          resources:" },
        { kind: "was", text: "            limits: { memory: 256Mi }" },
        { kind: "now", text: "            limits: { memory: 384Mi }" },
        { kind: "fold", count: 30 },
      ],
    },
    same("security/desktop/light.png", "looks/security/light.svg"),
    same("security/desktop/dark.png", "looks/security/dark.svg"),
  ],
};

// The same look with its changes keyed, as a CLI that keys them writes it: the new accent and
// banner on three light pictures, the same in dark on two, and settings changed on its own.
const LIGHT = ["4fe4fe", "46e4fe"];
const DARK = ["1f246e", "1f2fe4"];
const CHANGES_LOOK: Look = {
  ...LOOK,
  items: [
    keyedStill("profile/desktop/light.png", "profile/light", LIGHT),
    keyedStill("profile/desktop/dark.png", "profile/dark", DARK),
    keyedStill("profile/mobile/light.png", "profile/light", LIGHT),
    keyedStill("profile/mobile/dark.png", "profile/dark", DARK),
    keyedStill("team/desktop/light.png", "profile/light", LIGHT),
    keyedStill("settings/desktop/light.png", "profile/light", ["4f4fe4"]),
    ...LOOK.items.filter((p) => p.change === "gone" || p.change === "same"),
  ],
};
// One look for three: one shows all that changed on the two others, which each show some of it.
const LESS_LOOK: Look = {
  ...LOOK,
  items: [
    keyedStill("profile/desktop/light.png", "profile/light", ["4fe4fe"]),
    keyedStill("team/desktop/light.png", "profile/light", LIGHT),
    keyedStill("profile/desktop/dark.png", "profile/dark", ["46e4fe"]),
  ],
};
const CHANGES_KEYS = Object.fromEntries(CHANGES_LOOK.items.map((p, i) => [p.name, `changes-key-${i}`]));

// The same check when it failed on the base commit: no before, so every picture is new.
const FIRST_LOOK: Look = {
  ...LOOK,
  base_result: "failed",
  no_before:
    "the check fails on the base commit (log: /home/runner/work/harbor/harbor/.git/fearlezz/results/f7a951ab440ebfea4a41768fed8e9c0983eb912bd880701f366b90ff10e1f6db/000001795130100275407649-4489/output.log)",
  items: [
    ...LOOK.items.filter((p) => p.kind !== "text" && p.after).map((p) => ({ ...p, change: "new" as const, before: null, comparison: null, summary: "New: the base took no such picture." })),
    { name: "checkout/desktop.webm", kind: "film", change: "new", summary: "New: the base took no such film.", before: null, after: "looks/checkout/after.webm", comparison: null },
    { name: "checkout/mobile.webm", kind: "film", change: "new", summary: "New: the base took no such film.", before: null, after: "looks/checkout/after.webm", comparison: null },
    { name: "profile/desktop/light.webm", kind: "film", change: "new", summary: "New: the base took no such film.", before: null, after: "looks/checkout/after.webm", comparison: null },
    { name: "profile/desktop/dark.webm", kind: "film", change: "new", summary: "New: the base took no such film.", before: null, after: "looks/checkout/after.webm", comparison: null },
    { name: "profile/mobile/light.webm", kind: "film", change: "new", summary: "New: the base took no such film.", before: null, after: "looks/checkout/after.webm", comparison: null },
    { name: "profile/mobile/dark.webm", kind: "film", change: "new", summary: "New: the base took no such film.", before: null, after: "looks/checkout/after.webm", comparison: null },
  ],
};

const KEYS = Object.fromEntries(LOOK.items.map((p, i) => [p.name, `key-${i}`]));
// The first look's pictures, its films among them, each with what it shows.
const FIRST_KEYS = Object.fromEntries(FIRST_LOOK.items.map((p, i) => [p.name, KEYS[p.name] ?? `first-key-${i}`]));
const looked = (checks: RunCheck[]) => checks.map((c) => (c.id === "ee-page-look" ? { ...c, look: LOOK, keys: KEYS } : c));

const waitingPictures = (standing: ReviewPicture["standing"] = "waits"): ReviewPicture[] =>
  LOOK.items.filter((p) => p.change !== "same").map((p) => ({ check: "ee-page-look", name: p.name, key: KEYS[p.name]!, standing }));

/** A second look, of the leg `macos`: a page of the docs in two themes. */
const DOCS_LOOK: Look = { ...LOOK, check: "docs-look", items: [changedStill("guide/desktop/light.png", "profile/light"), changedStill("guide/desktop/dark.png", "profile/dark")] };
const DOCS_KEYS = Object.fromEntries(DOCS_LOOK.items.map((p, i) => [p.name, `docs-key-${i}`]));

const verdictOn = (name: string): PictureVerdict => ({ check: "ee-page-look", picture: name, key: KEYS[name]!, by: "mara", at: NOW - 120, run: "r2", head: HEAD });

const OLD_KEYS = Object.fromEntries(Object.keys(KEYS).map((name, i) => [name, `old-${i}`]));
const NOTE: Note = {
  id: "n1",
  check: "ee-page-look",
  picture: "profile/desktop/light.png",
  run: "r2",
  head: HEAD,
  side: "after",
  region: { x: 0.25, y: 0.13, w: 0.5, h: 0.07 },
  words: "The banner pushes the card down; keep the card where it was and show the banner as a toast.",
  by: "mara",
  at: NOW - 600,
  state: "open",
};

/** The note and a verdict given on the profile at the earlier push, before it changed. */
const AGAIN_NOTE: Note = { ...NOTE, run: "r1", head: OLD_HEAD, at: NOW - 5000 };
const AGAIN_VERDICT: PictureVerdict = { ...verdictOn("profile/desktop/dark.png"), key: OLD_KEYS["profile/desktop/dark.png"]!, run: "r1", head: OLD_HEAD, at: NOW - 5100 };
// The profile's film changed too since mara said it looks right, and a screen's films come first,
// so the page opens on it.
const AGAIN_FILM = "profile/desktop/light.webm";
const AGAIN_LOOK: Look = {
  ...LOOK,
  items: [
    ...LOOK.items,
    {
      name: AGAIN_FILM,
      kind: "film",
      change: "changed",
      summary: "Changed in 1 state.",
      before: "looks/checkout/after.webm",
      after: "looks/checkout/after.webm",
      comparison: {
        verdict: "changed",
        still: false,
        size_before: [640, 400],
        size_after: [640, 400],
        total_before: 2,
        total_after: 2,
        max_shift: 0,
        max_shift_at: null,
        states_before: 2,
        states_after: 2,
        moments: [{ before: [1, 2], after: [1, 2], box: [160, 120, 480, 220], px: 9_000 }],
        pairs: [
          { before: 0, after: 0, before_frame: 0, after_frame: 0, before_at: 0, after_at: 0, px: 0, boxes: [] },
          { before: 1, after: 1, before_frame: 30, after_frame: 30, before_at: 1, after_at: 1, px: 9_000, boxes: [[160, 120, 480, 220]] },
        ],
      },
    },
  ],
};
const AGAIN_FILM_VERDICT: PictureVerdict = { ...AGAIN_VERDICT, picture: AGAIN_FILM, key: "old-film" };
/** The look read the same inputs, `inputs-1`, in every run it is given to. */
const sameInputs = (checks: RunCheck[]) =>
  checks.map((c) => (c.id === "ee-page-look" ? { ...c, entry: passed("ee-page-look", { key: "inputs-1" }) } : c));
const UNSTABLE = "profile/desktop/dark.png";
const UNSTABLE_VERDICT: PictureVerdict = { ...verdictOn(UNSTABLE), key: OLD_KEYS[UNSTABLE]!, run: "r1", head: OLD_HEAD, at: NOW - 5100 };

const lookedAgain = (keys: Record<string, string>) => (checks: RunCheck[]) =>
  checks.map((c) => (c.id === "ee-page-look" ? { ...c, look: AGAIN_LOOK, keys } : c));

const WEAKENED: Weakening[] = [
  {
    check: "tests",
    hows: ["it runs another command", "it no longer runs on macos"],
    was: '[check.tests]\nrun = "cargo test --workspace"\non = ["linux", "macos"]\n',
    now: '[check.tests]\nrun = "cargo test -p fearlezz"\non = ["linux"]\n',
  },
  { setting: "no_proof", hows: ["it newly says docs/** needs no proof"], was: 'no_proof = ["*.md"]\n', now: 'no_proof = ["*.md", "docs/**"]\n' },
];

// Its checks started as it opened, an hour and a half ago, so it took as long as they did.
const earlierRun = run(
  "r0",
  OLD_HEAD,
  "done",
  allPassed({ tests: { entry: passed("tests", { outcome: "failed", exit_code: 101 }) } }).map((c) => ({ ...c, started: NOW - 5380 })),
  ci("linux", 1188),
  NOW - 5400,
);

/** The cause a review stuck on CI says, as the proof model words it. */
const STUCK_SAID = "Review still says CI is proving, though GitHub says the proof workflow ended";

/** A work whose review still says CI is proving 41 minutes after GitHub said its run ended,
 * shown to `viewer`. */
function stuckWorld(viewer: Viewer): World {
  return {
    viewer,
    live: live(
      snapshot([run("r2", HEAD, "running", allPassed(), ci("linux", 1201), NOW - 2700), earlierRun], {
        review: review("running", "CI is proving 8f3c2a1", { stuck: { cause: "proving", since: NOW - 41 * 60, said: STUCK_SAID } }),
      }),
    ),
  };
}

/** Why a merge was withdrawn, as the host words it. */
export const WITHDRAWN = 'The merge asked for at 8f3c2a1 was withdrawn: its review then said "The proof of 8f3c2a1 failed". Once it is ready to merge, ask again.';

/** A proven work whose merge stands as `merging`, shown to `viewer`. */
export function mergeWorld(merging: Merging, viewer: Viewer = WRITER, more: Partial<Review> = {}): World {
  return {
    viewer,
    live: live(snapshot([run("r2", HEAD, "done", allPassed()), earlierRun], { review: review("approved", "Proven at 8f3c2a1, with nothing to review", { merging, ...more }) })),
  };
}

/** Work that is ready to merge, whose newest run is an agent's local one of the same head. */
export function mergeAfterLocalWorld(): World {
  const local = run("l1", HEAD, "done", allPassed(), { kind: "local", login: "claude" }, NOW - 60);
  return {
    viewer: WRITER,
    live: live(
      snapshot([local, run("r2", HEAD, "done", allPassed()), earlierRun], {
        review: review("approved", "Proven at 8f3c2a1, with nothing to review", { merging: { kind: "ready" } }),
      }),
    ),
  };
}

/** A proven draft, shown to `viewer`: GitHub merges none. */
export function draftWorld(viewer: Viewer = WRITER): World {
  return {
    viewer,
    live: live(snapshot([run("r2", HEAD, "done", allPassed()), earlierRun], { review: review("approved", "Proven at 8f3c2a1, with nothing to review", { draft: true }) })),
  };
}

/** The proven draft, whose newest run is an agent's local one of the commit after it, which failed. */
export function draftAfterLocalWorld(): World {
  const local = run("l1", NEXT_HEAD, "done", allPassed({ tests: { entry: passed("tests", { outcome: "failed", exit_code: 101 }) } }), { kind: "local", login: "claude" }, NOW - 60);
  return {
    viewer: WRITER,
    live: live(
      snapshot([local, run("r2", HEAD, "done", allPassed()), earlierRun], {
        review: review("approved", "Proven at 8f3c2a1, with nothing to review", { draft: true }),
      }),
    ),
  };
}

/** The live event that says a proven work's pull request became a draft. */
export const drafted = (seq: number): Live => ({
  kind: "work",
  seq,
  change: { kind: "review", review: review("approved", "Proven at 8f3c2a1, with nothing to review", { draft: true }) },
});

/** The live event that says a proven work's merge stands as `merging`. */
export const reviewed = (seq: number, merging: Merging): Live => ({
  kind: "work",
  seq,
  change: { kind: "review", review: review("approved", "Proven at 8f3c2a1, with nothing to review", { merging }) },
});

/** The stuck work once Check again settled it: the run closed, its pictures wait for a look. */
export const STUCK_SETTLED: Live = live(
  snapshot([run("r2", HEAD, "done", allPassed(), ci("linux", 1201), NOW - 2700), earlierRun], {
    seq: 41,
    review: review("approved", "The proof of 8f3c2a1 passed"),
  }),
);

/** One change that `count` pictures show, as a colour that moved on every screen, and nothing
 * else: `spots` changed on each. */
export function oneChange(count: number, spots: string[] = LIGHT): World {
  const items = Array.from({ length: count }, (_, n) => keyedStill(`screen-${String(n + 1).padStart(2, "0")}/desktop/light.png`, "profile/light", spots));
  const keys = Object.fromEntries(items.map((p, i) => [p.name, `one-key-${i}`]));
  return {
    viewer: WRITER,
    files: FILES,
    live: live(
      snapshot([run("r2", HEAD, "done", allPassed().map((c) => (c.id === "ee-page-look" ? { ...c, look: { ...LOOK, items }, keys } : c)))], {
        review: review("waits", `${count} pictures wait for your look at 8f3c2a1`, { pictures: items.map((p) => ({ check: "ee-page-look", name: p.name, key: keys[p.name]!, standing: "waits" })) }),
      }),
    ),
  };
}

/** The work page's states, by name: the still's screen is `work/<name>`. */
/** The look whose changes are keyed, with `right` already said to look right. */
function changesWorld(right: string[] = [], look = CHANGES_LOOK): World {
  const rightOn = (name: string): PictureVerdict => ({ check: "ee-page-look", picture: name, key: CHANGES_KEYS[name]!, by: "mara", at: NOW - 120, run: "r2", head: HEAD });
  return {
    viewer: WRITER,
    files: FILES,
    live: live(
      snapshot([run("r2", HEAD, "done", allPassed().map((c) => (c.id === "ee-page-look" ? { ...c, look, keys: CHANGES_KEYS } : c)))], {
        review: review("waits", `${look.items.filter((p) => p.change !== "same").length - right.length} pictures wait for your look at 8f3c2a1`, {
          pictures: look.items
            .filter((p) => p.change !== "same")
            .map((p) => ({ check: "ee-page-look", name: p.name, key: CHANGES_KEYS[p.name]!, standing: right.includes(p.name) ? "looks_right" : "waits" })),
        }),
        verdicts: right.map(rightOn),
      }),
    ),
  };
}

/** A long review: 125 screens, each in two viewports and two themes, so 500 changed pictures
 * none of which a change groups. */
export const MANY: World = (() => {
  const items: Picture[] = [];
  for (let n = 1; n <= 125; n++)
    for (const viewport of ["desktop", "mobile"])
      for (const theme of ["light", "dark"]) items.push(changedStill(`screen-${String(n).padStart(3, "0")}/${viewport}/${theme}.png`, `profile/${theme}`));
  const keys = Object.fromEntries(items.map((p, i) => [p.name, `many-key-${i}`]));
  const look: Look = { ...LOOK, items };
  return {
    viewer: WRITER,
    files: FILES,
    live: live(
      snapshot([run("r2", HEAD, "done", allPassed().map((c) => (c.id === "ee-page-look" ? { ...c, look, keys } : c)))], {
        review: review("waits", "500 pictures wait for your look at 8f3c2a1", {
          pictures: items.map((p) => ({ check: "ee-page-look", name: p.name, key: keys[p.name]!, standing: "waits" as const })),
        }),
      }),
    ),
  };
})();

/** `MANY` with a film in every fifth screen, which gives its row in the index a second line, and
 * only dark stills in its first, so the index's columns start with dark ones. */
export const MANY_FILMS: World = (() => {
  const world = structuredClone(MANY);
  const look = (world.live as Snapshot).runs[0]!.checks.find((c) => c.id === "ee-page-look")!.look!;
  const items = look.items.filter((p) => !/^screen-001\/.*light/.test(p.name));
  look.items = items;
  for (let n = 5; n <= 125; n += 5)
    items.push({ name: `screen-${String(n).padStart(3, "0")}/desktop/light.webm`, kind: "film", change: "new", summary: "New: the base took no such film.", before: null, after: "looks/checkout/after.webm", comparison: null });
  return world;
})();

/** `MANY_FILMS` with a text named as a still beside it is, so both are in one column of the index: in
 * every tenth screen, which has a film, and in screens 3, 13 and so on, which have none; the last
 * of those, 123, has two. */
export const MANY_TEXTS: World = (() => {
  const world = structuredClone(MANY_FILMS);
  const items = (world.live as Snapshot).runs[0]!.checks.find((c) => c.id === "ee-page-look")!.look!.items;
  const text = (n: number, ends: string) =>
    items.push({ name: `screen-${String(n).padStart(3, "0")}/desktop/dark.${ends}`, kind: "text", change: "changed", summary: "1 line changed.", before: null, after: null, comparison: null, diff: [{ kind: "now", text: "Save" }] });
  for (let n = 1; n <= 125; n++) if (n % 10 === 0 || n % 10 === 3) text(n, "txt");
  text(123, "yaml");
  return world;
})();

/** `MANY` with its first 155 pictures all showing one and the same change, each with files of its
 * own, as a run's are. */
export const SHARED: World = (() => {
  const world = structuredClone(MANY);
  const files = { ...world.files };
  const items = (world.live as Snapshot).runs[0]!.checks.find((c) => c.id === "ee-page-look")!.look!.items;
  items.slice(0, 155).forEach((p, k) => {
    p.comparison = { ...p.comparison!, spots: [{ change: "one", boxes: [[40, 40, 240, 120]] }] };
    for (const side of ["before", "after"] as const) {
      const from = p[side]!;
      p[side] = `shared/${k}/${side}.${from.split(".").at(-1)}`;
      files[p[side]!] = files[from]!;
    }
  });
  return { ...world, files };
})();

/** What was asked before CI started: the host has each part stand on nothing already. */
const ASKED_EARLY: NonNullable<Snapshot["what_for"]> = {
  head: HEAD,
  purpose: "A profile saves on its own, so nobody loses what they typed",
  parts: [
    { text: "The form saves as you type", stands: stands("nothing", ["tests", "profile::saves_as_you_type", "its check has not ended yet"]) },
    { text: "The page says when it saved", was: ["A box says when it saved"], stands: stands("nothing", ["ee-page-look", "profile/mobile/*", "its check has not ended yet"]) },
    { text: "It works on paper too", dropped: "it needs its own change" },
  ],
};

export const WORK: Record<string, { path?: string; world: World }> = {
  connecting: { world: {} },
  gone: { world: { gone: "This work is not here." } },
  "no-runs": { world: { live: live(snapshot([])), viewer: WRITER } },
  // The newest push conflicts with the base, so no CI came for it: the line says so above the
  // run of the head before.
  "merge-conflict": {
    world: {
      viewer: WRITER,
      live: live(
        snapshot([earlierRun], {
          review: review("conflict", "Merge conflict with main at 8f3c2a1: rebase on main or merge it in", { conflict: "main" }),
        }),
      ),
    },
  },
  // Proven and approved, then its base moved on into a conflict: the approval stays, and the
  // conflict is said beside it.
  "approved-conflict": {
    world: {
      viewer: WRITER,
      live: live(snapshot([run("r2", HEAD, "done", allPassed()), earlierRun], { review: review("approved", "Proven at 8f3c2a1, with nothing to review", { conflict: "main" }) })),
    },
  },
  // Pictures wait in both legs of the head's proof, while the page opens on an agent's newer local
  // run; the Linux leg ran again after it was stopped, and two runs are of the head before.
  "looks-in-runs": {
    world: {
      viewer: WRITER,
      files: FILES,
      live: live(
        snapshot(
          [
            run("l1", HEAD, "done", looked(allPassed()), { kind: "local", login: "claude" }, NOW - 60),
            run("r5", HEAD, "done", [{ id: "docs-look", started: NOW - 200, entry: passed("docs-look"), look: DOCS_LOOK, keys: DOCS_KEYS }], ci("macos", 1201), NOW - 230),
            run("r4", HEAD, "done", looked(allPassed()), { ...ci("linux", 1201), run_attempt: 2 } as Source),
            run("r3", HEAD, "cancelled", IDS.map((id, i) => (i < 4 ? { id, started: NOW - 880, entry: passed(id) } : { id })), ci("linux", 1201), NOW - 900),
            run("l0", OLD_HEAD, "done", allPassed(), { kind: "local", login: "claude" }, NOW - 5200),
            earlierRun,
          ],
          {
            review: review("waits", "9 pictures wait for your look at 8f3c2a1", {
              pictures: [...waitingPictures(), ...DOCS_LOOK.items.map((p) => ({ check: "docs-look", name: p.name, key: DOCS_KEYS[p.name]!, standing: "waits" as const }))],
            }),
          },
        ),
      ),
    },
  },
  // One leg proves while the other's pictures wait already.
  "looks-while-proving": {
    world: {
      viewer: WRITER,
      files: FILES,
      live: live(
        snapshot([run("r3", HEAD, "running", [{ id: "tests/macos", started: NOW - 200 }], ci("macos", 1201), NOW - 230), run("r2", HEAD, "done", looked(allPassed())), earlierRun], {
          review: review("running", "CI is proving 8f3c2a1", { pictures: waitingPictures() }),
        }),
      ),
    },
  },
  running: {
    world: {
      viewer: SIGNED_OUT,
      live: live(
        snapshot(
          [
            run(
              "r2",
              HEAD,
              "running",
              IDS.map((id, i): RunCheck => {
                if (i < 7) return { id, started: NOW - 200, entry: passed(id) };
                if (i < 9) return { id, started: NOW - 34 + i };
                return { id };
              }),
              ci("linux", 1201),
              NOW - 210,
            ),
            earlierRun,
          ],
          { waiting: [{ name: "proof (macos)", head: HEAD, since: NOW - 90 }], review: review("running", `CI is proving 8f3c2a1`) },
        ),
      ),
    },
  },
  proved: {
    world: {
      viewer: WRITER,
      live: live(
        snapshot(
          [
            run(
              "r2",
              HEAD,
              "done",
              allPassed({
                tests: {
                  entry: passed("tests", {
                    cases: [{ name: "queue::waits_behind_the_slot_holder", file: "crates/fearlezz/tests/queue.rs", failed: false, flaky: true }],
                  }),
                },
              }),
            ),
            earlierRun,
          ],
          { review: review("approved", "Proven at 8f3c2a1, with nothing to review") },
        ),
      ),
    },
  },
  // A split proof that passed and still leaves three things open, which its gate says: the head
  // may merge all the same. No picture changed, so what the work is for leads.
  "proof-limits": {
    world: {
      viewer: WRITER,
      live: live(
          snapshot(
            [
              {
                ...run("r4", HEAD, "done", allPassed(), { ...ci("gate", 1201, "gate"), leg: null, gate: true } as Source, NOW - 20),
                unshown: [
                  {
                    what: "no test shows the new behavior",
                    why: "the changed tests of `tests` pass on the base commit too: `profile::saves_in_one_step`, `profile::says_it_saved`",
                    fix: "add a test that runs on the base commit and fails there",
                  },
                  {
                    what: "2 tests of `tests/ee` no longer run",
                    why: "they passed on `main`: `host::a_note_on_a_profile_with_a_very_long_name_stays_with_its_picture_across_pushes`, `host::a_team_saves`",
                    fix: "bring them back, or say in the pull request why they can go",
                  },
                  { what: "`window-look` did not run", why: "it records an app's window, and nothing here can record it", fix: "run it on a developer's machine" },
                ],
              },
              run("r3", HEAD, "done", [{ id: "tests/macos", started: NOW - 200, entry: passed("tests/macos") }], ci("macos", 1201), NOW - 230),
              run("r2", HEAD, "done", allPassed()),
              earlierRun,
            ],
            {
              review: review("approved", "Proven at 8f3c2a1, with nothing to review", { merging: { kind: "ready" } }),
              what_for: {
                head: HEAD,
                purpose: "A profile saves in one step, and says so",
                parts: [
                  { text: "The form saves without a second page", stands: stands("weak", ["tests", "profile::saves_in_one_step", "it passes without the change too"]) },
                  { text: "It says when it saved", stands: stands("nothing") },
                ],
              },
            },
          ),
        ),
    },
  },
  // Every way a part of what was asked can stand, with old words and a dropped part, beside
  // pictures that wait.
  asked: {
    world: (() => {
      const world = structuredClone(changesWorld());
      const pictures = ["light", "dark"].map((theme) => `ee-page-look/profile/mobile/${theme}.png`);
      (world.live as Snapshot).what_for = {
        head: HEAD,
        purpose: "A profile saves on its own, so nobody loses what they typed",
        parts: [
          { text: "The form saves as you type", stands: stands("shown", ["tests", "profile::saves_as_you_type", "it fails without the change and passes with it"]) },
          { text: "The page says when it saved", was: ["A box says when it saved"], stands: stands("waits", ["ee-page-look", "profile/mobile/*", "2 pictures to look at"]), pictures },
          { text: "A lost connection keeps the words", stands: stands("weak", ["tests/ee", "host::a_note_on_a_profile_with_a_very_long_name_stays_with_its_picture_across_pushes", "it passes without the change too"]) },
          { text: "An admin can turn it off", stands: stands("nothing") },
          { text: "It works on paper too", dropped: "it needs its own change" },
        ],
      };
      return world;
    })(),
  },
  "asked-no-runs": { world: { viewer: WRITER, live: live(snapshot([], { what_for: ASKED_EARLY })) } },
  "ready-to-merge": { world: mergeWorld({ kind: "ready" }) },
  draft: { world: draftWorld() },
  merging: { world: mergeWorld({ kind: "asked" }) },
  merged: { world: mergeWorld({ kind: "merged" }) },
  "merge-refused": {
    world: mergeWorld({
      kind: "refused",
      why: "GitHub would not merge it: the Fearlezz app may not merge in this repository. It needs the permissions Contents write and Pull requests write.",
    }),
  },
  // The merge a person asked for was withdrawn when a rerun failed, and it passes again.
  "merge-withdrawn": { world: mergeWorld({ kind: "ready" }, WRITER, { merge_withdrawn: WITHDRAWN }) },
  failed: {
    world: {
      viewer: WRITER,
      live: live(
        snapshot(
          [
            run(
              "r2",
              HEAD,
              "done",
              allPassed({
                tests: {
                  entry: passed("tests", {
                    outcome: "failed",
                    exit_code: 101,
                    tests: 412,
                    cases: [
                      { name: "prove::reuses_a_pass_from_another_worktree", file: "crates/fearlezz/tests/prove.rs", failed: true },
                      { name: "look::a_gone_picture_still_shows", file: "crates/fearlezz/tests/look.rs", failed: true },
                      { name: "queue::waits_behind_the_slot_holder", file: "crates/fearlezz/tests/queue.rs", failed: true, flaky: true },
                    ],
                    failure: { what: "check `tests` failed", why: "its command ended with exit code 101", fix: "fix what its output reports" },
                    output: [
                      "running 412 tests",
                      "test look::a_changed_still_is_compared ... ok",
                      "test prove::reuses_a_pass_from_another_worktree ... FAILED",
                      "test look::a_gone_picture_still_shows ... FAILED",
                      "",
                      "---- prove::reuses_a_pass_from_another_worktree stdout ----",
                      "thread 'prove::reuses_a_pass_from_another_worktree' panicked at crates/fearlezz/tests/prove.rs:88:5:",
                      "assertion `left == right` failed: the second worktree ran the check again",
                      "  left: 2",
                      " right: 1",
                      "",
                      "test result: FAILED. 409 passed; 3 failed; 0 ignored; finished in 184.20s",
                    ].join("\n"),
                  }),
                },
                clippy: {
                  entry: passed("clippy", {
                    outcome: "failed",
                    exit_code: 101,
                    findings: [
                      { file: "crates/fearlezz/src/prove.rs", line: 212, level: "gate", rule: "clippy::redundant_clone", message: "redundant clone" },
                      { file: "crates/fearlezz/src/prove.rs", line: 240, level: "flag", rule: "clippy::needless_pass_by_value", message: "this argument is passed by value, but not consumed in the function body" },
                    ],
                    failure: {
                      what: "check `clippy` failed",
                      why: "blocking findings, such as crates/fearlezz/src/prove.rs:212 clippy::redundant_clone",
                      fix: "fix every finding",
                    },
                  }),
                },
              }),
            ),
          ],
          { review: review("failed", "The proof of 8f3c2a1 failed") },
        ),
      ),
    },
  },
  "waits-for-you": {
    world: {
      viewer: WRITER,
      files: FILES,
      live: live(
        // Proved in two legs: the macOS leg opened last and has no pictures, so the page must
        // open on the Linux leg, whose pictures wait.
        snapshot([run("r3", HEAD, "done", [{ id: "tests/macos", started: NOW - 200, entry: passed("tests/macos") }], ci("macos", 1201), NOW - 230), run("r2", HEAD, "done", looked(allPassed())), earlierRun], {
          review: review("waits", "7 pictures wait for your look at 8f3c2a1", { pictures: waitingPictures(), preview: "https://pr-61.harbor-preview.dev" }),
        }),
      ),
    },
  },
  "needs-change": {
    world: {
      viewer: WRITER,
      files: FILES,
      live: live(
        snapshot([run("r2", HEAD, "done", looked(allPassed()))], {
          review: review("needs_change", "1 picture needs change at 8f3c2a1", {
            pictures: waitingPictures().map((p) => ({
              ...p,
              standing: p.name === NOTE.picture ? "needs_change" : ["profile/desktop/dark.png", "team/desktop/light.png"].includes(p.name) ? "looks_right" : "waits",
            })),
            notes: [NOTE],
          }),
          notes: [NOTE],
          verdicts: [verdictOn("profile/desktop/dark.png"), verdictOn("team/desktop/light.png")],
        }),
      ),
    },
  },
  // A look whose changes are keyed: two changes many pictures show, reviewed first, then the
  // rest one by one.
  changes: { world: changesWorld() },
  // The same, with one picture of the first change said to look right in an earlier visit.
  "changes-begun": { world: changesWorld(["profile/desktop/light.png"]) },
  // One look answers for two more pictures, on which only some of it changed.
  "changes-less": { world: changesWorld([], LESS_LOOK) },
  // Pushed again after a review: the profile changed since mara said its dark theme looks right
  // and since the note on its light theme, so both say to look again.
  "look-again": {
    world: {
      viewer: WRITER,
      files: FILES,
      // The page compares what the dark theme and the film show now with what they showed when
      // mara said they look right, so those are real pictures, which it can decode.
      runFiles: {
        r2: { ...FILES, "looks/profile/dark/before.svg": { type: PNG, body: fixture("base.png") }, "looks/profile/dark/after.svg": { type: PNG, body: fixture("now.png") } },
        r1: { ...FILES, "looks/profile/dark/after.svg": { type: PNG, body: fixture("look.png") }, "looks/checkout/after.webm": { type: WEBM, body: fixture("look.webm") } },
      },
      live: live(
        snapshot(
          [
            run("r2", HEAD, "done", lookedAgain({ ...KEYS, [AGAIN_FILM]: "key-film" })(allPassed())),
            run("r1", OLD_HEAD, "done", lookedAgain({ ...OLD_KEYS, [AGAIN_FILM]: "old-film" })(allPassed()), ci("linux", 1188), NOW - 5400),
          ],
          {
          review: review("needs_change", "1 picture needs change at 8f3c2a1", {
            pictures: [...waitingPictures(), { check: "ee-page-look", name: AGAIN_FILM, key: "key-film", standing: "waits" as const, changed_since: { verdict: AGAIN_FILM_VERDICT } }].map((p) =>
              p.name === NOTE.picture
                ? { ...p, standing: "needs_change", changed_since: { notes: [AGAIN_NOTE.id] } }
                : p.name === "profile/desktop/dark.png"
                  ? { ...p, changed_since: { verdict: AGAIN_VERDICT } }
                  : p.name === "team/desktop/light.png"
                    ? { ...p, standing: "looks_right" }
                    : p,
            ),
            notes: [AGAIN_NOTE],
          }),
          notes: [AGAIN_NOTE],
          verdicts: [AGAIN_VERDICT, AGAIN_FILM_VERDICT, verdictOn("team/desktop/light.png")],
        },
        ),
      ),
    },
  },
  // GitHub says the proof workflow ended 41 minutes ago, yet review still says CI is proving:
  // the needs you sheet says so, with Check again for a person with write access.
  stuck: { world: stuckWorld(WRITER) },
  // The same, for a person who may only look: the button dashed, the sweep sentence instead.
  "stuck-read-only": { world: stuckWorld(READER) },
  "weaker-proof": {
    world: {
      viewer: ADMIN,
      live: live(
        snapshot([run("r2", HEAD, "done", allPassed())], {
          review: {
            ...review("failed", "", { weakened: WEAKENED, to_accept: "r2" }),
            title: {
              read: "The proof of 8f3c2a1 failed: what it weakens waits for an admin's accept",
              write: "The proof of 8f3c2a1 failed: what it weakens waits for an admin's accept",
              admin: "The proof of 8f3c2a1 failed: what it weakens waits for your accept",
            },
          },
        }),
      ),
    },
  },
  local: {
    world: {
      viewer: WRITER,
      files: FILES,
      live: live(snapshot([run("l1", HEAD, "done", looked(allPassed()), { kind: "local", login: "claude" }, NOW - 60)])),
    },
  },
  // One without pictures, so what was asked, which only CI can show, is in sight.
  "asked-local": {
    world: {
      viewer: WRITER,
      live: live(snapshot([run("l1", HEAD, "done", allPassed(), { kind: "local", login: "claude" }, NOW - 60)], { what_for: ASKED_EARLY })),
    },
  },
  // The check failed on the base, so every picture is new; proved in legs whose job, as on
  // GitHub, is the same name for each.
  "no-before": {
    world: {
      viewer: WRITER,
      files: FILES,
      live: live(
        snapshot(
          [
            run("r3", HEAD, "done", [{ id: "tests/macos", started: NOW - 200, entry: passed("tests/macos") }], ci("macos", 1201, "leg"), NOW - 230),
            run(
              "r2",
              HEAD,
              "done",
              allPassed().map((c) => (c.id === "ee-page-look" ? { ...c, look: FIRST_LOOK, keys: FIRST_KEYS } : c)),
              ci("linux", 1201, "leg"),
            ),
          ],
          {
            review: review("waits", "7 pictures wait for your look at 8f3c2a1", {
              pictures: FIRST_LOOK.items.map((p) => ({ check: "ee-page-look", name: p.name, key: FIRST_KEYS[p.name]!, standing: "waits" })),
            }),
          },
        ),
      ),
    },
  },
  shared: {
    path: SHARE_PATH,
    world: {
      files: FILES,
      live: live(
        snapshot([run("r2", HEAD, "done", looked(allPassed()))], {
          review: review("waits", "7 pictures wait for a look at 8f3c2a1", { pictures: waitingPictures() }),
        }),
      ),
    },
  },
};

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/**
 * A listed work with its standing, word and waits as `Listed::worded`
 * (crates/fearlezz-proof/src/events.rs) derives them from its newest run and counts, so the stills
 * show only words the host sends. A conflict is its word only when no CI ran for its head (no
 * `latest`); one that was proven says it beside its own.
 */
function listed(n: number, branch: string, title: string | null, more: Partial<Listed> = {}): Listed {
  const work: Listed = {
    work: { repository: REPOSITORY, branch, pull: title ? { number: n, title } : null },
    path: title ? `/${REPOSITORY}/pull/${n}` : `/${REPOSITORY}/tree/${branch}`,
    seq: 10 + n,
    active: NOW - n * 1800,
    latest: { head: HEAD, source: ci("linux", 1200 + n), state: "done", failed: 0 },
    pictures: 0,
    notes: 0,
    weakened: false,
    standing: "none",
    word: "",
    waits: [],
    ...more,
  };
  const waits = [
    ...(work.pictures > 0 ? [`${plural(work.pictures, "picture")} to look at`] : []),
    ...(work.notes > 0 ? [plural(work.notes, "open note")] : []),
    ...(work.weakened ? ["a weakening to accept"] : []),
  ];
  const l = work.latest;
  const standing: Listed["standing"] = !l
      ? work.conflict
        ? "conflict"
        : "none"
      : l.state === "running"
        ? "running"
        : l.state === "cancelled"
          ? "cancelled"
          : l.failed > 0
            ? "failed"
            : waits.length
              ? "waits"
              : "passed";
  const words = { none: "no run yet", running: "running", passed: "passed", waits: "waits for a person", failed: "failed", cancelled: "stopped", conflict: "merge conflict" };
  const word = standing === "conflict" ? `${words.conflict} with ${work.conflict}` : words[standing];
  return { ...work, standing, word, waits };
}

// The strip of runs: a screen pushed three times, each run showing it differently. mara said
// the second push looks right, an agent's local run showed the same, and the newest push
// changed it again, so its still and its film open compared with that look. The pictures are
// real PNGs and VP9 films, since the page compares runs other than the base itself; the CLI's
// answers for the same files are beside them (crates/fearlezz/tests/fixtures/compare).
const FIRST_HEAD = "5d1c0e9a7b3f2e4d6c8a0b1f3e5d7c9a2b4f6e81";
const STRIP_STILL = "profile/desktop/light.png";
const STRIP_FILM = "checkout/desktop.webm";
/** What the strip's films say happened in them: a load whose timing may change, then two steps. */
const STRIP_MARKS: Marks = {
  marks: [
    { name: "opened", at: 0.3 },
    { name: "paid", at: 0.8 },
  ],
  spans: [{ name: "loading", start: 0, end: 0.3, timing: "free" }],
};
const STRIP_LOOK: Look = {
  check: "ee-page-look",
  base_commit: OLD_HEAD,
  base_result: "passed",
  items: [
    { name: STRIP_STILL, kind: "still", change: "changed", summary: "Changed in 1 place.", before: "looks/profile/before.png", after: "looks/profile/after.png", comparison: answerOf("base-still.json") },
    { name: STRIP_FILM, kind: "film", change: "changed", summary: "Changed in 1 state.", before: "looks/checkout/before.webm", after: "looks/checkout/after.webm", comparison: answerOf("base-film.json"), marks: STRIP_MARKS, before_marks: STRIP_MARKS },
  ],
};
/** What a run of the strip showed: `still` and `film` as the files it took. */
const stripRun = (id: string, head: string, shows: "base" | "look" | "now", source: Source, opened: number, key: string = shows): Run =>
  run(
    id,
    head,
    "done",
    allPassed().map((c) =>
      c.id === "ee-page-look"
        ? {
            ...c,
            look: { ...STRIP_LOOK, items: STRIP_LOOK.items.map((p) => ({ ...p, change: shows === "base" ? ("same" as const) : p.change })) },
            keys: { [STRIP_STILL]: `still-${key}`, [STRIP_FILM]: `film-${key}` },
          }
        : c,
    ),
    source,
    opened,
  );
/** A run's files: the base's before and what it showed as its after. */
const stripFiles = (shows: "base" | "look" | "now"): NonNullable<World["files"]> => ({
  "looks/profile/before.png": { type: PNG, body: fixture("base.png") },
  "looks/profile/after.png": { type: PNG, body: fixture(`${shows}.png`) },
  "looks/checkout/before.webm": { type: WEBM, body: fixture("base.webm") },
  "looks/checkout/after.webm": { type: WEBM, body: fixture(`${shows}.webm`) },
});
const lookedAt = (picture: string, run: string, head: string, at: number): PictureVerdict => ({
  check: "ee-page-look",
  picture,
  key: picture === STRIP_STILL ? "still-look" : "film-look",
  by: "mara",
  at,
  run,
  head,
});
export const STRIP: { world: World; still: string; film: string } = {
  still: `ee-page-look/${STRIP_STILL}`,
  film: `ee-page-look/${STRIP_FILM}`,
  world: {
    viewer: WRITER,
    runFiles: { r3: stripFiles("now"), l2: stripFiles("look"), r2: stripFiles("look"), r1: stripFiles("base") },
    live: live(
      snapshot(
        [
          stripRun("r3", HEAD, "now", ci("linux", 1201), NOW - 240),
          stripRun("l2", OLD_HEAD, "look", { kind: "local", login: "claude" }, NOW - 3000),
          stripRun("r2", OLD_HEAD, "look", ci("linux", 1188), NOW - 5400),
          stripRun("r1", FIRST_HEAD, "base", ci("linux", 1150), NOW - 9000),
        ],
        {
          review: review("waits", "2 pictures wait for your look at 8f3c2a1", {
            pictures: [STRIP_STILL, STRIP_FILM].map((name) => ({
              check: "ee-page-look",
              name,
              key: name === STRIP_STILL ? "still-now" : "film-now",
              standing: "waits" as const,
              changed_since: { verdict: lookedAt(name, "r2", OLD_HEAD, NOW - 5000) },
            })),
          }),
          verdicts: [lookedAt(STRIP_STILL, "r2", OLD_HEAD, NOW - 5000), lookedAt(STRIP_FILM, "r2", OLD_HEAD, NOW - 5000)],
        },
      ),
    ),
  },
};

/** The strip's newest push alone, whose film changed only where the base's own two films differ:
 * it asks nobody, and says why, while its still waits. The saved film is the after of `differs` and
 * the before of `shows`, so both must say the same of it. */
export const VARIES: { world: World; film: string } = {
  film: STRIP.film,
  world: {
    viewer: WRITER,
    files: stripFiles("now"),
    live: live(
      snapshot(
        [stripRun("r3", HEAD, "now", ci("linux", 1201), NOW - 240)].map((r) => ({
          ...r,
          checks: r.checks.map((c) => ({
            ...c,
            ...(c.look && {
              look: {
                ...c.look,
                items: c.look.items.map((p) => ({ ...p, ...(p.kind === "film" && { varies: { run: 9120, commit: c.look!.base_commit, films: { saved: "5".repeat(64), before: "b".repeat(64), after: "a".repeat(64) }, shows: { ...p.comparison!, states_before: p.comparison!.states_after, verdict: "same", moments: [], pairs: [] }, differs: p.comparison! } }) })),
              },
            }),
          })),
        })),
        {
          review: review("waits", "1 picture waits for your look at 8f3c2a1", {
            pictures: [{ check: "ee-page-look", name: STRIP_STILL, key: "still-now", standing: "waits" }],
          }),
        },
      ),
    ),
  },
};

// A long history: the same screen pushed often, each run showing it a little differently (each
// its own content), around the look and the newest push of STRIP. Most of it folds.
const stripLive = STRIP.world.live as Live & Snapshot;
const [stripNow, ...stripEarlier] = stripLive.runs;
const LONG_RUNS = [
  ...["y3", "y2", "y1"].map((id, k) => stripRun(id, OLD_HEAD, "look", ci("linux", 1199 - k), NOW - 600 - k * 600, id)),
  ...stripEarlier.slice(0, 2),
  ...["x4", "x3", "x2", "x1"].map((id, k) => stripRun(id, FIRST_HEAD, "base", ci("linux", 1180 - k), NOW - 6000 - k * 600, id)),
  ...stripEarlier.slice(2),
];
export const LONG_STRIP: World = {
  ...STRIP.world,
  runFiles: { ...STRIP.world.runFiles, ...Object.fromEntries(LONG_RUNS.filter((r) => /^[xy]/.test(r.id)).map((r) => [r.id, stripFiles(r.id.startsWith("x") ? "base" : "look")])) },
  live: live({ ...stripLive, runs: [stripNow!, ...LONG_RUNS] }),
};

// The strip's newest film, its step reached later than before: the before film pays at 0.6 s
// and the after film at 1.2 s, so the comparison aligned them there. Before the mark the before
// film has no footage for 0.6 s, after it the after film for 0.6 s.
const ALIGNED_TIMELINE = [
  { at: 0, length: 1.2, before: { from: 0, to: 0.6, delay: 0.6 }, after: { from: 0, to: 1.2, delay: 0 } },
  { at: 1.2, length: 1.4, before: { from: 0.6, to: 2, delay: 0 }, after: { from: 1.2, to: 2, delay: 0 } },
];
const alignedRun = (r: Run): Run => ({
  ...r,
  checks: r.checks.map((c) =>
    c.look
      ? {
          ...c,
          look: {
            ...c.look,
            items: c.look.items.map((p) =>
              p.name === STRIP_FILM
                ? {
                    ...p,
                    before_marks: { marks: [{ name: "paid", at: 0.6 }] },
                    marks: { marks: [{ name: "paid", at: 1.2 }] },
                    comparison: { ...p.comparison!, timeline: ALIGNED_TIMELINE },
                  }
                : p,
            ),
          },
        }
      : c,
  ),
});
export const ALIGNED: World = { ...STRIP.world, live: live({ ...stripLive, runs: [alignedRun(stripNow!), ...stripEarlier] }) };

/** How the checks of a busy repository hold up over its newest 30 runs, the same every time:
 * which runs fail, and how long each check takes, follow from the run's number alone. */
const LANDING_HEALTH: Health = (() => {
  const RUNS = 30;
  const failing = (n: number, every: number, at: number) => n % every === at;
  const checks = [
    { id: "ee-page-look", median: 412, fails: (n: number) => failing(n, 9, 4) },
    { id: "tests/ee", median: 236, fails: (n: number) => failing(n, 13, 7) },
    { id: "tests", median: 128, fails: () => false },
    { id: "clippy", median: 47, fails: (n: number) => failing(n, 11, 2) },
    { id: "fmt", median: 3, fails: () => false },
  ];
  // Newest first, as the host sends them; every fifth run reuses tests and clippy.
  const runs = Array.from({ length: RUNS }, (_, n) => n);
  const seconds = (median: number, n: number) => Math.round(median * (0.85 + ((n * 7) % 10) / 30));
  const trailOf = (c: (typeof checks)[number]): Health["checks"][number]["trail"] =>
    runs.map((n) =>
      n % 5 === 3 && (c.id === "tests" || c.id === "clippy")
        ? { kind: "reused" }
        : c.fails(n)
          ? { kind: "failed", seconds: seconds(c.median, n) }
          : { kind: "passed", seconds: seconds(c.median, n) },
    );
  const history = runs.map((n) => {
    const failed = checks.filter((c) => c.fails(n)).map((c) => c.id);
    return {
      at: NOW - 3600 * (2 + n * 5),
      took: 380 + ((n * 37) % 160) + (failed.length ? 60 : 0),
      branch: n % 4 === 0 ? "main" : ["feat/profile-save", "fix/queue-slot", "feat/notes-on-films"][n % 3]!,
      path: n % 4 === 0 ? `/${REPOSITORY}/work/main` : `/${REPOSITORY}/pull/${n + 1}`,
      passed: failed.length === 0,
      failed,
      reused: n % 5 === 3 ? 2 : 0,
    };
  });
  return {
    runs: RUNS,
    history,
    checks: checks.map((c) => {
      const trail = trailOf(c);
      const ran = trail.filter((m) => m.kind === "passed" || m.kind === "failed");
      return {
        id: c.id,
        ran: ran.length,
        failed: trail.filter((m) => m.kind === "failed").length,
        median: c.median,
        slowest: Math.round(c.median * 1.6),
        newest: c.id === "clippy" ? 78 : seconds(c.median, 0),
        trail,
      };
    }),
    flips: [{ check: "tests/ee on linux", times: 2, last: NOW - 3600 * 5, path: `${REPOSITORY_PATH}/work/feat%2Fdark-mode` }],
    flaky: [
      { check: "tests/ee", name: "a_live_page_of_a_private_repository_ends_with_its_access", times: 3, last: NOW - 3600 },
      { check: "ee-page-look", name: "films.look.ts > a film plays from its first mark", times: 1, last: NOW - 86400 * 2 },
    ],
    failing: [
      { check: "ee-page-look", name: "pages.look.ts > repository page: works", times: 4, last: NOW - 3600 * 22 },
      { check: "clippy", name: "ee/host/src/home.rs:110 unreachable_pub", times: 3, last: NOW - 3600 * 12 },
    ],
    reused: 12,
    saved: 2100,
    time: {
      attempts: RUNS,
      took: 470,
      lanes: [
        {
          name: "linux",
          gate: false,
          opens: 0,
          ends: 318,
          checks: [
            { check: "fmt", from: 4, seconds: 3, ran: RUNS, failed: 0 },
            { check: "clippy", from: 8, seconds: 47, ran: 24, failed: 3 },
            { check: "tests", from: 56, seconds: 128, ran: 24, failed: 0 },
            { check: "tests/ee", from: 60, seconds: 236, ran: RUNS, failed: 2 },
          ],
        },
        { name: "looks", gate: false, opens: 9, ends: 440, checks: [{ check: "ee-page-look", from: 20, seconds: 412, ran: RUNS, failed: 4 }] },
        { name: "macos", gate: false, opens: 31, ends: 452, checks: [{ check: "ios looks", from: 70, seconds: 330, ran: RUNS, failed: 1 }] },
        { name: "gate", gate: true, opens: 455, ends: 470, checks: [] },
      ],
    },
  };
})();

/** The repository whose proof the landing page's foot names. */
const SHOWCASE = "fearlezz-dev/fearlezz";

const other = (n: number, repository: string, branch: string, title: string, more: Partial<Listed> = {}): Listed => {
  const l = listed(n, branch, title, more);
  return { ...l, work: { ...l.work, repository }, path: `/${repository}/pull/${n}` };
};

/** An ask of pull request `n`, waiting for `minutes`. */
const ask = (kind: AskKind, n: number, title: string, words: string, minutes: number, repository = REPOSITORY): Waiting => ({
  kind,
  work: { repository, branch: `feat/${n}`, pull: { number: n, title } },
  path: `/${repository}/pull/${n}`,
  words,
  since: NOW - minutes * 60,
});
const LOOKS = [
  ask("look", 1, "feat: save the profile in one step", "5 pictures to look at.", 14),
  ask("look", 12, "feat: a new pricing table", "1 picture to look at.", 125, "seamlezz/site"),
];
const ASKS = [
  ...LOOKS,
  ask("merge", 137, "feat: a film plays on from where it was", "Proven, and every picture looks right.", 38),
  ask("merge", 8, "chore: bump the ingress chart", "Proven, and nothing to look at.", 3, "seamlezz/infra"),
  ask("accept", 3, "feat: tests run on one leg", "It proves less than its base requires.", 51),
  ask("stuck", 139, "fix: a waiter names the check it waits behind", "Review says the proof was cancelled, though GitHub says every job passed.", 180),
  ask("conflict", 10, "feat: share a work's page", "It conflicts with main, so no CI proves it.", 26 * 60),
];

/** A repository whose owner and name are as long as GitHub takes them. */
const LONG_REPOSITORY = `an-organization-with-a-very-long-name-39/${"a-repository-name-that-uses-every-character-".repeat(3).slice(0, 100)}`;

/** The states of the home page and the list at `/repositories`: the still's screen is `home/<name>`. */
export const HOME_STATES: Record<string, World> = {
  "signed-out": { home: "signed-out", landing: { repository: SHOWCASE, files: "/files", health: LANDING_HEALTH } },
  "signed-out-quiet": { home: "signed-out" },
  waits: {
    home: {
      login: "mara",
      asks: LOOKS,
      starts: [],
      starts_unread: [],
      unsure: 0,
      finding: false,
      waits: [
        listed(1, "feat/profile-save", "feat: save the profile in one step", { pictures: 5 }),
        other(12, "seamlezz/site", "feat/pricing", "feat: a new pricing table", { notes: 1 }),
        listed(3, "feat/tests-on-one-leg", "feat: tests run on one leg", { weakened: true }),
      ],
      mine: [
        listed(2, "fix/queue-slot", "fix: a waiter names the check it waits behind", {
          latest: { head: HEAD, source: ci("linux", 1202), state: "running", failed: 0 },
        }),
        listed(4, "spike/svg-thumbs", null, { latest: { head: HEAD, source: { kind: "local", login: "mara" }, state: "done", failed: 2 } }),
      ],
      repositories: [
        { repository: REPOSITORY, main: listed(0, "main", null), waiting: 2, failing: 1, active: NOW - 600 },
        {
          repository: "seamlezz/site",
          main: { ...listed(20, "main", null, { latest: { head: HEAD, source: ci("linux", 1220), state: "done", failed: 1 } }), work: { repository: "seamlezz/site", branch: "main" } },
          waiting: 1,
          failing: 0,
          active: NOW - 7200,
        },
        { repository: "seamlezz/infra", waiting: 0, failing: 0, active: NOW - 86400 * 3 },
      ],
    },
  },
  calm: {
    home: {
      login: "mara",
      asks: [],
      starts: [],
      starts_unread: [],
      unsure: 0,
      finding: false,
      waits: [],
      mine: [],
      repositories: [{ repository: REPOSITORY, main: listed(0, "main", null), waiting: 0, failing: 0, active: NOW - 600 }],
    },
  },
  // GitHub did not answer about the only repository they read before.
  unsure: { home: { login: "mara", asks: [], starts: [], starts_unread: [], unsure: 1, finding: false, waits: [], mine: [], repositories: [] } },
  // Someone whose repositories have sent no proof, and someone whose are still being found.
  empty: { home: { login: "mara", asks: [], starts: [], starts_unread: [], unsure: 0, finding: false, waits: [], mine: [], repositories: [] } },
  finding: { home: { login: "mara", asks: [], starts: [], starts_unread: [], unsure: 0, finding: true, waits: [], mine: [], repositories: [] } },
  // Names as long as GitHub takes them, and every way a default branch may stand.
  "long-names": {
    home: {
      login: "a-developer-with-a-login-of-39-characters",
      asks: LOOKS,
      starts: [],
      starts_unread: [],
      unsure: 1,
      finding: false,
      waits: [],
      mine: [
        other(31, LONG_REPOSITORY, "feat/a-branch-that-says-everything-the-change-does-and-then-some-more", "feat: a title that goes on for longer than a row of the list has room for, on a desktop as well as on a phone", {
          pictures: 12,
          notes: 3,
          conflict: "release/2026-12-maintenance-of-the-long-lived-branch",
        }),
      ],
      repositories: [
        {
          repository: LONG_REPOSITORY,
          main: { ...listed(0, "release/2026-12-maintenance-of-the-long-lived-branch", null, { latest: { head: HEAD, source: ci("linux", 1231), state: "done", failed: 2 } }) },
          waiting: 12,
          failing: 7,
          active: NOW - 60,
        },
        { repository: "seamlezz/site", main: listed(21, "main", null, { latest: { head: HEAD, source: ci("linux", 1221), state: "running", failed: 0 } }), waiting: 0, failing: 0, active: NOW - 120 },
        { repository: "seamlezz/infra", main: listed(22, "main", null, { latest: { head: HEAD, source: ci("linux", 1222), state: "cancelled", failed: 0 } }), waiting: 1, failing: 0, active: NOW - 86400 * 40 },
      ],
    },
  },
};

/** The repository's health: the landing's, with a few quick checks more, which fold away. */
const quick = (id: string, seconds: number): Health["checks"][number] => ({
  id,
  ran: 30,
  failed: 0,
  median: seconds,
  slowest: seconds + 1,
  newest: seconds,
  trail: Array.from({ length: 30 }, () => ({ kind: "passed", seconds }) as const),
});
const REPOSITORY_HEALTH: Health = {
  ...LANDING_HEALTH,
  // Each check names the CI job it ran on, as a split proof's legs do.
  checks: [...LANDING_HEALTH.checks, quick("actionlint", 2), quick("commits", 1), quick("rules", 1)].map((c) => ({ ...c, platform: c.id === "ee-page-look" ? "looks" : "linux" })),
};

/** A published release, by its tag, how many days ago, and its name when it has one. */
const release = (tag: string, days: number, name = tag): Release => ({
  tag,
  name,
  published: NOW - days * 86400,
  prerelease: tag.includes("-rc"),
  url: `https://github.com/${REPOSITORY}/releases/tag/${tag}`,
});
const RELEASES: Releases = {
  kind: "listed",
  releases: [release("v1.5.0-rc.1", 0.1), release("v1.4.0", 6, "Pictures that changed the same way are looked at once"), release("v1.3.2", 21)],
  more: false,
};
const NO_RELEASES: Releases = { kind: "listed", releases: [], more: false };

/** The health of a repository no CI run has ended with its proof in yet. */
const NO_RUNS: Health = { runs: 0, history: [], checks: [], flips: [], flaky: [], failing: [], reused: 0, saved: 0, time: { attempts: 0, took: 0, lanes: [] } };

/** The repository page's states: the still's screen is `repository/<name>`. */
export const REPOSITORY_STATES: Record<string, World> = {
  works: {
    live: {
      kind: "snapshot",
      repository: REPOSITORY,
      main: "main",
      works: [
        listed(0, "main", null),
        listed(1, "feat/profile-save", "feat: save the profile in one step", { pictures: 5 }),
        listed(2, "fix/queue-slot", "fix: a waiter names the check it waits behind", {
          latest: { head: HEAD, source: ci("linux", 1202), state: "running", failed: 1 },
        }),
        listed(3, "feat/tests-on-one-leg", "feat: tests run on one leg", {
          weakened: true,
          latest: { head: HEAD, source: ci("linux", 1203), state: "done", failed: 2 },
        }),
        listed(4, "spike/svg-thumbs", null, { latest: { head: HEAD, source: { kind: "local", login: "claude" }, state: "done", failed: 0 } }),
        listed(5, "chore/bump-wrangler", "chore: bump wrangler"),
        listed(6, "feat/notes-on-films", "feat: notes on a moment of a film", { notes: 1 }),
        listed(7, "docs/roadmap", "docs: what comes next", {
          latest: { head: HEAD, source: ci("linux", 1207), state: "cancelled", failed: 0 },
        }),
        listed(8, "feat/dark-mode", "feat: dark mode", { work: { repository: REPOSITORY, branch: "feat/dark-mode", pull: { number: 8, title: "feat: dark mode" }, closed: true } }),
        listed(9, "fix/typo", "fix: a typo in the README", { work: { repository: REPOSITORY, branch: "fix/typo", pull: { number: 9, title: "fix: a typo in the README" }, closed: true } }),
        listed(10, "feat/share-links", "feat: share a work's page", { conflict: "main", latest: null }),
      ],
    },
    health: REPOSITORY_HEALTH,
    releases: RELEASES,
  },
  // A repository nothing has proven yet: the page is one fresh sheet.
  empty: { live: { kind: "snapshot", repository: REPOSITORY, works: [] }, health: NO_RUNS, releases: NO_RELEASES },
  // Work is open but no CI run ended with its proof yet: sections 2 to 4 are ghosts, said once.
  "no-runs": {
    live: {
      kind: "snapshot",
      repository: REPOSITORY,
      main: "main",
      works: [listed(0, "main", null, { latest: { head: HEAD, source: ci("linux", 1301), state: "running", failed: 0 } }), listed(1, "feat/first-proof", "feat: prove the first change", { latest: { head: HEAD, source: ci("linux", 1302), state: "running", failed: 0 } })],
    },
    health: NO_RUNS,
    releases: NO_RELEASES,
  },
  // Runs ended but nothing is open, no test was flaky and no job of those runs was timed.
  "no-open": {
    live: { kind: "snapshot", repository: REPOSITORY, main: "main", works: [listed(0, "main", null)] },
    health: { ...REPOSITORY_HEALTH, flips: [], flaky: [], time: { attempts: 3, took: 470, lanes: [] }, checks: REPOSITORY_HEALTH.checks.map((c) => ({ ...c, platform: null })) },
    releases: NO_RELEASES,
  },
  // The host could not answer for its health: one notice says so, once.
  unloaded: { live: { kind: "snapshot", repository: REPOSITORY, main: "main", works: [listed(0, "main", null)] }, releases: RELEASES },
};

/** Works that conflict with their base: one that passed before its base moved on, one whose
 * pictures wait, and one no CI ran for. */
export const REPOSITORY_CONFLICTS: World = {
  live: {
    kind: "snapshot",
    repository: REPOSITORY,
    main: "main",
    works: [
      listed(0, "main", null),
      listed(1, "feat/profile-save", "feat: save the profile in one step", { pictures: 5, conflict: "main" }),
      listed(2, "feat/approved", "feat: an approval that outlives its base", { conflict: "main" }),
      listed(3, "feat/share-links", "feat: share a work's page", { conflict: "main", latest: null }),
      listed(5, "chore/bump-wrangler", "chore: bump wrangler"),
    ],
  },
  health: REPOSITORY_HEALTH,
};


/** Pushed again with nothing the look reads changed, yet the dark profile came out other than
 * when mara said it looks right: the looks right holds, marked unstable. */
export const UNSTABLE_WORLD: World = {
  viewer: WRITER,
  files: FILES,
  live: live(
    snapshot(
      [
        run("r2", HEAD, "done", sameInputs(looked(allPassed()))),
        run("r1", OLD_HEAD, "done", sameInputs(lookedAgain(OLD_KEYS)(allPassed())), ci("linux", 1188), NOW - 5400),
      ],
      {
        review: review("waits", "6 pictures wait for a look at 8f3c2a1", {
          pictures: waitingPictures().map((p) => (p.name === UNSTABLE ? { ...p, standing: "looks_right" as const, unstable: true } : p)),
        }),
        verdicts: [UNSTABLE_VERDICT],
      },
    ),
  ),
};

/** Mara's home, with `asks` waiting for them. */
const needing = (asks: Waiting[], more: Partial<Home> = {}): World => ({ home: { ...(HOME_STATES.waits!.home as Home), asks, ...more } });

/** `n` pull requests whose workflows GitHub holds until someone starts them. */
const held = (n: number): Start[] =>
  Array.from({ length: n }, (_, i) => ({ repository: REPOSITORY, pull: 300 + i, title: `docs: fix typo ${i + 1}`, url: `https://github.com/${REPOSITORY}/pull/${300 + i}`, since: NOW - 3600 * (n - i) }));

/** The overview's states: the still's screen is `needs/<name>`. */
export const NEEDS_STATES: Record<string, World> = {
  overview: needing(ASKS),
  "one-ask": needing(LOOKS.slice(0, 1)),
  // Nothing waits for them, while CI proves one change of theirs and another failed.
  empty: needing([]),
  // GitHub did not answer about some repositories: beside an ask, and with none known.
  "unsure-some": needing(LOOKS.slice(0, 1), { unsure: 1 }),
  "unsure-all": needing([], { unsure: 2 }),
  // Someone new, whose repositories the host still looks for.
  finding: needing([], { finding: true, waits: [], mine: [], repositories: [] }),
  // Pull requests whose workflows wait to be started on GitHub: beside asks, alone, and many.
  starts: needing(ASKS, { starts: held(2) }),
  "starts-only": needing([], { starts: held(1) }),
  "starts-many": needing(LOOKS.slice(0, 1), { starts: held(8) }),
  // Some may wait that the host could not read: alone, and beside asks and those it knows.
  "starts-unread": needing([], { starts_unread: [REPOSITORY] }),
  "starts-unread-some": needing(LOOKS.slice(0, 1), { starts: held(2), starts_unread: [REPOSITORY, "mara/site"] }),
  // More than any window holds.
  many: needing(Array.from({ length: 24 }, (_, i) => ask("look", 200 + i, `feat: part ${i + 1} of the redesign`, `${i + 2} pictures to look at.`, 24 * 60 - i))),
};

/** What the admin section of the repository page is told, with something in every block. */
export const ADMIN_FULL: Admin = {
  role: "admin",
  stuck: [
    { path: `/${REPOSITORY}/pull/142`, branch: "feat/notes-on-films", pull: 142, title: "feat: notes on a moment of a film", stuck: { cause: "proving", since: NOW - 41 * 60, said: STUCK_SAID } },
    {
      path: `/${REPOSITORY}/pull/139`,
      branch: "fix/queue-slot",
      pull: 139,
      title: "fix: a waiter names the check it waits behind",
      stuck: { cause: "cancelled", since: NOW - 3 * 3600, said: "Review says the proof was cancelled, though GitHub says every job passed" },
    },
  ],
  weaker: [{ path: `/${REPOSITORY}/pull/137`, branch: "feat/tests-on-one-leg", pull: 137, title: "feat: tests run on one leg", run: "r7", head: HEAD, weakened: WEAKENED.slice(0, 1) }],
  owed: { check_runs: 2, comments: 1, tried_at: NOW - 180, error: "GitHub answered 502", next_at: NOW + 120, blocked: [] },
  roles: { read_at: NOW - 240, admin: ["jonas"], write: ["mara", "claude"], read: ["ines"] },
  swept: { at: NOW - 180, open: 14 },
};

/** The admin section's states, shown after key 6: `admin/<name>`. */
export const ADMIN_STATES: Record<string, World> = {
  full: { ...REPOSITORY_STATES.works!, admin: ADMIN_FULL },
  // Nothing stuck, nothing owed, nothing to accept: one strip, and Check all again.
  "all-clear": { ...REPOSITORY_STATES.works!, admin: { ...ADMIN_FULL, stuck: [], weaker: [], owed: { check_runs: 0, comments: 0, tried_at: NOW - 900, error: null, next_at: null, blocked: [] } } },
  // Something waits, but this person may only look: every tool dashed with why, no roles.
  "read-only": { ...REPOSITORY_STATES.works!, admin: { ...ADMIN_FULL, role: "read", weaker: [], roles: null } },
  // Only something owed: the other blocks say they are empty.
  "only-owed": { ...REPOSITORY_STATES.works!, admin: { ...ADMIN_FULL, stuck: [], weaker: [] } },
  "signed-out": { ...REPOSITORY_STATES.works! },
};

/** A person's settings, with two CLIs signed in and two shares made. */
const SETTINGS_FULL: Settings = {
  login: "mara",
  session: { ends: NOW + 8 * 3600 },
  clis: [
    { id: 4, used: NOW - 3 * 3600, ends: NOW - 3 * 3600 + 30 * 86400, signed_in: NOW - 12 * 86400, client: "fearlezz 0.9.1" },
    { id: 2, used: NOW - 26 * 86400, ends: NOW + 4 * 86400, signed_in: NOW - 61 * 86400, client: "fearlezz 0.8.4" },
  ],
  shares: [
    { id: "a1", hidden: false, repository: REPOSITORY, branch: "feat/profile-save", pull: 61, title: "feat: save the profile in one step", path: `/${REPOSITORY}/pull/61`, made_at: NOW - 2 * 86400, opened: 7, opened_at: NOW - 3600 },
    { id: "b2", hidden: false, repository: "seamlezz/site", branch: "feat/pricing", pull: 12, title: "feat: a new pricing table", path: "/seamlezz/site/pull/12", made_at: NOW - 600, opened: 0, opened_at: null },
    // Its maker can no longer read its repository: it names nothing of it, and stays to revoke.
    { id: "c3", hidden: true, made_at: NOW - 9 * 86400, opened: 1, opened_at: NOW - 8 * 86400 },
  ],
};

/** The endpoint this browser holds in the states where push is on here. */
export const HERE_ENDPOINT = "https://fcm.googleapis.com/fcm/send/this-browser";

/** Push on in this browser and a phone's home screen, every kind but a conflict pushing. */
const PUSH_ON: Push = {
  browsers: [
    { id: browserId(HERE_ENDPOINT), name: "Chrome", platform: "Linux", added: (NOW - 3 * 86400) * 1000 },
    { id: browserId("https://web.push.apple.com/phone"), name: "Home screen app", platform: "iPhone", added: (NOW - 2 * 3600) * 1000 },
  ],
  off: ["conflict"],
};

/** The settings page's states: `settings/<name>`. The band names the person from their home.
 * `full` has push off, `push-on` has it on here and on a phone, `push-not-set-up` is on a host
 * without a key to push with, and `push-stale` has push on here with a key the host no longer has. */
export const SETTINGS_STATES: Record<string, World> = {
  full: { home: HOME_STATES.waits!.home!, settings: SETTINGS_FULL, push: { browsers: [], off: [] } },
  empty: { home: HOME_STATES.waits!.home!, settings: { ...SETTINGS_FULL, clis: [], shares: [] }, push: { browsers: [], off: [] } },
  "push-on": { home: HOME_STATES.waits!.home!, settings: SETTINGS_FULL, push: PUSH_ON, pushHere: HERE_ENDPOINT },
  "push-not-set-up": { home: HOME_STATES.waits!.home!, settings: SETTINGS_FULL, push: { browsers: [], off: [] }, pushOff: true },
  "push-stale": { home: HOME_STATES.waits!.home!, settings: SETTINGS_FULL, push: PUSH_ON, pushHere: HERE_ENDPOINT, pushKey: "BOLDKEYS" },
};

// Everything that may need action at once, under names as long as they come: the default branch
// fails, changes wait and fail, reviews are stuck, and there are more releases than fit.
REPOSITORY_STATES.attention = {
  live: {
    kind: "snapshot",
    repository: REPOSITORY,
    main: "main",
    works: [
      listed(0, "main", null, { latest: { head: HEAD, source: ci("linux", 1230), state: "done", failed: 2 } }),
      listed(1, "feat/profile-save", "feat: a title that goes on for longer than a row of the list has room for, on a desktop as well as on a phone", { pictures: 5, notes: 1 }),
      listed(2, "fix/queue-slot", "fix: a waiter names the check it waits behind", { latest: { head: HEAD, source: ci("linux", 1202), state: "done", failed: 1 } }),
      listed(10, "feat/share-links", "feat: share a work's page", { conflict: "main", latest: null }),
    ],
  },
  health: REPOSITORY_HEALTH,
  admin: ADMIN_FULL,
  releases: {
    kind: "listed",
    releases: [
      release("2026.12.24-nightly-build-of-the-long-lived-maintenance-branch-rc.3", 1),
      release("v2.0.0", 3, "A release whose name says everything that changed in it, one part after the other, and then some more"),
      ...Array.from({ length: 8 }, (_, i) => release(`v1.${9 - i}.0`, 10 + i * 20)),
    ],
    more: true,
  },
};
