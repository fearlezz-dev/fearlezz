# Fearlezz hosted parts

Hosted, paid parts of Fearlezz. The open core in `crates/` never depends on anything here; it
only speaks the protocol below. The host reads `proof.json` through the core's own bundle
model, the small crate `crates/fearlezz-proof` (serde types, the review of a head, and who may
say what), so both always read one shape.

## Proof host

A Cloudflare Worker written in Rust (`workers-rs`), with R2 for files, D1 for records and one
Durable Object per piece of work, and per repository, for its open pages, and one per person for
their own space of agent sessions. CI streams a run to it
while the run goes (`fearlezz run --ci`), and so does a signed in developer's `fearlezz run`; the
host draws the work's page itself, live, for the people who may read the repository, who
review it there, and for anyone a writer gave a share link.

A repository opts in by installing the Fearlezz GitHub App and letting its workflow request
GitHub's OIDC token (`permissions: id-token: write`) on its proof job. Both are needed:
without either, CI still proves the commit but sends nothing, and there is no page or review.
CI asks whether the repository is installed before it sends anything; a job without the
permission says so in its log and job summary, and `fearlezz setup login` says whether the app
is installed on the repository it runs in. The app needs these repository permissions:

| Permission | For |
| --- | --- |
| **Metadata** read | who may read a repository, and who may write or administer it |
| **Checks** write | the `Fearlezz review` check run, found by its `external_id` before one is created |
| **Pull requests** write | the one review comment on each pull request, found by its marker before one is created, reading each work's pull request as its room observes it (open or closed, its head, title and author, whether it merges into its base), and merging it when a person asks on the host |
| **Actions** write | the `workflow_job` and `workflow_run` webhooks, reading the workflow runs, attempts and jobs of each work's branch as its room observes it, and running a failed proof job again once an admin accepts what it weakens |
| **Contents** write | the `delete` webhook, asking whether the branch of a work without a pull request is still there, so a deleted branch closes its work, and the squash merge of a pull request a person asks for on the host (read is enough without merging) |

and subscribes to the webhook events **Pull request**, **Workflow job**, **Workflow run** and **Delete**, sent to
`<APP_ORIGIN>/api/github/webhook` with the webhook secret. GitHub also sends every app the
**Installation** and **Installation repositories** events without a subscription.

### Protocol, version 2

Every API call from CI carries `Authorization: Bearer <token>`: a GitHub Actions OIDC token
whose `aud` is the host's origin (for example `https://fearlezz.seamlezz.com`, the default),
fetched afresh for each call. The host checks its signature against GitHub's keys, its issuer,
audience and expiry, and takes the repository from its `repository` claim. A token only ever
acts for its own repository. A run for a pull request needs a token whose `head_ref` is the
run's branch (and whose `ref` is `refs/pull/<n>/merge`); a run for a push needs `ref` =
`refs/heads/<branch>`. Only a token for the ref that opened a run writes it.

A developer's machine speaks the same protocol for a **local run**, with the CLI's host token
(`fzh_…`, see The CLI) instead: `fearlezz run` streams every run once the developer signed in
with `fearlezz setup login` and the host says the app is installed; without a sign in nothing
leaves the machine. The token opens and writes only its person's local runs (source `local`,
with their login, no pull request, no job), of repositories GitHub gives them write access to
(cached 5 minutes like every role), and uploads their blobs. `installed` then names the
repository: `GET /api/v2/installed?repository=<owner/name>`. A local run is the agent's word: it
never moves the work's head or review, the check run or the comment, and takes no verdict or
accept (notes, yes). The CLI waits at most 2 seconds to connect and 5 without a byte moving, and
after one failure sends nothing more for that run.

The bodies are the serde types of `crates/fearlezz-proof/src/events.rs`.

| Call | Does |
| --- | --- |
| `GET /api/v2/installed` | `200 {"installed": true}`, or `200 {"installed": false, "install": "<url>"}`. |
| `GET /api/v2/cli` | Needs no token. `200 {"latest": "<version>" \| null, "minimum": "<version>"}` (`version::Cli`): the newest release of Fearlezz, from GitHub's releases of `fearlezz-dev/fearlezz` and kept an hour (`null` when GitHub could not say), and `CLI_MINIMUM`, the lowest CLI version whose runs the host takes. |
| `POST /api/v2/runs` | Body `Open` (an OIDC token opens only a CI source, a CLI token only a local one with no `pull`, `400` otherwise): `{"repository", "branch", "pull"?: {"number", "title", "url"?}, "head", "base", "source": {"kind": "ci", "job", "run_url"?, "run_id", "run_attempt", "runner_name", "leg"?, "planned"?, "workflow"?, "gate"?}, "checks": ["<id>", ...]}`, the checks it plans in order; a CI source names its job exactly with `GITHUB_JOB`,
`GITHUB_RUN_ID`, `GITHUB_RUN_ATTEMPT` and `RUNNER_NAME`, which tell the legs of a matrix apart. A run of a proof Fearlezz split over several jobs (`fearlezz run --ci --leg`) also names its `leg` (`linux`, `macos/ui`), the leg it counts as in review whatever GitHub names its job, and `planned`, every leg of its plan: the review stays running until each has a run. Its gate (`fearlezz run --ci --gate`) opens a run of its own with no checks, `gate: true` and the plan of its attempt in `planned` (the same plan, also when it left no leg), and closes it with the gate's proof without its pictures, which the legs' runs show. A CI source names its `workflow` file (`.github/workflows/proof.yml`, from `GITHUB_WORKFLOW_REF`), by which the host knows the repository's proof workflows. Refused unless installed. Makes the work (one branch of one repository) if it is new. `201 {"run": "<id>", "url": "<page url>"}`. |
| `POST /api/v2/runs/<run>/checks` | Body `{"started": {"check": "<id>"}}` when a check starts, or `{"finished": {"check": <proof.json check entry>, "files": {"<path>": {"sha256", "size"}}, "look"?: <look>, "since"?: {"<picture>": {"<key>": <same>}}}}` when it ends, with the files it made (its output at `outputs/<id>.log`, its pictures at `looks/<folder>/...`) and, for a check that takes pictures, its look: the pictures compared with the base commit, as in `proof.json` (`400` when the look is of another check), and `since`: for each picture, whether it looks the same as each picture `approved` named for it. A check the run did not plan joins at the end. `200 {"missing": ["<sha256>", ...]}`: the blobs the host does not hold yet. |
| `POST /api/v2/runs/<run>/weakenings` | A CI run asks this before it judges what its change weakens; the gate of a split proof asks through its own run. Body `{"weakened": [<weakening>, ...]}`, one per part, each `{"check" or "setting", "hows", "was"?, "now"?}`: the part by name, every way it weakened, and the part as TOML in the base and the head config where it is there. `200 {"accepted": <accept> \| null}`: the admin's accept of the run's head (`{"head", "weakened", "by", "at"}`) when it covers exactly these weakenings (each part and its ways, in any order; never the TOML), nothing more or less, else `null`. `409` for a local run. |
| `GET /api/v2/runs/<run>/approved` | `200 {"<check>": {"<picture>": {"<key>": <marks> or null}}}`: for each picture of the work, the key of the newest looks right and of the pictures its open notes were made on, each with the marks its run's look gave that film, which the comparison times it from. A CI run compares each of its pictures with these before it says the check finished. |
| `GET /api/v2/runs/<run>/blobs/<sha256>` | The bytes of a file of the run's repository by its SHA-256, so the run can compare with an approved picture; `404` for one the host does not hold. |
| `PUT /api/v2/blobs/<sha256>` | The bytes of one missing file, with `Content-Length`. Stored by content, per repository, so a file that did not change is sent once. `204`. |
| `POST /api/v2/runs/<run>/done` | Body `{"proof": <proof.json>, "files": {...}}`: every file of the bundle. `409 {"error", "missing": [...]}` while a blob is missing (send them and say done again); otherwise the run is done, the proof's entries and looks are the checks' final word, and it answers `200 {"url": "<page url>"}`. |

A refusal answers `{"error": "<what to do>"}` with `401` for a token that does not pass, `403`
for a repository without the app or a token for another repository or ref, `400` for a body
the host cannot read (an unknown `proof.json` schema, bytes that do not hash to their name, a
`Content-Length` other than the file's size), `404` for a run of another repository, `409`
for a run that is done, or a blob no run of the repository names, and `426` when `POST
/api/v2/runs` comes from a CLI older than `CLI_MINIMUM`.

Every call of the CLI names its version in its `User-Agent` (`fearlezz/0.5.4`); one that names
none, as every CLI before 0.5.4, counts as `0.0.0`. `CLI_MINIMUM` (`wrangler.toml`, `0.0.0`
until a maintainer raises it) is raised when a run's protocol changes in a way older CLIs cannot
follow, while the path keeps `/api/v2`: the host then refuses to open their runs (the other
calls are not gated), and the CLI prints `proof page not sent: the proof host takes no runs
from Fearlezz <version>` with a `fix:` line to update, while its checks still run. Before that, the CLI asks `GET
/api/v2/cli` at most once a day (kept in the user cache folder, within a second or two; never
on CI, with `[host] off = true` or with `FEARLEZZ_NO_UPDATE_CHECK` set), and `fearlezz` and an
agent's session start say when a newer release is out or the host no longer takes this one, so
the agent updates it and tells the developer.

**A host error never fails the proof**, and a host never loosens it. What the change weakens
fails the job exactly as without a host, unless the host answers `weakenings` with an admin's
accept of exactly those weakenings at this head; the proof then names the accept
(`proof.json`'s `accepted`) and passes. A host that cannot be reached, refuses or answers
anything else means not accepted. CI prints `proof page: <url>` in its log and links the
page in the job summary; when a call fails it prints `proof page not sent: <why>` and stops
sending for that run, and the proof goes on.

### Pages

The host builds every URL. A work's page is at its branch or, once a run named one, its pull
request:

| Path | Shows |
| --- | --- |
| `/` | The home page: what waits for a person signed in, their own work and their repositories; for anyone else what Fearlezz is and a way to sign in (see below). |
| `/<owner>/<repo>` | The repository page: its default branch, its works, its pictures and its proof's health (see below). |
| `/<owner>/<repo>/work/<branch>` | The work's page (a branch with slashes keeps them, each segment escaped). |
| `/<owner>/<repo>/pull/<n>` | The same page, by its pull request. |
| `/-/share/<token>` | The work's page through a share link: for anyone, view only (see Share links). A GitHub owner never starts with a dash, so `/-/` names no repository. |
| `/live/...` | A page's live connection, at `/live` before the page's path. |
| `/settings` | Your settings: where you are signed in and the share links you made, for the session's person only; signed out it leads to sign in first. |
| `/login`, `/callback`, `/logout` | GitHub sign in. |

The page is a Solid app (`ee/app`) the worker serves from its static assets: the same
`index.html` for every page, which draws itself from its live connection. An unknown work, or a
repository the host holds no work of, is `404`. It answers `no-store`, may not be framed, its `connect-src` is `'self'` and
the files origin (the page reads a text there to diff it), and its `img-src` and `media-src`
name the files origin, the only place pictures load from. The comparing worker is a script of
its own under `/assets`, served without the page's headers, so its wasm and its fetches of two
pictures need nothing added to the page's policy.

Every state of the pages worth seeing is a fixture in `ee/app/e2e/states.ts`, in the proof
model's own types. The `ee-page-look` check shows each one with Playwright against a stand in
host (`ee/app/e2e/host.ts`: the live connection, the API and the files origin), at a fixed
clock, on desktop and mobile, light and dark, and Fearlezz compares the stills with the base
commit's. A new state of a page gets a fixture there, so its pull request shows it. The pages
in motion are films beside them (`ee/app/e2e/films.look.ts`: a run arriving live, comparing,
reviewing with the keys, a note made again on another theme and edited, full screen and zoom,
a picture to look at again, a failed run, a weaker proof, a new film, sharing and comparing
with earlier runs on the strip), compared the same way. `ee/app/e2e/compare.look.ts` checks the
strip, and that the page's comparison answers what the CLI answers for the same files
(`crates/fearlezz/tests/fixtures/compare`, whose answers the CLI's own tests check). Run it alone with
`fearlezz run ee-page-look`, or with `bunx playwright test --update-snapshots=all` in
`ee/app`; the stills land in `e2e/stills` and the films in `e2e/films`. The
tests start one browser for every two processors the run may use, so a CPU quota lowers it too;
`--workers` sets another number.

**Records.** D1 bills every row written, each index row of it too, so a run's records grow with
its checks, never with its files: a check's files are one JSON object on its `checks` row,
written with its entry, and the files done names one on the run's row (a run's files are both,
done's winning at a path). A blob a run named is a `blobs` row of its repository at once, with
its size and `held` 0 until its bytes come, which is what lets them be uploaded. A run of
pictures names hundreds of files, most of them the same bytes as the run before. The
`files` table of a row per file is read only by an upload the worker before named, and a
later migration drops it.

**Live.** D1 is the one record; the Durable Object of a work (`WorkRoom`) holds the WebSockets
of its open pages, which hibernate with it, and runs every write to the work, one at a time
(`blockConcurrencyWhile`): the write and the bump of the work's `seq` in one D1 batch, then the
event to its pages, then the review derived again when the write can move it. So pages get the
events in the order of their `seq`, each one more than the one before, and the review last
written is derived from the newest state. Nothing in a write waits for GitHub: the room's alarm
publishes the review right after (see Review), and every call to GitHub gives up after 10
seconds. The live connection's messages are `events::Live`:

- first `{"kind": "snapshot", "seq", "work", "runs"}`: the work and its newest 20 runs, each with
  its checks in order (planned, `started` at a time, or with their `entry`, and their `look`
  once compared);
- then `{"kind": "event", "seq", "run", "change"}` for each write, where `change` is `opened`
  (a new run), `started`, `finished` (with the check's look, its pictures' content keys and its
  `since`, if any), `done` (with every look and key) or `cancelled` (its job ended without done);
- and `{"kind": "work", "seq", "change"}` for what belongs to the work, not one run: a
  `verdict`, a verdict `withdrawn` (its `check`, `picture` and content `key`), the head's `review`
  as it now stands, or the CI jobs `waiting` for a runner.

The snapshot also carries the work's `review`, its `verdicts` and its `waiting` jobs.

A look reaches pages, in a snapshot or an event, only once every picture it names is held: CI
sends a check's end before the pictures the host lacks, so until then a page could only show
them broken. The blob upload that completes a look sends it as a `finished` event of its check.

**The repository page** leads with its name and, beside it, where its default branch stands (the
branch the app's installation names, `main` in the snapshot; without the app it lists with the
other works), and has three tabs, named by the page's hash. No page waits for GitHub to learn the
default branch: the schedule lists the app's installations and their repositories every ten
minutes (`GET /app/installations`, then each installation's `GET /installation/repositories`,
every installation at once, a suspended one listing nothing) and stores each repository's
default branch in `repositories`, dropping one GitHub no longer lists, so a repository the app
was removed from loses it within ten minutes; a listing GitHub fails changes nothing, and pages
take a row older than thirty minutes as not installed, so a refresh that keeps failing fails
closed. Showcase media read the same rows. The page
holds its listing inline (a `<script type="application/json" id="data">` block, `<`, `>` and `&`
escaped), so it draws before its live connection opens.

The page sits in the shell with no sidebar: the repository's name and where its default branch
stands, then five sections stacked in its one scrolling region, which keys 1 to 5 and the
palette jump to (a sixth, admin, comes later).

- **1 Open work**: every open work but the default branch's, by what it asks of a person: waits
  for a look, failing (failed, stopped, or a merge conflict), running, passed (or no run yet);
  closed works are left out. Newest
  activity first in each group (when the work last changed: `works.active`, set by every write
  that bumps its `seq`), at most 200. A row shows its branch, its pull request's number and
  title when a run named one, where it stands, and what waits on it: pictures of its head
  without a verdict, open notes, and a weakening to accept. Where it stands is where the stored
  review of its head says (`Listed::worded`), the same review the work page shows, so the home
  page, the repository page and the work page never disagree: no CI run of a new head yet reads
  "waits for CI" and a leg still running "running" (both `Standing::Running`), a weakening that
  waits for an accept waits for a person, a note asking for change reads "needs change"
  (`Standing::Failed`), and a head that conflicts with its base (`State::Conflict`) reads "merge
  conflict with `<base>`" (`events::Standing::Conflict`, the base in `conflict`), since no CI
  proves it until a push. A work whose newest run is a local run (unproven, with who ran it),
  which never moves the review, or one with no review yet, stands where its newest run does. The
  listing and its live updates change when the review does. A pull request closed or merged
  (the `pull_request` webhook's `closed`), or a
  branch GitHub deleted, is `work.closed`, sent to its pages as the work event `closed` and
  undone when the pull request opens again or a run of the branch opens.
- **2 How a run spends its time**, **3 Health** and **4 Checks** read
  `GET /api/v2/health/<owner>/<repo>`, `fearlezz_proof::health::Health` over the repository's
  newest 50 CI runs that ended with their proof, any branch: each check's runs, failures,
  typical (median), longest and newest time, a pass reused from an earlier run not counted, and
  each test that passed only when run again, with how often and when last. It names each check
  that passed in one run and failed in another on the same inputs and platform (`flips`: on how
  many inputs, and when and on which work's page it last failed). A reused pass, a scheduled
  check, and a failure before the check could say anything (`no_answer`, such as without its
  secret) do not count; a proof of 0.10.0 or older does not say the last two. It also carries every
  run (`history`: when, how long, its branch and work page, passed or the checks that failed, how
  many it reused), each check's `trail` (passed, failed, reused or absent in each run, newest
  first), the tests that failed most (`failing`), how many checks reuse spared and the seconds
  they took before (`reused`, `saved`), and `time` (`Spend`): one `Lane` per CI job (its leg, or
  its job id; the gate of a split proof last) with when it opens and ends and when each check
  starts and how long it runs, every time a median over the workflow attempts of those runs, in
  seconds from the attempt's first opening (a run's `source` names its attempt and job, and
  `checks.started` when the host heard each check start). A gate is read only for this, by the
  workflow runs of those runs; an attempt missing a leg its plan made (a rerun of only the failed
  legs, or one the window cut) is left out. What happens before a job opens its run (its queue
  and setup) the host never hears of. Section 2 draws the lanes on one scale and names the job
  that sets the pace; section 3 how often a run passed, the checks and tests that are flaky, the check that fails
  most and every run's failed checks; section 4 each check's time trend over the runs, the quick
  steady ones folded.
- **5 Releases**: the host keeps no releases yet, so it says so.

Each row leads to the work's page; the work page's repository name leads back. Who sees it is
the work page's rule. Its live connection (`/live/<owner>/<repo>`, held by the repository's own
Durable Object) sends `events::Listing`: first `{"kind": "snapshot", "repository", "main",
"works": [...]}`, then `{"kind": "work", ...}` with one work as it now stands each time that
work changes; the page keeps the newest of each work by its `seq`. This replaces the old local
overview page; `fearlezz --all` prints text.

**The home page** is the same app for anyone. Signed out it is the landing page, on the drawing:
one sheet in the middle of the window becomes each step of one agent's change as the page
scrolls (the board of agents; S asks one and it answers under its row; its proof; its pictures;
it needs you; signed off and merged; then the sign in), under one big headline at a time that
stays put (`ee/app/src/scene.ts`). Every motion is tied to the scroll position, done in the first
80% of its step, and the page snaps onto a step near it; J and K, or the arrows, jump between
steps. Without motion each step shows whole. Below the story only how to start (the setup line
in a field, with a button that copies it). Its foot says how the host's own newest proof stands,
from `GET /api/v2/landing`: `{"repository", "files", "health"}` for the repository
`SHOWCASE_REPOSITORY` names, with its `health::Health` when anyone may read it (else `null`),
cached five minutes; the page no longer shows the showcase pictures `files` points at. Owners'
avatars on every page load from `https://avatars.githubusercontent.com`, which the pages'
`img-src` allows. It asks `GET /api/v2/home` (the session's person,
`401` without one, then it shows the landing page) for `events::Home`: what waits for this
person (`asks`, the longest waiting first), each an open pull request whose newest head asks
something their role lets them do (`Review::asks`): merge it (proven, looked at, and GitHub says
it merges), look at its pictures, accept a weaker proof (an admin, and only when nothing else
failed), a review stuck past the sweep, or a conflict with its base. What CI or an agent has to
do first (a failed proof, an open note, a run still going) asks nobody. Beside them the open
works those asks are of, their own open works (pull requests the `pull_request` webhook names them
the author of, `works.author`, and works whose newest run is their local run), and the
repositories they may see, each with its default branch's work and how many open works wait or
fail (a merge conflict counts as failing). Repositories are those the host holds works of
(newest activity first, at most 200) that
the person reads, at most 24, by what GitHub last said with their own token, kept per person in
`readable` and written whenever any page asks GitHub whether they read a repository. A
repository is shown only on a word as fresh as every page takes (five minutes), so each load
asks again about those they read whose word is older; finding new ones is spread out: each load
asks about six more at most, those with no word first (newest activity first), then the oldest
of those they did not read once their word is an hour old. A repository GitHub refuses their
token on for good is one they do not read; a rate limit or a GitHub failure is no word: `unsure` counts the repositories they read before, or that ask something, that GitHub
did not answer about, and `finding` says that repositories are still to be asked about for them
(never how many, since those are everyone's), so the page says so instead of showing nothing
waiting. Their role is asked only where something waits. Those are the only questions a load
asks GitHub, all at once, and none while every word is fresh: each repository's default branch
is what the schedule stored, and the repositories are found among the 2000 most recently active
works. `/` holds the home inline (or that nobody is signed in), so it draws without asking
`GET /api/v2/home` again; while a word is older than five minutes, that page waits for those
access questions as the API did. The overview reads it again every 20 seconds while it is shown
and when a person comes back to it; it and `/repositories` read it every 3 seconds while their
repositories are still being found.

`/` is that overview for a signed in person (`ee/app/src/NeedsPage.tsx`), where every page's Esc
leads: one column per kind of ask, each card leading to where the person does it, with its pull
request on GitHub one click away. With nothing to do it says so, and what CI proves meanwhile; a host or GitHub that cannot say
is never shown as nothing waiting. The band of the overview, a repository's page, a work's page
and the settings names how many asks wait. Signed out, `/` is
the landing; the list of works and repositories is at `/repositories`.

**Pictures.** A work's page opens with its first changed picture, large, before beside after: the
first one a part of what was asked names, when the snapshot says what was asked, else the first
that changed on its own, else one of the biggest shared change. Under it stand the others that
changed on their own and one row per change many pictures share. When none changed, one line says
so. The page shows every look of the run it shows as it arrives, so a person can
start looking before the run ends: counts that filter, grouping by check or by the parts of a
picture's name (screen, viewport, theme), changed pictures first, then new and gone, then
timing, and the same ones folded. The picture on the stage compares its before and after in
five ways (side by side, slider, see through, only changes, switch) with outlines of where they
differ; films play on one clock, the comparison's timeline aligned at their marks (a film with no
footage in a stretch holds its frame, under a veil when the stretch is long enough to see), with a lane per film and a jump to each change. A text shows as
its diff, line by line with the words that differ marked, read from the files origin. Flaky
pictures show, marked. `j` and `k` step between pictures, `1` to `5` pick the way to compare.
After the last looks right the review goes back to the work, once its stamp was seen and the host
took every answer; a refusal, or anything a person does meanwhile, keeps it open.

**Comparing with any run.** Above a picture with earlier runs, a strip of runs: the base, each
earlier run that showed the picture (CI and local runs; runs whose content key is the same are
one dot, and those that showed what now shows, or a picture now's run found the same, fold
into now), and now. A long history folds:
the base, your look, the run just before now (not on a phone), now and the dot picked stay, and
each stretch of two or more runs between them is one chip ("+5") that opens them. A dot compares what
that run showed (left) with now (right), in every way to compare, with notes on now's side
only. The run of the newest looks right on other content is "your look": its dot, its line to
now, the left side's name and the outlines are in the Look again colour, a picture to look at
again opens on it, and the Look again line offers "compare with that look". Other pictures open
on the base, which shows CI's comparison as it is. An earlier run's picture comes under that
run's own grant, and the page compares it with now itself: a worker (`ee/app/src/compare.worker.ts`)
runs `ee/compare`, the CLI's comparison (`crates/fearlezz-compare`) built to wasm with plain
exports, on a still decoded by `createImageBitmap` to a canvas's RGBA (alpha dropped, as
ffmpeg's `rgb24` does) and on a WebM film demuxed by `ee/app/src/demux.ts` (frame times as
the CLI reads them from ffprobe) and decoded by WebCodecs to I420 planes, which equal ffmpeg's
`yuv420p`. A film is decoded once: the wasm side keeps the frames that start its states for the
comparison's second read. Answers are kept per pair of files by their SHA-256. The page's
build builds the wasm first (`ee/app/vite.config.ts`, with cargo and the
`wasm32-unknown-unknown` target). A worker keeps at most 384 MiB of a film's frames for the
second read, scaled to the size they are compared at; a film busier than that says it changes
too often to compare here. A trap starts a new wasm instance, and a newer ask takes the place of
one that has not started.

The page gets a run's files with `GET /api/v2/runs/<run>/grant`, which answers
`{"files": "<files origin>/<grant>/", "expires"}` to someone who may see the work (the page's
rule: `401` without a session for a private repository, `404` otherwise), or with
`?share=<token>` to a share link of the run's work (`404` for any other run, or a link that does
not hold), and is asked again before it ends.

The room takes a socket before it reads the snapshot, so nothing written between the two is
missed; the page drops events its snapshot already holds by `seq`. A dropped connection opens
again with a fresh snapshot. Asked without upgrading, `/live/...` answers the snapshot as JSON.
A live connection without access gets `401`, an unknown work `404`, and a work that is gone
closes with `1008`, as does a share link's page when the link is revoked and a page whose
viewer lost access (Who sees a page).

**Types.** The page's TypeScript types (`ee/app/src/proof.ts`) are generated from
`fearlezz-proof` with ts-rs; a test of `tests/ee` fails when they drift, and
`FEARLEZZ_WRITE_TYPES=1 cargo test --manifest-path ee/Cargo.toml --test types` writes them.

### Review

The host is where review happens. Its one model is `crates/fearlezz-proof/src/review.rs`: the
review of a work's head is derived from the head's CI runs (the newest run of each leg: a leg is
the job with the display name GitHub gives it, `proof (macos-latest)`, so every leg of a matrix
counts, and a run again, whole or of failed jobs only, replaces just the legs it ran; until the
`workflow_job` webhook names a run's job, the run is a leg of its own, so its pictures never drop
out; a run that ended without done replaces nothing, so the leg's older run keeps its failure
and pictures in review, and a leg with no run that said done keeps the review from approving; so does a leg a split proof's plan made that opened no run before the `workflow_run` webhook said every attempt that planned it completed, while until then the review waits for it; the newest attempt of each workflow run plans its legs, since running every job again plans anew and may reuse a leg's pass from the base commit, and a leg's run or the gate's names a plan, the gate's also when it is empty, so a run again that reuses every pass proves the head with its gate alone; the gate's run, told apart by its `gate`, failing beside a leg without its proof leaves that leg named instead of failing the head), the work's verdicts and the head's accept, and stored in `works.review` only to tell when it changed.
Every write that can move it (a run opening, a look arriving, done, a cancel, a verdict, an
accept, a push to the pull request) derives it again in the work's room, after the writes
before it; when it changed, open pages get it live. What GitHub should show of it, the check
run and the comment, is stored in the same commit as a desired state with its hash, in the
`outbox` table (`ee/host/src/outbox.rs`): a record is owed while its desired hash differs from
the hash GitHub last confirmed. The room's alarm, which never runs twice at once, sends what is
owed right after, so runs that open at once still make one comment and one check run, GitHub
ends with the newest review, and a GitHub that hangs or fails never fails or holds a write.
Before it creates a record it looks for one it made already (a check run by its `external_id`,
the work, head and generation; the comment by its marker), so a write whose answer was lost
never makes a second. A write GitHub did not answer, failed or limited stays owed until GitHub
confirms one: the alarm tries it again after 5 seconds, doubling each time up to an hour, or
after GitHub's `Retry-After` or rate limit reset. One GitHub refuses for good (the app no
longer installed, or GitHub answering `400`, `404` when it creates, `410` or `422`) is
`blocked` with its reason, until the review asks for another body. The outbox also holds the
merge a person asked for: owed until GitHub says it merged, and one GitHub refuses is blocked
with its reason in plain words, until a person asks again (the app gaining access never sends an
old one). A merge whose review no longer passes when it is due is withdrawn, never sent.

**Merging.** A head that is proven, looked at and, as GitHub says, merges shows a Merge button on
its work's page to who may write (`Review::merging`: ready, asked, merged, or refused with why). Pressing
it owes GitHub a squash merge of exactly that head, so the branch's own rules on GitHub have the
last word: a missing check or approval comes back as the reason. While it is asked nobody is
asked to merge it, and a refusal shows on the page and on the overview's card. It needs the app's
**Contents** write; without it the page says which permissions the app lacks, and the pull
request on GitHub stays one click away. A merge never lands long after it was asked: one GitHub
cannot take within a few minutes is given up, and one the app may not make is not sent when it
gets the permission. Its person is asked again.

- **Verdicts are per picture**, on a CI run only, by a signed in person with write access.
  A picture to look at is changed, new, gone, timing or unreadable, and not flaky. A verdict is
  kept by check, picture and the picture's own file: its SHA-256 (`gone:<before>` for a gone
  one). It holds for a later picture with the same file, or one its run found the same: before a
  CI run says a check finished, its CLI fetches each picture a person said something about
  (`approved`, then `blobs`) and compares it with its own by the one comparison of
  `fearlezz-compare` (render noise and fewer than 30 changed pixels in a still are the same; a
  film whose timing alone changed is not, timed from both films' marks), and sends what it found as `since`. So a picture
  that looks as it did keeps its verdict across runs, pushes and rerecordings; the page says
  "carried over".
  A verdict only says a picture looks right: what should change is a note.
  The page says it of several pictures of a screen at once (each its own verdict): a film's
  looks right reaches the still of its viewport and theme, and a person can reach the
  screen's viewport, theme or every variant, or any of its variants picked one by one on its board.
  Saying a picture looks right resolves its open notes in the same write, by the same
  person (the `verdict` event carries them as `resolved`).
- **A picture needs change while an open note is on it**; that is derived, never stored.
  Making a note takes back the looks right on its picture in the same write, so resolving its
  last note brings it back to not looked at yet. Each picture of
  the review says where it stands (`standing`: `waits`, `needs_change` or `looks_right`).
- **A picture that changed since a person looked says so** (`changed_since`): the newest
  looks right verdict on its earlier content, when none is on what it shows now, and its open
  notes made on a run that showed other content (the host reads the runs open notes were made
  on to know). The verdict and the notes stay as they were: a person says looks right again,
  or resolves the notes. The page marks it Look again (a film as well as a still), opens on the
  first such picture (else the first that waits for a look), and moves on to it after a verdict.
- **One press is one picture.** Looks right moves on at once, so ten presses are ten pictures:
  a held key counts once, and a picture not on the screen yet gets no verdict (the page says the
  press came too early). Undo takes back all the last press said, however many pictures it reached.
- **Notes** say what should change, on a CI run or a local one (so feedback reaches the agent
  before a pull request exists): a region of a picture's before, its after or both (in
  fractions of the picture), at a moment of a film, with the person's words. A note is kept by
  check and picture, so an open note shows on every later run of the work until a person with
  write access resolves it, or until the head no longer asks anyone to look at its picture
  (renamed, removed or unchanged): then it lapses, holding neither the review nor the agent,
  since nothing shows it. A note made again from another (on another variant of the screen)
  keeps a `link` to the first of its group, so editing one offers to edit every open note of
  the group in the same write (the `edited` event carries them), and the page's Resolve
  resolves every open note of the group in the same write (the `resolved` event carries them).
- **The page shows what a person says at once**: a verdict, its undo, a note, an edit or a
  resolve shows as the event the host will send (`ee/app/src/hopes.ts`), until the host's own
  event comes; a refusal takes it back and says why. The events and refusals of one press on many
  pictures are gathered for a moment and drawn once, and a hope the host confirms draws nothing
  new, so a press on a large change does not redraw the page once per picture. The Worker runs
  beside D1 (`placement` in `wrangler.toml`) and rooms are made there, since one write queries D1
  some twenty times in turn.
- **An accept is per head**, by an admin of the repository, of exactly what a finished CI run
  of it weakens, which failed its proof job. The host keeps it and runs that failed job again
  as the app: it lists the jobs of the run's workflow run attempt (`GET /repos/{owner}/{repo}/
  actions/runs/{run_id}/attempts/{attempt}/jobs`) and re-runs the run's own job when it failed
  (`POST /repos/{owner}/{repo}/actions/jobs/{job_id}/rerun`): the job its runner took, see
  below. The job asks for
  the accept before it judges its weakenings (Protocol above) and passes, so the required job
  stays the one gate and the host's review honours only its own accept, never one a proof names.

| Call | Does |
| --- | --- |
| `POST /api/v2/runs/<run>/verdicts` | Body `{"check", "picture"}`: it looks right. `201 {"verdict"}`. `403` without write access; `409` for a local run, a picture with nothing to look at, or one whose files are not all in yet. |
| `DELETE /api/v2/runs/<run>/verdicts` | Body `{"check", "picture"}`: take back the verdict on that picture's content, which waits for a look again. `200 {}`, also when it had none. `403` without write access; `409` as for a verdict. |
| `POST /api/v2/runs/<run>/notes` | On a CI or a local run. Body `{"check", "picture", "side": "before" \| "after" \| "both", "region": {"x", "y", "w", "h"}, "time"?, "words", "link"?, "also"?}` (`link`: the note it was made again from; `also`: the other pictures of the check that show the same change, which the one note is on too, and a looks right on any of them resolves). `201 {"note"}`. `400` for empty words (at most 2000 characters), a region outside the picture, a side the picture lacks, or a time on a still; `403` without write access; `409` for a picture (or one in `also`) the run does not have. |
| `PATCH /api/v2/notes/<id>` | Body `{"words", "linked"?}`: new words for that open note, or with `linked` for every open note of its group. `200 {"notes"}`. `400` for empty words; `403` without write access; `409` for a resolved note. |
| `POST /api/v2/notes/<id>/resolve` | Body `{"linked"?}`: that note, or with `linked` every open note of its group too. `200 {"note", "notes"}` (every note resolved). `403` without write access. |
| `POST /api/v2/runs/<run>/merge` | Body `{}`. A person merges the pull request at the head this CI run proved. `202` once GitHub is owed the merge, also when it already was; the review says how it went. `403` without write access, `409` saying why when the head moved, the pull request is closed or it is not ready. |
| `POST /api/v2/runs/<run>/accept` | Body `{}`. `201 {"accept"}`, once GitHub runs the failed proof job again. `403` unless admin, `409` unless the run is done with weakenings; `502` when the accept is kept but GitHub did not run the job again (run it again on GitHub). |
| `GET /api/v2/home` | What the home page shows the session's person (`events::Home`); `401` without a session. |
| `GET /api/v2/health/<owner>/<repo>` | The repository's proof health (`health::Health`) for whoever may read it. |
| `GET /api/v2/landing` | `{"repository", "files", "health"}`: what the landing page shows of `SHOWCASE_REPOSITORY`, `health` `null` unless anyone may read it. No sign in. |
| `GET /api/v2/viewer/<owner>/<repo>` | `{"login", "role": "admin" \| "write" \| "read"}`, or `{"login": null}` signed out. |
| `GET /api/v2/admin/<owner>/<repo>` | The repository page's admin section: `{"role", "stuck", "weaker", "owed", "roles", "swept"}`. `stuck`: each of the 100 most active open works whose review is stuck past its grace, with its `review::Stuck`; `weaker`: each work whose head waits for an admin's accept, with its run and weakenings; `owed`: what GitHub is owed (`check_runs`, `comments`, `merges`, `tried_at`, `error`, `next_at`, and `blocked`, each refused record with its reason); `roles`: who has which role on GitHub (`read_at`, `admin`, `write`, `read`), read from GitHub's collaborators at most every 5 minutes, `null` for a reader or when GitHub could not be asked; `swept`: when the sweep last looked and at how many open works. `401` without a session. |
| `POST /api/v2/check` | Check again. Body `{"repository", "branch"?}`: the work's room observes GitHub at once, as the sweep does every 10 minutes (the pull request, the proof workflow's runs and jobs, a run whose job ended closed), and the review is derived again. `200 {"checked": true, "review"}` once it observed, `202 {"checked": false}` when that takes over 20 seconds (the page hears it live); without a branch the 100 most active open works of the repository are asked, `202 {"asked"}`. Asking again changes nothing GitHub did not change. `403` without write access. |
| `POST /api/v2/owed/send` | Body `{"repository"}`: every record GitHub is owed for the repository is due now, and each work's room sends it. `202 {"works"}`. `403` without write access. |
| `GET /api/v2/settings` | The session's person's own settings: `{"login", "session": {"ends"}, "clis": [{"id", "used", "ends", "signed_in", "client"}], "shares": [{"id", "hidden", "repository", "branch", "pull", "title", "path", "made_at", "opened", "opened_at"}]}`. A CLI says when it signed in and which Fearlezz its `User-Agent` named (`null` for one older than those columns). A share of a repository the person can no longer read is `"hidden": true` and names nothing of it, so they can still revoke it. Sign ins and shares are the person's by their GitHub user id, never their login, so someone who takes a login another person gave up sees nothing of theirs; rows from before ids were kept learned them from a sign in of the same login (`0021_people_by_id.sql`), and one nothing knew the id of is nobody's. `401` without a session. |
| `POST /api/v2/settings/sign-out` | Body `{"cli": <id>}` ends that CLI sign in, `{"others": true}` every other browser session and every CLI sign in; only the person's own, by their GitHub user id. `200 {"ended"}`; `404` for a CLI sign in that is not theirs or is gone. |

Every write takes only a browser session: a request with an `Authorization` header is `403`
(a CI token or any bearer never gives a verdict), one whose `Origin` is not the app origin is
`403`, one whose body is not `application/json` is `415`, and one without a session is `401`.
A run the person may not see is `404`. Write and admin access come from GitHub's collaborator
permission, cached 5 minutes per login and repository.

**The check run** `Fearlezz review`, written as the app on the pull request's head:

| Review | Check run | Title |
| --- | --- | --- |
| no CI run of the head yet | `queued` | Waiting for CI to prove `<head>` |
| no CI run and no workflow attempt of the head, and GitHub says its pull request conflicts with its base | completed, `failure` | Merge conflict with `<base>` at `<head>`: rebase on `<base>` or merge it in |
| a CI run is running | `in_progress` | CI is proving `<head>` |
| the proof failed | completed, `failure` | The proof of `<head>` failed (and, when it weakens what no admin accepted, that it waits for an admin's accept) |
| an open note says a picture needs change | completed, `failure` | "1 picture needs change at `<head>`" |
| a job whose every run ended without done (a run again that ends so replaces nothing) | completed, `cancelled` | A CI job of `<head>` ended without its proof: run it again |
| a planned leg that opened no run before its attempt completed | completed, `cancelled` | leg `<leg>` of `<head>` never reached the host: re-run job "`<job>`" (or "re-run its job" while no one job of the attempt names the leg) |
| no run of the head reached the host before a run of the repository's proof workflow ended | completed, `cancelled` | The proof workflow of `<head>` ended without reaching the host: re-run it |
| a picture waits for a look | completed, `action_required` | for example "2 pictures wait for a look" |
| everything looks right | completed, `success` | Everything looks right |

Waiting is `action_required`, not `neutral`: it completes the check run, so a required check
blocks the merge, and GitHub shows it as asking for something; `neutral` would let a required
check pass. Its details link is the work's page. The summary lists the pictures that need
change by their open notes with their words, the ones that wait, the ones that look right and
by whom, and the weakenings with their accept. Make `Fearlezz review`
a required check in the branch's protection to hold merges to review. A check run that is
completed and goes back to running is created anew; otherwise it is edited, and an unchanged
one is not sent again.

**The comment.** One comment on the pull request, created on its first hosted run (or by a
merge conflict, which no run follows) and edited afterwards: where review stands and a link to the page. A closed pull request's comment is
left as it was, but its head's check run is still finished, so one merged while CI proves it
(a release pull request) is never left `in_progress`.

**Webhooks** (`POST /api/github/webhook`), each checked against `X-Hub-Signature-256` with the
webhook secret before anything in it is read (`401` when the signature does not hold). A
webhook is only a hint: it makes the work it names due now, and the work's room asks GitHub
where it stands (`ee/host/src/reconcile.rs`). Each room also observes its work on its own
cadence, half a minute after it moved doubling to ten minutes while its review waits on CI,
hourly while its pull request is open, daily otherwise, so a delivery lost or late changes
only how soon the host knows. A closed work (its pull request closed or its branch gone) is
observed daily for a week after it closed, then, once it owes GitHub nothing (its check run
and comment confirmed, or refused for good), only when a webhook names it again. The rooms' alarms observe; a cron
trigger every 10 minutes only wakes a room whose observing is overdue. Each GET an observing
makes asks with the ETag of GitHub's last answer to it (`If-None-Match`, kept in the isolate's
memory), so an unchanged pull request, run list, attempt or job list is a `304` that costs no
rate limit.

Check again (`POST /api/v2/check`) is the same observing at once: it hints the work, as a
webhook does, and waits until the room has observed a hint at least that new (`works.observed`
and `works.observed_hinted`, counted, not timed, since isolates' clocks differ). An observing
also closes a run whose job GitHub already said completed while the run still says running, so
a run whose done never came settles instead of waiting on a job that will not move again. A
review is stuck when it has not settled though GitHub says every attempt of the head's proof
workflows ended, or when it says cancelled while every job of the newest attempts passed
(`review::Stuck`, derived with the review and so sent live). A stuck work is observed as one
waiting on CI, so the sweep looks again within 10 minutes. The work page and the admin section
show it only past a grace of 2 minutes; it asks a person by hand, in the inbox of who works on
it (see Asks from works), only once the sweep failed to settle it (`Stuck::past_sweep`). An observing that could
not read GitHub does not count as one for Check again.

- `installation` and `installation_repositories`, of any action: the repositories the app is
  installed on and their default branches are listed again at once, so an install or a
  removal shows without waiting for the schedule. When created, unsuspended, with new
  permissions accepted, or with repositories added, what GitHub refused over the app's access
  (no installation or token, or a `403` or `404` without a wait) on the repositories it names
  is also owed again, and their works are due now; a write refused for its body (a `422`)
  stays refused. A removal or suspension needs nothing
  more: GitHub refuses the next token, and the write is blocked with its reason.

- `pull_request` opened, synchronize or reopened: names its branch's work, made if new, and
  its room reads the pull request's head, so the check run says it waits for CI. Only in a repository a CI proof reached before:
  the app may be installed on every repository of an owner, and one that does not prove with
  Fearlezz gets no check run waiting forever (its first proof makes the work itself). A pull
  request from a fork is passed over: its CI gets no OIDC token, so no hosted run comes. Closed: the comment is no longer edited, and
  no check run is created; the head's own check run is still finished.
- A pull request that conflicts with its base runs no `pull_request` workflow (GitHub cannot
  build its merge commit), so no CI run of its head would ever end the wait. Each time its
  room observes it, the host reads `mergeable` with the pull request: when GitHub names the
  work's head and `mergeable` is false while no CI run or workflow attempt of that head came,
  the review says the conflict (`conflict` with its base) on the check run, the comment, the
  work's page and its row on the repository page, where it counts as failing, as it does on
  the home page. A push that resolves the conflict waits for its CI as before.
- A local run has no job: one that said nothing for an hour (no start, end, blob upload or
  done) is closed as cancelled when its room next observes the work, which its opening makes
  due an hour on. A blob counts for each open run of its writer that names it, as its bytes
  start and once stored.
- `delete` of a branch, `closed` of a pull request: each makes its work due now. A work with a
  pull request closes once GitHub says it is closed (GitHub closes one whose branch is
  deleted); a work without one (a spike) closes once GitHub (`git/matching-refs`, as the app)
  says its branch is gone. A run of the branch opens it again. Without the Contents or Pull
  requests permission GitHub says nothing and nothing closes.
- `workflow_job`: a queued or waiting job whose name is the `GITHUB_JOB` of an earlier run of
  the repository, alone or with a matrix's values after it (`proof (macos-latest)`), shows on
  its branch's page as waiting for a runner. A completed one cancels its own run if that never
  said done: the run of its workflow run, attempt and runner (`run_id`, `run_attempt`,
  `runner_name`), so a matrix leg ending leaves its siblings running. A job is a run's own by
  workflow run, attempt and runner alone, whatever its workflow names it (`name: Proof`); only
  when one runner took several jobs of the attempt (a self hosted one) does the name choose,
  the one that is the run's `GITHUB_JOB` alone or with a matrix's values, and when that leaves
  it unclear no job is the run's.
  Once a runner took a job (in progress or completed), its name is the leg of that same run, and
  the review is derived again.
- `workflow_run` (requested, in progress or completed) of the repository's own commits (a fork's
  is dropped, as its pull requests are): the attempt (`id`, `run_attempt`,
  `head_sha`, its workflow file `path`, its `status`, and when the host `heard` it) is kept in
  `attempts` when it is of a proof workflow (a file a CI run of the repository named as its
  `workflow`, or the workflow run of a run that reached the host), and the review of its
  branch's work is derived again. The status is the run's own, except that an attempt waiting
  for a person to approve it, which GitHub says is `completed` as `action_required`, is kept as
  `action_required`: it has not ended. An attempt has also ended once a newer attempt of its
  workflow run is known, since GitHub runs a workflow again only once its attempt ended, and
  approving one runs the next attempt. GitHub does not resend a delivery the host missed, so
  each observing lists the workflow runs of the branch again, and asks GitHub by itself about
  an attempt of the work's head it no longer lists; an attempt GitHub no longer knows is
  completed, and a completed one is never moved back. Nothing of
  the head is lost while an attempt of it is not completed: a cancelled attempt beside a queued
  one waits for that one. Once every attempt completed, each leg without its proof is named
  with its cause in the review's `missing`, one list: a leg whose every run ended without done,
  a leg the plan made that opened no run (its job could not reach the host, or was cancelled
  before it started), or, with no run of the head at all, the proof workflow (every job got a
  `503` on opening, or the workflow failed to start). Each names its job when the attempt has
  one whose name has the leg as a word (`leg macos`, `leg (macos, macos-latest)`), else is the leg alone,
  so the leg `proof` of a project without platforms is its `leg proof` job and not the gate `proof`,
  matched in one place from the jobs `workflow_job` kept. The host runs nothing again: the
  check run's title and summary say what a person or an agent re-runs. A workflow that is no
  proof workflow never ends the wait, and a repository's very first proof has no such file
  yet, so it waits as before.

**Deploying review.** In the GitHub App's settings, add the permissions and events above, set
the webhook URL and a webhook secret. Put the secret in 1Password as `WEBHOOK_SECRET` (declared
in `secretspec.toml`), then run the devenv tasks `host-push-secrets` and `host-deploy`, which
take wrangler's Cloudflare API token from the `deploy` profile of `secretspec.toml` (never
pushed into the Worker); the
deploy applies the D1 migrations from `0004_hosted_review.sql` (the whole schema of protocol 2
and review, over the deployed `0001` to `0003`) on, `0009_ended_attempts.sql` among them, which
keeps the attempts of proof workflows the **Workflow run** event names, and
`0014_merge_conflicts.sql`, which keeps when a head arrived and whether it merges, and
`0022_asks.sql`, which keeps where each person's sessions work and what each work asked of
each space. The deploy also applies the
watchdog schedule (`[triggers]` in `wrangler.toml`), and `0017_outbox_and_due.sql`, which moves
the records the app wrote into the outbox and makes every work due once. After that, every push to `main` whose proof passes
deploys itself (`.github/workflows/deploy-host.yml`, the same `host-deploy`, in the GitHub
environment `production`, whose secret `OP_DEPLOY_TOKEN` is a 1Password service account that
reads the Seamlezz Production vault); the Worker's secrets stay a manual `host-push-secrets`.
Existing installations
must approve the new permissions (Actions write among them) before the host can write their
check runs or run a proof job again. For
`fearlezz setup login`, also tick **Enable Device Flow** in the app's settings.

### Share links

A person with write access makes a link that shows anyone the work's live page, view only,
until someone with write access revokes it. A link names the work (its branch, and so its pull
request once it has one), not a run, so it follows new runs.

- **The token** is 128 random bits in the link's URL, `<APP_ORIGIN>/-/share/<token>`. The host
  keeps only its HMAC with `SIGNING_KEY` (`shares`: id, hash, work, who made it, when), like the
  CLI's token, so the table alone opens nothing. The list therefore shows who made each link
  and when, never the link again: it is shown once, when made. Revoking deletes the row and
  closes the pages open on the link (`1008`, "This link was revoked."). An unknown or revoked
  token gets a bare `404` that names no repository.
- **Only that work.** The link skips the repository's access check for its work's page, live
  connection and run grants alone. Everything else still needs what it needed before.
- **It only views.** Through a link the page says once "You can look, not review", with a sign in
  to review that leads to the work's own page, and offers no verdict, note, resolve, accept or
  share; it never asks the host who looks, so a signed in writer sees the same. Every write still takes a
  browser session (Review above), so the link gives none; as a bearer it is refused like any
  other.
- **The files** come from the files origin under the same one hour grant of one run as any
  other view, asked afresh by each page; the token never reaches the files origin. The page
  answers `Referrer-Policy: no-referrer` and `X-Robots-Tag: noindex, nofollow`.
- **The Share control** shows beside the work's name for a signed in person with write access
  (S opens it): it makes a link and shows it to copy, and lists the work's live links, each with
  Revoke. The host counts how often each link was opened and when last, and a person's settings
  page lists the links they made with those counts, to revoke; it cannot copy one again.

Making and revoking take what a verdict takes (a session, `Origin` = `APP_ORIGIN`, a JSON body,
no `Authorization` header); listing takes the session. Each needs write access to the
repository (GitHub's collaborator permission, cached 5 minutes like every role): `403` without
it, `404` for a work or private repository the person may not see, `401` without a session.

| Call | Does |
| --- | --- |
| `POST /api/v2/shares` | Body `{"repository": "owner/name", "branch"}`. `201 {"url", "share": {"id", "made_by", "made_at"}}`. |
| `GET /api/v2/shares?repository=<owner/name>&branch=<branch>` | `200 {"shares": [{"id", "made_by", "made_at"}]}`, newest first. |
| `POST /api/v2/shares/<id>/revoke` | Body `{}`. `200 {"revoked": "<id>"}`; `404` for a link that is gone. The person who made a link may always revoke it, also once they lost the repository; anyone else needs write access. |

### The CLI

The agent reads what people said through Fearlezz, never through the page. `fearlezz setup
login` runs GitHub's device flow through the host (which holds the app's client id) and ends in
a host token (`fzh_…`) that the CLI keeps in the user's config folder, readable by the user
alone. The token speaks for the person who entered the code and is the host's own: it lives 30
days from its last use, until `fearlezz setup logout` ends it, and is kept on the host only as
its HMAC with `SIGNING_KEY` (`cli_tokens`). The host keeps the person's GitHub user token and its
refresh token beside it and renews the user token when it is about to expire, so the person
signs in once. It reads, and streams its person's local runs (Protocol above); a verdict, note,
resolve or accept refuses any `Authorization` header.

| Call | Does |
| --- | --- |
| `POST /api/v2/login/device` | `{"device_code", "user_code", "verification_uri", "expires_in", "interval"}`. `502` when GitHub refuses (the app's device flow is off). |
| `POST /api/v2/login/token` | Body `{"device_code"}`. `{"pending": true, "interval"}` until the person entered the code, then `{"token", "login"}`; `400` when the flow ended without them. |
| `DELETE /api/v2/login` | Ends the bearer's token. `204`. |
| `GET /api/v2/work/<owner>/<repo>/<branch>` | With the token: the work, its page URL, the review of its head and its open notes with the paths of their pictures (`notes::Feedback`). `401` without a token that holds, `404` for a work or repository the person may not read. |
| `GET /api/v2/runs/<run>/files/<path>` | With the token: one picture, film or text of a run, as a download (`Content-Disposition: attachment`, a sandboxing CSP, `nosniff`); only the types the files origin serves. |

`fearlezz` shows per picture its verdict or "not looked at yet" and its open notes when the
CLI is signed in and the branch is on GitHub, waiting at most two seconds; `fearlezz --notes`
prints each open note and saves its pictures with the region drawn (ffmpeg, in the CLI) into
the user cache folder, and a noted text as it is (a note on a text is about the whole text); the stop hook holds the agent once while notes are open.

### A person's space and the board

Each person has a space of their own on the host: the agent sessions on their machines, as the
companion (`crates/fearlezz-companion`, installed once per machine with `fearlezz-companion
setup`) reports them. The companion turns an agent tool's hooks into signals
(`fearlezz_track::Signal`: which agent and session, its place `n` in the session, when, a kind of
moment, where as a GitHub repository, branch and folder name, and a parent session) and sends
them in batches. The space keeps every signal once and derives where each session stands when
asked (`Session::derive` at that moment), so a session goes quiet by time alone; nothing derived
is stored.

- **One Durable Object per person** (`SpaceRoom`, `space.rs`), with its own SQLite
  (`space/store.rs`, the space's only SQL): signals keyed by session (agent and id) and `n`,
  each batch in one transaction, and per session the time of its newest signal.
- **Named by the GitHub user id**, which never changes, not the login, which can. A browser
  session and a CLI token keep their person's id beside them (`sessions.user_id`,
  `cli_tokens.user_id`); one made before the column asks GitHub (`GET /user`) once and keeps it.
- **Private.** The worker finds the space by the id of the person the CLI token or browser session
  speaks for; nothing a request names reaches another person's space. Signals are written only
  with a CLI token (a browser session is refused), and the board is read only with a browser
  session (a token is refused); what the person says (an answer, an effort, a link, an attachment,
  full send) also only from the app's own page as JSON (`access::speaker`), so no agent's token
  ever answers or approves. Chat titles stay in this space; an organization sees nothing of it yet.
- **The board** is "what is happening now": the person's sessions, newest activity first, at
  most 200, those ended or quiet for over 7 days left out (and any session silent for 8 days).
  A session whose repository and branch the host holds a work of names that work's page, only
  when the person may read the repository (`access::can`, GitHub's word kept 5 minutes).
- **Waits.** An ask (`asked`, with the tool's question, its options and the recommended one, and
  the agent's last chat message (a stop carries the turn's last message too, the session's last
  word), all optional so an older companion's ask still opens one) or a
  request for full send opens a `fearlezz_track::Wait`, kept in the space's `waits` table. It
  closes once: by the person's answer on the host, by an answer the tool saw (`answered`, only for a question or a permission and only an
  answer that fits it; what the tool saw wins over full send), by the
  session moving on in its tool (a later started, prompted, working, asked, stopped or ended;
  only for a question or a permission; a request for full send closes when its session ends), or
  at once by full send. Each batch settles the waits of
  the sessions it touched in its own transaction, so signals may come in any order. What the agent
  tells (a report, a title, an attachment, a link) never closes a wait.
- **Full send.** A session the person marks (`full_sends`) answers its waits by itself, the rule
  kept with each answer: a permission is allowed, a question takes the recommended option (one
  without stays the person's), a merge, accept, look or full send request is approved; by hand
  stays the person's, and so does an answer GitHub refused, which full send would only send
  again, or one full send could not carry out (the wait says why). A session that ended answers
  nothing more. Approving marks the session and answers its open waits, and the works on its
  repository and branch hand out their asks again, which it answers too; refusing answers its
  request no and ends the mark.
- **Asks from works** (`ee/host/src/asks.rs`). A pull request the host proves asks too, never
  an agent for it: a look while a picture of its head waits for one, an accept while what it
  weakens waits for an admin, a merge once its proof passed, every picture looks right and
  GitHub says it merges (and, while its review still passes, while that merge is owed GitHub
  or GitHub refused it), and
  something by hand once its review stayed stuck after the sweep looked again. Nothing once its
  pull request merged or closed. Its asks go to each person with write access whose sessions
  work on its repository and branch (`places` in D1, from their signals, within the board's
  8 days), else to its pull request's author when they use the host; each ask only to who may
  answer it (an accept to an admin, the rest to write access), as GitHub lists the repository's
  collaborators to the app, kept 5 minutes. A wait from a work names it (`by` is `work`, and
  `work`: its
  repository, branch, pull request, title, the head it asks about and its page), one open wait
  of each kind per work. The work's room hands them out on its alarm, after every write that
  can move its review and on every observing, so the sweep repairs a space it could not reach;
  what each space took is kept (`asked`), so asking the same again sends nothing, a person it
  no longer asks is told so once, and a space settles the same asks twice to the same waits. A
  wait settles (`settled`) once the work no longer asks it, or asks it of another head, also
  one whose yes was taken but never carried out (GitHub never merged it); an ask the person
  already answered for that head is not asked again.
- **Answering a work's ask.** A look is given on the work's page, picture by picture (R there),
  so a yes to it in the inbox is `409` naming the page. A yes to an accept or a merge is checked
  first: the person's rights as for an accept today (admin) or write access for a merge, the
  head unchanged since the ask (a head that moved opens the wait again saying so, and nothing
  is merged), and the work still asking it (a merge also only while GitHub says it merges); then the space takes it (the first answer wins) and
  the host carries it out, the wait staying open with the answer `taken` until GitHub shows it.
  An accept is kept and runs the failed proof job again (`say::accept_as`). A merge is a squash
  merge of exactly the head the ask was about (GitHub refuses one whose head moved), its
  commit the pull request's title and number, owed through the outbox; the wait closes as
  answered once GitHub merged it, and a refusal (not mergeable, a required check missing, the
  app may not) opens it again with GitHub's reason in plain words (`refused`). A full send
  session's look gives the looks right verdicts in the person's name, its accept accepts, and
  its merge goes through the outbox and the head check as the person's would. What full send
  could not carry out opens its wait again, saying why.
- **Efforts.** `efforts`, `links` (the eight `LinkKind`s; part of is the parent, one per effort,
  never a loop, a told one never replacing the person's) and `attachments` (a session to an
  effort, seen, told or by the person, a told one never replacing the person's). An agent names
  an effort by id or title; a title the space lacks makes one. The tree rolls up where each
  effort stands from its sessions, their open waits and its parts. An effort reads only its
  sessions that said anything in the board's window (8 days), so reading it never grows with
  every session it ever had; the inbox shows the 500 oldest open waits.
- **Migrations.** The space counts the migrations it ran in `migrations`, each in the
  transaction that records it; the first is the tables made before they were counted.
- **The way back.** The companion holds one socket to the person's space
  (`/api/track/v1/companion`, opened with their CLI token and kept only while it holds), down
  which the space tells `fearlezz_track::Down`: first what holds now (the sessions marked full
  send, the answers given on the host in the last day to asks a tool put, the open status
  requests), then each answer given on the host or by full send to a question or permission,
  each full send mark or its end, and each status request. A request for a session's status
  stays open (`status_asks`) until the session reports.
- **Live.** `/live/board` hands the page's WebSocket to the person's space, which sends the
  board with the inbox, the sessions marked full send and when the person last answered an ask,
  then each session a batch changed, each wait that opened or closed, the efforts' tree when an
  effort, a link, an attachment or a wait changed, every mark when one was set or ended, and on an alarm each
  session that went quiet with no new signal (set for the next moment time alone moves a session,
  while a board is open). A board whose sign in ended is closed with `1008` at the next change.
- **Decay.** The space has one alarm, set for the earliest of the next quiet session an open
  board must be told of and the day's decay (`Store::decay`, a day after it last ran): a session
  whose last signal is past Recent (30 days) and whose efforts were all done over 30 days ago, or
  that is on none, rolls into one row of `summaries` with what it reported, which its effort's
  page still shows, and its signals go; past a year the summary keeps when and where only, past
  three it goes. A session with an open wait stays whole. In a worker built with `test-hooks`,
  `POST /__test/space/clock` moves the signed in person's space clock ahead (`{"ahead"}` in
  milliseconds), `POST /__test/space/alarm` runs its decay and alarm now, and `GET` says how long
  until its alarm.

Track protocol, version 1. The companion names itself in `User-Agent` as
`fearlezz-companion/<version>`.

| Call | Does |
| --- | --- |
| `POST /api/track/v1/signals` | With a CLI token (`Authorization: Bearer fzh_…`), body `fearlezz_track::Batch` (`{"signals": [...]}`, oldest first). `200 {"new", "known"}` (`Accepted`): every signal is kept either way, so the companion may drop them. `401` with what to do when the token does not hold; `413` for more than 500 signals or a body over 1 MiB; `400` for a body that is no batch, an `n` of 0, a time beyond a JavaScript number, a session id, repository, branch, folder name, title or effort title over 256 characters, an ask's words, an option, a report or why full send is asked for over 4096, a last message or an answer's words over 16384, or an ask with over 32 options. A refused batch keeps nothing. |
| `GET /api/track/v1/board` | With a browser session: `{"now", "sessions": [Session & {"work"?}]}`, `now` and every time in milliseconds since the epoch, `work` the path of the session's work. `401` without a session. |
| `GET /api/track/v1/inbox` | With a browser session: `Inbox`, `{"now", "groups": [{"kind", "waits": [Wait]}]}`, the open waits by kind (question, permission, merge, accept, look, by hand, full send), oldest first, each naming who asks (`from`: a session and its signal, or a work). `401` without a session. |
| `POST /api/track/v1/waits/<id>/answer` | The person's answer, as JSON from the app's page with a browser session: `{"answer": "option", "index"}`, `{"answer": "words", "words"}`, `{"answer": "yes"}` or `{"answer": "no"}`, with `"version"` (the wait's) and `"key"` (1 to 256 characters). `200` the wait as it now is; the same key again answers the same. `409 {"error", "wait"}` when it closed first (the error names who answered and where), was answered first and waits for GitHub, or changed since that version; `400` for an answer it does not take; `404` for no such wait. A yes to a request for full send marks the session. A work's ask: a yes to a look is `409` naming the work's page; a yes to an accept or a merge is `403` without the rights, `409` saying why when its head moved since the ask or it no longer asks it, and otherwise the wait with the answer `taken`, open until GitHub shows it carried out. |
| `POST /api/track/v1/full-send` | `{"session": {"agent", "id"}, "approve"}` from the app's page: marks the session full send or refuses and ends it. `200 {"full_send", "closed"}`, the mark (`FullSend`) or null, and the waits that closed. |
| `GET /api/track/v1/efforts` | With a browser session: `Tree`, `{"now", "efforts": [Row]}`, each row its effort, where it stands rolled up, its sessions (each with the agent's latest word) and its parts. |
| `GET /api/track/v1/recent?days=7` or `days=30` | With a browser session: `Recent` (`fearlezz_track::Recent`, `ee/host/src/space/recent.rs`), `{"now", "days", "from", "week", "lines"}`: each effort of the window a line from its first fact (`from`, `began` when that is in the window) to when it was done (`to`, none while open), its parts as lines under it, and its stations oldest first (`started`, `pull_opened`, `proved` the day's last pass, `needs_you` with the ask's words and `open` while it waits, `merged`, `landed`, `working` now). The space reads its window through indexes (efforts open or done in it, attached sessions heard in it, waits that opened in it, merges it saw); the works those sessions are on come from the database, only those the person may read. `400` for another window, `401` without a session. A page reads it again on a `waits` or `efforts` message of the board's live connection. |
| `POST /api/track/v1/efforts` | `{"title", "parent"?, "done"?}` from the app's page: makes an effort (`Effort`); `404` for a parent the space lacks. |
| `GET /api/track/v1/efforts/<id>` | `Detail`: the effort's row, its links either way and what happened to it, newest first; and `works`, each work its sessions (its own and its parts') are on that the host holds and the person may read (`ee/host/src/space/worked.rs`): its repository, branch and page, its pull request (number, title, URL, open), its newest run (passed, failed, running or cancelled, its checks and those that failed, when it opened and how long it took, in milliseconds), how many runs it had, and its newest run's pictures (how many stills and films, a few stills as paths under a fresh grant to the run's files, and the newest look a person gave, by whom and when). `404` for one the space lacks. |
| `POST /api/track/v1/efforts/<id>/links` | `{"link", "to"}` from the app's page: the link (`Link`). `400` to itself, `404` for an effort the space lacks, `409` for a part of that would loop. |
| `POST /api/track/v1/efforts/<id>/done` | `{"done": true}` or `{"done": false}` from the app's page: the person says the effort is done (keeping when it was first done) or opens it again; the effort as it now is (`Effort`, `finished` its time and `person`). An effort is also done when the first merge of a work its sessions are on reaches the space and it lands (`done: landed`, which an effort an agent names starts with): `finished` by `seen`, once per work, so one the person opened again stays open. `400` without `done`, `404` for an effort the space lacks. |
| `POST /api/track/v1/attachments` | `{"session": {"agent", "id"}, "effort"}` from the app's page: attaches a session as the person says (`Attachment`). |
| `GET /api/track/v1/companion` | The companion's WebSocket, with a CLI token: first `{"kind": "now", "full_send": [SessionKey], "answers": [Delivered], "status": [StatusAsk]}`, then `{"kind": "answered", "session", "n", "answer", …, "who", "rule"?}`, `{"kind": "full_send", "session", "on"}` and `{"kind": "status_asked", "session", "at"}` (`fearlezz_track::Down`; a kind a companion does not know it passes over). Closed with `1008` once the token no longer holds. `401` without a token that holds, a browser session included; `426` without upgrading. |
| `POST /api/track/v1/status` | `{"session": {"agent", "id"}}` from the app's page: `StatusAnswer`, `{"status": "delivered"}` once a working session's request is kept, told to its companion now or when it next connects (its agent reports after its current step; a stop or end without a report closes it), `{"status": "idle", "last_word"?}` for one that is not at work, `{"status": "ended", "last_word"?}`, or `{"status": "reported", "words", "at"}` when it reported since it last moved on. `404` for a session the space lacks. |
| `GET /live/board` | The board's WebSocket, with a browser session: first `{"kind": "board", "now", "sessions", "inbox", "full_send", "answered"}` (`full_send` the sessions marked full send, `answered` when the person last answered an ask in the past week, or null), then `{"kind": "sessions", "now", "sessions"}` with each session that changed, `{"kind": "waits", "now", "waits"}` with each wait that opened or closed, `{"kind": "efforts", "tree"}`, and `{"kind": "full_send", "full_send"}` with every mark after one was set or ended. Without upgrading, the board as JSON. |

No page reads the space any more: the overview at `/` is fed by the proofs alone, and the board,
an effort's page and Recent are gone. The space itself goes next.

The page's types of the track model are generated into `ee/app/src/track.ts`
(`host-tests/tests/types.rs`).

### Browser push

The host tells a person what needs them by browser push (desktop, and a phone with the page on
its home screen), and by nothing else. Its crypto is Web Crypto, as the rest of the host's
(`ee/host/src/crypto.rs`):

- **Signed.** Every push carries a VAPID header (RFC 8292), `vapid t=<JWT>, k=<public key>`:
  an ES256 JWT for the push service's origin, expiring within 12 hours, whose `sub` is the app
  origin, signed with the host's P-256 key, `VAPID_KEY`, whose uncompressed public key is `k`.
- **Encrypted.** The payload is encrypted for the subscription as RFC 8291 says (`aes128gcm`):
  a fresh sender key and salt per push, one record of 4096 bytes, so a payload holds at most
  4079 bytes. `tests/ee` holds it to the RFC's own example (section 5 and Appendix A) through a
  route only the tests build in.

- **Browsers.** Each browser push is on in is kept in D1 by the person's GitHub user id (`browsers`, by
  the first 16 bytes of the SHA-256 of its endpoint, at most 20), named and placed from the
  `User-Agent` it subscribed with (`Firefox`, `Linux`; a page on an iPhone's home screen is the
  `Home screen app`). Only an HTTPS endpoint of a known push service is taken (FCM, Mozilla,
  Apple, Windows), and keys that are a point on P-256 (Web Crypto must take it) and 16 bytes. A push its service answers
  `404` or `410` forgets the browser. The page never reads an endpoint back. Signing a browser
  out turns push off in it first, so whoever signs in next never sees the asks of who left, and a browser someone else turns push on in is theirs from
  then on; a
  subscription made with a key the host no longer has is made again when push is turned on, and
  the service worker subscribes again by itself when the browser ends or renews one
  (`pushsubscriptionchange`).
- **What pushes.** One box per kind of ask; a kind pushes unless the person turned it off
  (`quiet`), so a kind added later pushes from the start.
- **Asks.** A work asks people what the overview shows (`Review::asks`): look, merge, accept,
  help when stuck, or a rebase on a conflict. Its room settles who is told on its alarm, after
  every write that can move its review and whenever it observes the work (`ee/host/src/notify.rs`).
  Each ask goes to the pull request's author when they may do it and have notifications on in a
  browser, else to everyone who may and has. An author who turned its kind off hands it to nobody:
  they can act, and the overview still shows it. Who may is what GitHub lists of the repository's
  collaborators to the app (its first hundred), kept five minutes: browsers are matched to them by
  user id, the author by the login GitHub last gave for the pull request.
- **One per work.** A person has one notification per work, tagged `work-<id>` (its `Topic` too,
  so a later one replaces one not yet delivered), however many pictures wait or pushes follow:
  `Urgency: high`, kept a day, its title what to do (`Merge “Settings and admin”?`,
  `Look at “…”`), its body where and why (`owner/repo #137 · Checks passed.`), and Open leading to
  the pull request's page, a look straight into the review. When what waits changes on the way
  (a look became a merge) it is replaced without a sound. Once nothing of the work waits for the
  person it is closed: a `close` push, `Urgency: low`, kept a day too. Waiting again after that is
  a new one, with a sound. The host keeps whom it told what (`notified`), noted before it sends,
  so a send that never ends tells one person too little, never everyone again.
- **Not taken.** When no browser of a person took the push, they count as not told: it is sent
  again after as long as the ask has waited, half a minute at least and an hour at most. When
  their browsers are gone, whom to tell is settled anew at once, so an author without a browser
  hands it to the others then. A `close` that fails is not sent again.
- **Since when.** The room keeps since when a work asks each kind (`asks`), which the overview
  sorts by and shows; until it noted one, the work's last activity stands in.
- **A close and the browsers.** Every push is given up after 10 seconds, and one that fails keeps
  no other from its browser. Apple's push service gets no `close`, since Safari ends a
  subscription that is pushed to without a notification shown; there the notification stays until
  it is opened. Chrome and Firefox take a close that shows nothing, but only so often: Chrome then
  shows a notification of its own that the site updated in the background, and Firefox counts it
  against a quota that ends the subscription once spent.
- **Served from the root.** The service worker (`ee/app/public/sw.js`) is `/sw.js`, so its scope
  is the whole app, and `/manifest.webmanifest` lets a phone open the page from its home screen
  (iOS pushes only there). Each push is JSON: `show` (title, body, tag, where Open leads, and
  whether it offers Later and sounds again) or `close` (a tag).

| Call | Does |
| --- | --- |
| `GET /api/v2/push/key` | Anyone: `{"key"}`, the host's VAPID public key, base64url. `404` when the host has no `VAPID_KEY`. |
| `GET /api/v2/push` | With a browser session: `{"browsers": [{"id", "name", "platform", "added"}], "off": [kind]}`. |
| `POST /api/v2/push/browsers` | From the app's page: the subscription as `PushSubscription.toJSON()` gives it. `200` the browser; the same browser again keeps when it was added. `400` for an endpoint that is no push service's or keys that are no keys, `409` past 20 browsers. |
| `POST /api/v2/push/browsers/<id>/off` | From the app's page: forgets the browser; `404` for one the person lacks. |
| `POST /api/v2/push/preferences` | From the app's page: `{"off": [kind]}`, kept each once in the order pages show them; `400` for a kind there is not. |
| `POST /api/v2/push/test` | From the app's page: pushes "Push works" to every browser. `{"sent", "gone", "failed"}`; `409` when the host has no `VAPID_KEY`. |

The settings page shows it (`ee/app/src/PushSettings.tsx`): Turn on push here (P), each browser
with Turn off and this one marked, the note for phones, Send a test (T), What pushes, and how a
push looks. `tests/ee` drives it against a fake push service that decrypts what it got with the
browser's keys.

**Deploying push.** Make the key with `openssl genpkey -algorithm EC -pkeyopt
ec_paramgen_curve:P-256`, put the PEM in 1Password as `VAPID_KEY` (declared in
`secretspec.toml`), and run `host-push-secrets`. Without it the host pushes nothing and the settings page says notifications are not set up. A new key
ends every subscription made with the old one, so keep it.

### Two origins

A run's files are what CI wrote, so they never load where people are signed in. The one worker
answers on two origins and tells them apart by the request's host:

- the **app origin** (`APP_ORIGIN`, `https://fearlezz.seamlezz.com` by default): sign in, the
  API, the pages and their live connections;
- the **files origin** (`FILES_ORIGIN`, `https://fearlezz.seamlezz.net` by default): the runs'
  files under a grant, and showcase media (below), and nothing else. It reads no cookies and sets none.

Files origin: `/<grant>/<path>` is the run's picture, film or text at that path, with `Range`
support (films need it), and its bytes' SHA-256 as its `ETag`, so a browser that holds it gets
`304` (`no-cache`: a path of a run may be replaced while the run goes). The page fetches the
next pictures a person will see ahead (`ee/app/src/preload.ts`). Only png, jpeg, webp, gif, avif, mp4, webm and txt are served, each with
the content type its name pins (a text of a look is kept as `.txt`, served as
`text/plain; charset=utf-8`) and `X-Content-Type-Options: nosniff`; anything else (svg, html, a
log) is `404`, so nothing a pull request wrote ever runs as a page. Each answer allows the app
origin to read it (`Access-Control-Allow-Origin`), so the page can diff a text; the grant in the
URL is what opens it. The grant is
`base64url(json).base64url(mac)`: the JSON names the repository, the run and an expiry one hour
out, and the mac is HMAC-SHA256 with `SIGNING_KEY`. A missing, expired or altered grant, or one
for another run, gets `404`. Files answer with `Content-Security-Policy: frame-ancestors
<APP_ORIGIN>`. Each file's `ETag` is its SHA-256: `If-None-Match` with it gets `304`, and a
`Range` whose `If-Range` names another tag (or a date, since no file says when it changed) gets
the whole file with `200`, so a cache never joins the bytes of two versions.

### Showcase media

`<FILES_ORIGIN>/showcase/<owner>/<repo>/<check>/<picture>` is a stable address for a README, a
docs site or a website to embed: the picture `<picture>` (its name in the check's look, its after) of the newest push to
the repository's default branch whose done CI run ran the check and whose proof did not fail. It
holds no grant, and a grant always holds a dot, so `showcase` never names one.

- **Which run.** Only a run a push started: its OIDC token's `event_name` was `push`, its ref
  `refs/heads/<default branch>`, and the commit it proves is the token's `sha`. The ref alone is
  not enough: `pull_request_target`, `workflow_run`, `issue_comment`, `workflow_dispatch` and
  `schedule` runs carry it too, and the first two often check out a fork's code. So a pull
  request, another branch, another event, a run proving another commit and a local run never
  count. Each run keeps its token's `event_name` and `sha` (`runs.event`, `runs.sha`); runs
  opened before they were kept never count.
- **What it sends.** On a push to the default branch, `fearlezz run --ci` compares nothing:
  the pull request already showed and approved what changed, so each check's look holds every
  picture as taken, with no before and no run on the base. A push whose run takes no picture of
  a check (its pass reused from the base commit's proof, say) leaves the older push's picture,
  which is the same.
- **Did not fail.** Its proof must not have failed as review judges it
  (`fearlezz_proof::review::failed`: nothing to fix, no failed check, and what it weakens
  covered by the host's own accept of its head, so an accepted weakening counts and one not
  accepted does not). A newer push that failed, or whose run is not done, leaves the older
  picture, and a picture the newest proven push no longer takes is `404`. The bar is the run's
  proof, not the check alone: a showcase shows what the default branch proved. Of a split proof,
  each leg's run counts on its own; the gate's run takes no pictures.
- **Newest push.** Pushes are ordered as the host first saw their commit (its first run's
  place in `runs`, since `opened` holds whole seconds), not by when a run opened: a run of an older push started again (after a flake, or by an admin's accept)
  never brings its picture back over a newer push's. Of one push, its newest run that did not
  fail counts. There is no cap on how far back: the runs of pushes that ran the check are read
  newest push first, 20 at a time, until one whose proof did not fail, so a picture outlasts
  any number of newer pushes that failed or reused the check's earlier result.
- **Check and picture.** Both may hold slashes; the path names the longest check of the run its
  leading segments spell, and the rest is the picture.
- **Only stills and films.** png, jpeg, webp, gif, avif, mp4 and webm; a text of a look is
  `404`.
- **A film as an animated WebP.** GitHub strips `<video>` from a README and plays no film from
  another origin; only an animated image in `<img>` plays. So on a CI run a push to the default
  branch started (and no other run, so a pull request pays nothing), the CLI makes each film's
  animated WebP copy: 720 pixels wide at most and never upscaled, 12 frames a second, looping
  forever, its last frame held 1.5 s, starting at its first frame that is not one flat colour,
  quality 75, however long the film runs. Without ffmpeg the CLI says so and sends none, and
  the proof never fails over it. The copy is a file of the run beside the film's after, its
  extension swapped for `.anim.webp`, and the look item's `webp` names it, so it travels with
  the check's other files.
  A picture name that no item of the look has names the copy of the film whose name, with
  `.webp` in place of an extension of four characters or fewer (or added when it has none), is
  that name: `home.webp` is the copy of `home.webm`, `home.mp4` or `home`. One rule
  (`fearlezz_proof::look::webp_name`) names it here and in `fearlezz setup showcase`. A still
  the check took under that name wins; of two films whose names give the same one, the look's
  first.
- **Any repository with the app, private ones included.** GitHub's image proxy (camo) loads a
  README's pictures without signing in, even for a private repository, so the address holds no
  grant: anyone who knows it can load the picture, whatever the repository's visibility. The
  app asks GitHub for the repository (`GET /repos/{owner}/{repo}`) and its default branch, kept
  5 minutes like every answer of GitHub; a repository without the app, and anything not there,
  is `404`. An owner or name holding anything but
  letters, digits, `.`, `_` and `-`, or that is `.` or `..`, is `404` without asking GitHub.
- **Caching.** The host keeps which file an address names in the worker's cache
  (`caches.default`, keyed by the address without its query) for five minutes, so a view looks
  up neither GitHub nor the runs. The answer says `Cache-Control: public, max-age=300` and
  carries the `ETag`, `If-Range` and `Range` handling of every file of this origin, the type its
  name pins and `nosniff`. A push shows within five minutes, and a repository that removes the app
  can stay visible through these caches for those few minutes.

- **Any website.** Unlike a run's files, a showcase answer says `Access-Control-Allow-Origin: *`
  and `Cross-Origin-Resource-Policy: cross-origin`, so any site may embed it, also under
  cross-origin isolation, and read it from a script or a canvas. It holds only what the address
  already gives anyone.

A light and a dark variant are two pictures, chosen in the README with
`<picture><source media="(prefers-color-scheme: dark)" srcset="...">` (the root README shows it).
`fearlezz setup showcase` prints that markup for every picture of the work's last run.

### Who sees a page

Anyone for a public repository; otherwise a signed in person whom GitHub gives at least read
access to the repository. Anyone else gets `404`, so a private repository's name is not
confirmed. A person without a session is sent to sign in first. A work's page, and the repository page, follow
this rule alike; a share link opens one work's page to anyone holding it (Share links).

The host decides who asks and what they may do in one place, `access.rs`. Each request
resolves one viewer from its one door: someone anonymous, a share link, or a person signed in
by session or by CLI token (a page only ever reads the session cookie, the CLI's API only its
token). Every endpoint then asks one policy, `can(viewer, action, repository)`, which reads
GitHub's word through one cached lookup: whether a repository is public, whether a person may
read it, and their role on it.

- **Sessions** live in D1 (`sessions`): the person's login, GitHub user token and expiry (eight
  hours, as long as the token). The token stays on the server; it reads who may see a
  repository. The `session` cookie (HttpOnly, Secure, SameSite=Lax) holds
  only the row's random 128 bit id. Logging out deletes the row, so an old cookie signs in
  no one.
- **GitHub's answers are cached** in D1 (`cache`): who may read a repository and their role
  there, per login and repository, and whether a repository is public and the default branch its
  showcase pictures come from, each for 5 minutes; GitHub's OIDC keys for
  an hour, fetched again once when a token names a key id the cached set lacks. So a change
  of access on GitHub shows here within 5 minutes.
- **A live page follows the same rule while it stays open.** Its room asks again for each page
  a person opened before every event it sends, from the cache only (a write never waits for
  GitHub), and asks GitHub on an alarm right after an event the cache could not answer for, and
  at least every 5 minutes while one is open, and closes with `1008` ("Your access to this page ended; sign in again to see
  it.") a page whose session ended (logged out or expired) or whose access GitHub took away.
  A share link's pages stay until the link is revoked.

### Code

`ee/` is a Cargo workspace of its own, apart from the core's: `host` is the worker
(`wrangler.toml` holds its bindings and settings, `migrations/` the D1 schema), `app` the page
(Solid, TypeScript and Vite, run with bun; the worker's build builds it into its static
assets), and `host-tests` drives the worker over HTTP under `wrangler dev --local` against a
fake GitHub, and its pages in headless Chrome (Google Chrome or Chromium, from `/Applications`
or `PATH`) over the DevTools protocol on a pipe. Inside `devenv shell`,
`cargo test --manifest-path ee/Cargo.toml` builds the worker and runs them, and
`bun test ee/app` runs the page's own tests. Fearlezz proves it with the `fmt/ee`,
`clippy/ee`, `tests/ee`, `ee-page-types` and `ee-page-tests` checks.

The worker is built for size: `opt-level = "z"` with fat LTO and one codegen unit
(`ee/Cargo.toml`), and wasm-opt `-Oz` (`ee/host/Cargo.toml`). Its wasm is about 410 KB gzip
(1.0 MB raw); most of it is the host's own code and serde's code for the proof model's types.
