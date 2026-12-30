// Generated from crates/fearlezz-proof by ee/host-tests/tests/types.rs; do not edit.
// FEARLEZZ_WRITE_TYPES=1 cargo test --manifest-path ee/Cargo.toml --test types

export type Live = { "kind": "snapshot" } & Snapshot | { "kind": "event", 
/**
 * Its place in the work's events; each is one more than the one before.
 */
seq: number, 
/**
 * The run it changes.
 */
run: string, 
/**
 * What changed.
 */
change: Change, } | { "kind": "work", 
/**
 * Its place in the work's events.
 */
seq: number, 
/**
 * What changed.
 */
change: WorkChange, };

export type Listing = { "kind": "snapshot", 
/**
 * `owner/name` as GitHub spells it.
 */
repository: string, 
/**
 * Its default branch, whose work the page shows apart; none when the host cannot tell.
 */
main?: string | null, 
/**
 * Its works, newest activity first.
 */
works: Array<Listed>, 
/**
 * Whether more of its works may be open than the host lists, so what is not here may need
 * something too.
 */
cut?: boolean, } | { "kind": "work" } & Listed;

export type Home = { 
/**
 * Their GitHub login.
 */
login: string, 
/**
 * What waits for this person to act, the longest waiting first.
 */
asks: Array<Waiting>, 
/**
 * Pull requests whose workflows wait for someone to start them on GitHub, where this person
 * may, the longest waiting first. They are no asks: nothing counts them or notifies of them.
 */
starts: Array<Start>, 
/**
 * Repositories where workflows this person may start may wait too, which the host could not
 * read since: a webhook said so, the read after one was started failed, or what it read is too
 * old to show. In the order of their repositories, and no asks either.
 */
starts_unread: Array<string>, 
/**
 * How many repositories GitHub did not answer about, so what waits there is not known.
 */
unsure: number, 
/**
 * Whether the host still finds which repositories they may see, so more may wait there.
 */
finding: boolean, 
/**
 * The open works `asks` are of, each once. Newest first.
 */
waits: Array<Listed>, 
/**
 * Open works of theirs: their pull requests and their local runs. Newest first.
 */
mine: Array<Listed>, 
/**
 * The repositories they may see, newest activity first.
 */
repositories: Array<Watched>, };

export type Waiting = { 
/**
 * What it asks.
 */
kind: AskKind, 
/**
 * The work that asks it.
 */
work: Work, 
/**
 * The work's page on the host.
 */
path: string, 
/**
 * What it asks, in a few plain words.
 */
words: string, 
/**
 * Since when it waits, in seconds since the epoch.
 */
since: number, };

export type Start = { 
/**
 * `owner/name` as GitHub spells it.
 */
repository: string, 
/**
 * The pull request's number.
 */
pull: number, 
/**
 * Its title.
 */
title: string, 
/**
 * Its page on GitHub, where they are started.
 */
url: string, 
/**
 * Since when the oldest of them waits, in seconds since the epoch.
 */
since: number, };

export type AskKind = "merge" | "look" | "accept" | "stuck" | "conflict";

export type Watched = { 
/**
 * `owner/name` as GitHub spells it.
 */
repository: string, 
/**
 * Its default branch's work, when the host knows the branch and holds its work.
 */
main?: Listed | null, 
/**
 * How many of its other open works wait for a person.
 */
waiting: number, 
/**
 * How many of its other open works fail, or conflict with their base.
 */
failing: number, 
/**
 * When any of its works last changed, in seconds since the epoch.
 */
active: number, };

export type Health = { 
/**
 * How many runs it counts.
 */
runs: number, 
/**
 * Each run it counts, newest first.
 */
history: Array<RunHealth>, 
/**
 * Each check that ran in them, slowest typical time first.
 */
checks: Array<CheckHealth>, 
/**
 * Each check that passed and failed on the same inputs, most often first.
 */
flips: Array<Flip>, 
/**
 * Each test that passed only when run again, most often first.
 */
flaky: Array<FlakyTest>, 
/**
 * Each test that failed, most often first and then most recent, at most ten.
 */
failing: Array<FailingTest>, 
/**
 * How many check entries in the runs were a pass reused from an earlier run.
 */
reused: number, 
/**
 * The seconds those reuses saved, each at its check's typical time; a check that never
 * ran in these runs saves nothing it can count.
 */
saved: number, 
/**
 * How a run spends its time over its CI jobs.
 */
time: Spend, };

export type CheckHealth = { 
/**
 * Its id.
 */
id: string, 
/**
 * The platform it ran on, in a project that names platforms: each times apart.
 */
platform?: string | null, 
/**
 * How many times it ran.
 */
ran: number, 
/**
 * How many of those it failed.
 */
failed: number, 
/**
 * Its typical time: the median of its times, in seconds.
 */
median: number, 
/**
 * Its longest time, in seconds.
 */
slowest: number, 
/**
 * Its time in the newest run it ran in, in seconds.
 */
newest: number, 
/**
 * What it did in each run, in the order of `history`.
 */
trail: Array<HealthMark>, };

export type RunHealth = { 
/**
 * When it opened, in seconds since the epoch.
 */
at: number, 
/**
 * How long it took from opening to its last word, in seconds.
 */
took: number, 
/**
 * The branch it proved.
 */
branch: string, 
/**
 * The path of its work's page on the host.
 */
path: string, 
/**
 * Whether no check failed in it.
 */
passed: boolean, 
/**
 * The name of each check that failed in it, in the order it ran them.
 */
failed: Array<string>, 
/**
 * How many of its checks were a pass reused from an earlier run.
 */
reused: number, };

export type HealthMark = { "kind": "passed", 
/**
 * Its time, in seconds.
 */
seconds: number, } | { "kind": "failed", 
/**
 * Its time, in seconds.
 */
seconds: number, } | { "kind": "reused" } | { "kind": "absent" };

export type Flip = { 
/**
 * Its name, with its platform when it names one.
 */
check: string, 
/**
 * On how many different inputs it gave both answers.
 */
times: number, 
/**
 * When it last failed on any of those, in seconds since the epoch.
 */
last: number, 
/**
 * The path of the work's page where it did.
 */
path: string, };

export type FlakyTest = { 
/**
 * The check that ran it.
 */
check: string, 
/**
 * Its name.
 */
name: string, 
/**
 * In how many runs it did.
 */
times: number, 
/**
 * When it last did, in seconds since the epoch.
 */
last: number, };

export type FailingTest = { 
/**
 * The check that ran it.
 */
check: string, 
/**
 * Its name.
 */
name: string, 
/**
 * In how many runs it failed.
 */
times: number, 
/**
 * When it last failed, in seconds since the epoch.
 */
last: number, };

export type Spend = { 
/**
 * How many workflow attempts it times.
 */
attempts: number, 
/**
 * How long an attempt typically took, from its first opening to its last word.
 */
took: number, 
/**
 * Each job's lane, those opening first first, the gate of a split proof last.
 */
lanes: Array<Lane>, };

export type Lane = { 
/**
 * The job: the leg it ran, or its id in the workflow.
 */
name: string, 
/**
 * Whether it is the gate of a split proof, which opens once the legs ended and combines
 * their proofs.
 */
gate: boolean, 
/**
 * When it opens.
 */
opens: number, 
/**
 * When it says its last word.
 */
ends: number, 
/**
 * Each check it ran, the first to start first; a reused pass takes no time and is left out.
 */
checks: Array<LaneCheck>, };

export type LaneCheck = { 
/**
 * Its name, with its platform when it names one.
 */
check: string, 
/**
 * When it starts.
 */
from: number, 
/**
 * How long it runs.
 */
seconds: number, 
/**
 * In how many attempts it ran.
 */
ran: number, 
/**
 * In how many of those it failed.
 */
failed: number, };

export type OnMain = { 
/**
 * When it started, as RFC 3339 writes it.
 */
at: string, 
/**
 * The machine its platform asked for: the runner's label, the OS and the matrix values.
 */
machine: string, };

export type Listed = { 
/**
 * The work.
 */
work: Work, 
/**
 * Its page's path on the host: its pull request's, or its branch's.
 */
path: string, 
/**
 * Its last event: a listing of the work with a higher one replaces this.
 */
seq: number, 
/**
 * When it last changed, in seconds since the epoch.
 */
active: number, 
/**
 * Its newest run, none before its first.
 */
latest?: Latest | null, 
/**
 * How many pictures of its head wait for a verdict.
 */
pictures: number, 
/**
 * How many notes on it are open.
 */
notes: number, 
/**
 * Whether what its head weakens waits for an admin's accept.
 */
weakened: boolean, 
/**
 * The base branch its head conflicts with while it is open, wherever its proof stands: a
 * work that passed keeps saying so beside it.
 */
conflict?: string | null, 
/**
 * Whether CI failed what its open pull request holds now while its newest run is a local one,
 * which does not say so ([`Listed::hides_failed_ci`]). Where it stands does not say it either.
 */
ci_failed?: boolean, 
/**
 * Where its head stands, as [`Listed::worded`] derives it from the stored review.
 */
standing: ListedStanding, 
/**
 * Where it stands, in a few words.
 */
word: string, 
/**
 * What waits on it, each as a short phrase.
 */
waits: Array<string>, };

export type ListedStanding = "none" | "running" | "passed" | "waits" | "failed" | "cancelled" | "conflict";

export type Latest = { 
/**
 * The commit it proves.
 */
head: string, 
/**
 * Where it runs: a local run is unproven.
 */
source: Source, 
/**
 * Whether it still runs.
 */
state: RunState, 
/**
 * How many of its checks failed so far.
 */
failed: number, };

export type Snapshot = { 
/**
 * The last event it includes; a page applies only later ones.
 */
seq: number, 
/**
 * The work.
 */
work: Work, 
/**
 * Its runs, newest first.
 */
runs: Array<Run>, 
/**
 * Where review of its newest head stands.
 */
review?: Review | null, 
/**
 * What was asked of it, from its pull request's description, with where each part stands on
 * its newest head. Not named `asked`, which pages from before the host sent it read as
 * another shape.
 */
what_for?: AskedShown | null, 
/**
 * Every verdict given on its pictures.
 */
verdicts?: Array<PictureVerdict>, 
/**
 * Every early yes given on the stills of its local runs.
 */
early?: Array<EarlyYes>, 
/**
 * Its CI jobs that wait for a runner.
 */
waiting?: Array<Job>, 
/**
 * Its open notes, oldest first, on whichever run they were made.
 */
notes?: Array<Note>, };

export type Change = { "kind": "opened", 
/**
 * The work.
 */
work: Work, 
/**
 * The new run.
 */
run: Run, } | { "kind": "started", 
/**
 * Its id.
 */
check: string, 
/**
 * When, in seconds since the epoch.
 */
at: number, } | { "kind": "finished", 
/**
 * Its entry.
 */
check: Check, 
/**
 * Its pictures compared with the base commit, when it takes pictures.
 */
look?: Look | null, 
/**
 * What each picture of the look shows, as a verdict follows it.
 */
keys?: { [key in string]: string }, 
/**
 * What the run's CLI found comparing its pictures with those a person said something
 * about.
 */
since?: { [key in string]: { [key in string]: boolean } }, } | { "kind": "done", 
/**
 * Every check's entry.
 */
checks: Array<Check>, 
/**
 * Every look, each of the check named by its `check`.
 */
looks: Array<Look>, 
/**
 * What each picture of each look shows, by check.
 */
keys?: { [key in string]: { [key in string]: string } }, 
/**
 * What its proof does not show, as [`Run::unshown`] keeps it.
 */
unshown?: Array<Item>, } | { "kind": "cancelled", };

export type WorkChange = { "kind": "verdict", 
/**
 * The verdict.
 */
verdict: PictureVerdict, 
/**
 * The picture's notes the verdict resolved, as they are now.
 */
resolved?: Array<Note>, 
/**
 * The notes that let go of the picture and stay open on the others, as they are now.
 */
narrowed?: Array<Note>, } | { "kind": "early", 
/**
 * The early yes.
 */
early: EarlyYes, } | { "kind": "withdrawn", 
/**
 * The check that took the picture.
 */
check: string, 
/**
 * The picture's name.
 */
picture: string, } | { "kind": "said" } & Said | { "kind": "edited", 
/**
 * The notes as they are now.
 */
notes: Array<Note>, } | { "kind": "closed", 
/**
 * Whether it is closed now.
 */
closed: boolean, } | { "kind": "review", 
/**
 * The review, none while the work has no head.
 */
review?: Review | null, 
/**
 * What was asked of the work, where its parts stand now, none when its pull request's
 * description does not say. It stands on what the review does, so they come together.
 */
what_for?: AskedShown | null, } | { "kind": "note", 
/**
 * The note as it is now.
 */
note: Note, } | { "kind": "resolved", 
/**
 * The notes as they are now.
 */
notes: Array<Note>, } | { "kind": "waiting", 
/**
 * Every one.
 */
waiting: Array<Job>, };

export type Said = { 
/**
 * The verdicts given, one per picture.
 */
verdicts?: Array<PictureVerdict>, 
/**
 * The pictures whose every verdict, and early yes, was taken back.
 */
withdrawn?: Array<NamedPicture>, 
/**
 * The verdicts a person took back of their own, with nothing else on those pictures.
 */
undone?: Array<Undone>, 
/**
 * The pictures of which a person took back everything of their own, and nothing else.
 */
mine?: Array<Mine>, 
/**
 * The notes the verdicts resolved, as they are now.
 */
resolved?: Array<Note>, 
/**
 * The notes that let go of a picture and stay open on the others, as they are now.
 */
narrowed?: Array<Note>, };

export type NamedPicture = { 
/**
 * The check that took it.
 */
check: string, 
/**
 * Its name in the look.
 */
picture: string, };

export type Undone = { 
/**
 * The check that took the picture.
 */
check: string, 
/**
 * Its name in the look.
 */
picture: string, 
/**
 * What it shows (`review::key`).
 */
key: string, 
/**
 * Whose verdict it was.
 */
by: string, };

export type Mine = { 
/**
 * The check that took the picture.
 */
check: string, 
/**
 * Its name in the look.
 */
picture: string, 
/**
 * Whose it was.
 */
by: string, };

export type SaidAsk = { 
/**
 * The sayings, in the order they were said, at most [`MOST`].
 */
said: Array<Saying>, 
/**
 * Whether they are everything that was left to look at: a looks right the person gave without
 * opening each picture. It then settles no note, says nothing again of a picture that looks
 * right already, and holds for the newest head only. Or, all of them [`Say::TakeBack`], that
 * taken back: only the person's own word on what each shows, never another person's or an early
 * yes.
 */
rest?: boolean, 
/**
 * The page's own id of this ask, which a later one may name in `after`.
 */
id?: string, 
/**
 * The asks this one was said after whose answer the page did not wait for or never got, at
 * most [`AFTER_MOST`]. Each may arrive after this one, and then says nothing of the pictures
 * named here.
 */
after?: Array<string>, };

export type Saying = { 
/**
 * The check that took the picture.
 */
check: string, 
/**
 * The picture's name in its look.
 */
picture: string, 
/**
 * What was said.
 */
say: Say, 
/**
 * What the picture showed the person (`review::key`): a looks right is refused when the run
 * holds something else there.
 */
key?: string, 
/**
 * Whether the person was shown that only their own looks right is taken back, as on a film that
 * varies by itself: refused when the picture is no such film, whose every looks right would go.
 */
own?: boolean, 
/**
 * Whether it is the person's Undo of what they said last: on any picture everything of their own
 * goes ([`Mine`]), and nothing of anyone else. Sent with `own`, so a host that does not know it
 * refuses it, or on a film that varies by itself takes back only their own too.
 */
mine?: boolean, 
/**
 * The open notes the page showed on the picture as a looks right was pressed, with those the
 * person had just answered there; empty when there was none. The looks right is refused when
 * another is open there, or one of these in other words, since it would settle what the person
 * never read. A page from before it could say this leaves it out, and its looks right settles
 * whatever is open. With `rest` it settles no note, so there is nothing to say.
 */
notes?: Array<NoteSeen>, };

export type NoteSeen = { 
/**
 * Its id. None for the person's own that the host had not named yet: their note in these
 * words.
 */
id?: string, 
/**
 * Its words, by their key (`notes::words_key`).
 */
words: string, };

export type Say = "looks_right" | "take_back";

export type SaidAnswer = { 
/**
 * The sayings it refused, in order.
 */
refused: Array<SaidRefused>, };

export type SaidRefused = { 
/**
 * Its place in the ask, from 0.
 */
at: number, 
/**
 * Why.
 */
error: string, };

export type Review = { 
/**
 * The commit it is of.
 */
head: string, 
/**
 * Where it stands.
 */
state: ReviewState, 
/**
 * Every picture to look at, in the order of its runs and looks.
 */
pictures: Array<ReviewPicture>, 
/**
 * What the head weakens, as its proofs show it: it fails the proof until an admin accepts
 * it, and the accept runs the proof job again.
 */
weakened: Array<Weakening>, 
/**
 * The id of the run an accept is of: the newest done one that weakens something and has the
 * word on the head ([`Word::Current`]). None when there is no such run: then nothing is offered.
 */
to_accept?: string | null, 
/**
 * The accept of exactly those weakenings, once an admin gave it.
 */
accept?: Accept | null, 
/**
 * Whether its proof failed for more than what it weakens: a check failed, so its head needs
 * a push whatever an admin says of the weakening.
 */
broken?: boolean, 
/**
 * The work's open notes on pictures the head asks a person to look at, oldest first: they
 * follow the work, not the head, and one whose picture the head does not show lapses.
 */
notes?: Array<Note>, 
/**
 * Where the preview deploy of the head lives, as its proof names it.
 */
preview?: string | null, 
/**
 * What never reached the host, when that is why the review is cancelled.
 */
missing?: Array<ReviewMissing>, 
/**
 * The base branch GitHub says the head conflicts with, wherever its proof stands: one that
 * was approved before its base moved on stays approved, and cannot merge until a push
 * resolves it.
 */
conflict?: string | null, 
/**
 * Whether its pull request is a draft, wherever its proof stands: GitHub merges none, so
 * nobody is asked to merge it until it is ready for review.
 */
draft?: boolean, 
/**
 * Why it has not settled though GitHub says nothing more of its CI will come.
 */
stuck?: Stuck | null, 
/**
 * Where merging it stands, once it is approved, no draft and GitHub says it merges.
 */
merging?: Merging | null, 
/**
 * That a merge a person asked for was withdrawn before GitHub made it, and why, in plain
 * words, wherever the proof stands since; none once a person asked again.
 */
merge_withdrawn?: string | null, 
/**
 * Where it stands in one line, as [`Review::title_for`] says it to each role; empty in a
 * review stored before the host sent it, until [`Review::titled`].
 */
title: ReviewTitle, };

export type AskedShown = { 
/**
 * The head whose proof the parts stand on.
 */
head: string, 
/**
 * What the work is for, in one line.
 */
purpose: string, 
/**
 * Every part, dropped ones too, in the order they were asked.
 */
parts?: Array<AskedShownPart>, };

export type AskedShownPart = { 
/**
 * What should change, in one line.
 */
text: string, 
/**
 * What it said before, oldest first.
 */
was?: Array<string>, 
/**
 * Why it was dropped, when it was.
 */
dropped?: string | null, 
/**
 * Where it stands; none for a dropped part.
 */
stands?: AskedStands | null, 
/**
 * The first pictures its links name, as `check/name`, those to look at first.
 */
pictures?: Array<string>, };

export type AskedStands = { 
/**
 * What they come to.
 */
standing: AskedStanding, 
/**
 * Each link, in the part's order.
 */
links?: Array<AskedLinkStands>, };

export type AskedLinkStands = { 
/**
 * The link.
 */
link: AskedLink, 
/**
 * Where it stands by itself.
 */
standing: AskedStanding, 
/**
 * Why, in a few words.
 */
why: string, };

export type AskedLink = { 
/**
 * The check's id.
 */
check: string, 
/**
 * The name of a test, with or without its class, or of a picture, in which `*` stands for
 * any text. None names only the whole check.
 */
name?: string | null, };

export type AskedStanding = "shown" | "waits" | "weak" | "nothing";

export type Stuck = { 
/**
 * Why.
 */
cause: StuckCause, 
/**
 * When GitHub said the head's last attempt ended, in seconds since the epoch.
 */
since: number, 
/**
 * The cause in one plain sentence.
 */
said: string, };

export type Merging = { "kind": "ready", } | { "kind": "asked", } | { "kind": "merged", } | { "kind": "refused", 
/**
 * Why, in plain words.
 */
why: string, };

export type StuckCause = "proving" | "cancelled";

export type ReviewState = "ci" | "conflict" | "running" | "failed" | "cancelled" | "needs_change" | "waits" | "approved";

export type ReviewTitle = { 
/**
 * To someone who may only read: signed out, through a share link, or read access. GitHub's
 * check run and comment say this one.
 */
read: string, 
/**
 * To someone with write access, who gives verdicts.
 */
write: string, 
/**
 * To an admin, who also accepts weakenings.
 */
admin: string, };

export type ReviewPicture = { 
/**
 * The check that took it.
 */
check: string, 
/**
 * Its name in its look.
 */
name: string, 
/**
 * What it shows, as [`key`] names it.
 */
key: string, 
/**
 * Where it stands: an open note on it outweighs a looks right verdict.
 */
standing: PictureStanding, 
/**
 * The looks right verdict on it, when someone gave one on this content.
 */
verdict?: PictureVerdict | null, 
/**
 * What a person said about what it showed before it changed, so it shows for a look
 * again; none when nothing was said about other content.
 */
changed_since?: ChangedSince | null, 
/**
 * Its verdict holds only because its check read the same inputs as when the verdict was
 * given, while the picture itself differs: the check gives other pictures for the same
 * code. Shown, never waited on.
 */
unstable?: boolean, 
/**
 * Its verdict is an early yes ([`Early`]): given on a local run that showed exactly this,
 * which CI then took itself.
 */
early?: boolean, };

export type ReviewMissing = { "cause": "ended", 
/**
 * The leg's id, as a split proof's plan names it (`macos`).
 */
leg: string | null, 
/**
 * Its job, when the attempt has one job that is it.
 */
job: LegJob | null, } | { "cause": "unopened", 
/**
 * The leg's id, as the plan names it (`macos`).
 */
leg: string, 
/**
 * Its job, when the attempt has one job that names it.
 */
job: LegJob | null, } | { "cause": "workflow", 
/**
 * The workflow run (`GITHUB_RUN_ID`).
 */
run_id: number, 
/**
 * Its newest attempt that completed.
 */
run_attempt: number, };

export type LegJob = { 
/**
 * GitHub's id of the job.
 */
id: number, 
/**
 * Its display name (`leg macos`).
 */
name: string, };

export type ChangedSince = { 
/**
 * The newest looks right verdict on what it showed before, when none is on what it shows
 * now.
 */
verdict?: PictureVerdict | null, 
/**
 * The ids of its open notes made on what it showed before.
 */
notes?: Array<string>, };

export type PictureStanding = "waits" | "needs_change" | "looks_right";

export type PictureVerdict = { 
/**
 * The check that took the picture.
 */
check: string, 
/**
 * The picture's name in its look.
 */
picture: string, 
/**
 * What the picture showed, as [`key`] names it.
 */
key: string, 
/**
 * Their GitHub login.
 */
by: string, 
/**
 * When, in seconds since the epoch.
 */
at: number, 
/**
 * The run they gave it on.
 */
run: string, 
/**
 * The commit that run proved.
 */
head: string, };

export type EarlyYes = { 
/**
 * The check that took the picture.
 */
check: string, 
/**
 * The picture's name in its look.
 */
picture: string, 
/**
 * What the picture showed, as [`crate::review::key`] names it.
 */
key: string, 
/**
 * The picture of the same check they looked at in this one's place, when one look answered
 * for both: it counts only with their yes on that one, and is taken back with it.
 */
looked?: string | null, 
/**
 * Their GitHub login.
 */
by: string, 
/**
 * When, in seconds since the epoch.
 */
at: number, 
/**
 * The local run they gave it on.
 */
run: string, 
/**
 * The commit that run was of.
 */
head: string, 
/**
 * The CI runs it counts for: each took exactly the same pictures itself, and as it ended
 * GitHub said the person may still write the repository.
 */
counted?: Array<string>, };

export type Accept = { 
/**
 * The commit it accepts the weakenings of.
 */
head: string, 
/**
 * What it accepts, as the proof it was given on showed it.
 */
weakened: Array<Weakening>, 
/**
 * Their GitHub login.
 */
by: string, 
/**
 * When, in seconds since the epoch.
 */
at: number, };

export type Note = { 
/**
 * Its id on the host.
 */
id: string, 
/**
 * The check that took the picture.
 */
check: string, 
/**
 * The picture's name in its look.
 */
picture: string, 
/**
 * The CI run it was made on, whose pictures it describes.
 */
run: string, 
/**
 * The commit that run proved.
 */
head: string, 
/**
 * Which picture of the pair it marks.
 */
side: NoteSide, 
/**
 * Where on the picture.
 */
region: Region, 
/**
 * For a film, the moment it marks, in seconds from its start.
 */
time?: number | null, 
/**
 * What should change there.
 */
words: string, 
/**
 * The GitHub login of who made it.
 */
by: string, 
/**
 * When, in seconds since the epoch.
 */
at: number, 
/**
 * Whether it still asks for a change.
 */
state: NoteState, 
/**
 * Who resolved it, once someone did.
 */
resolved_by?: string | null, 
/**
 * The note it was made from, such as the same note on another variant of the screen: the
 * first of them, so a group's notes share one link and an edit can reach them all.
 */
link?: string | null, 
/**
 * The other pictures of its check it is on, when it was made on a change that they show
 * too: it shows on each and resolves for all at once. Its region is drawn on `picture`. The
 * page chooses them (those of a `media::same_change` group on which exactly the same
 * changed); the host only checks the run has each.
 */
also?: Array<string>, };

export type NoteEdit = { 
/**
 * What should change there now.
 */
words: string, 
/**
 * Whether the notes linked with it take the words too.
 */
linked: boolean, };

export type NoteSide = "before" | "after" | "both";

export type Region = { 
/**
 * Its left edge.
 */
x: number, 
/**
 * Its top edge.
 */
y: number, 
/**
 * Its width.
 */
w: number, 
/**
 * Its height.
 */
h: number, };

export type NoteState = "open" | "resolved";

export type Weakening = { 
/**
 * Each way it weakened, such as `it runs another command`, in the order found.
 */
hows: Array<string>, 
/**
 * The part as the base branch's config has it, as TOML (`[check.tests]` with its fields,
 * or `no_proof = [...]`), absent where it has no such part.
 */
was?: string, 
/**
 * The part as the change's config has it, as TOML, absent where it is gone.
 */
now?: string, } & ({ "check": string } | { "setting": string });

export type Job = { 
/**
 * Its name, as its workflow names it.
 */
name: string, 
/**
 * The commit it will prove.
 */
head: string, 
/**
 * Its page on GitHub.
 */
url?: string | null, 
/**
 * Since when it waits, in seconds since the epoch.
 */
since: number, };

export type Viewer = { 
/**
 * Their GitHub login.
 */
login: string, 
/**
 * Their role on the repository.
 */
role: Role, } | { 
/**
 * Always null.
 */
login: null, };

export type Role = "read" | "write" | "admin";

export type Share = { 
/**
 * Its id, which revokes it.
 */
id: string, 
/**
 * The GitHub login of who made it.
 */
made_by: string, 
/**
 * When, in seconds since the epoch.
 */
made_at: number, };

export type Work = { 
/**
 * `owner/name` as GitHub spells it.
 */
repository: string, 
/**
 * Its branch.
 */
branch: string, 
/**
 * Its pull request, once a run named one.
 */
pull?: Pull | null, 
/**
 * Whether its pull request is closed or merged, or its branch deleted: no review is asked
 * of it any more, and its repository's page folds it away.
 */
closed?: boolean, };

export type Pull = { 
/**
 * Its number.
 */
number: number, 
/**
 * Its title, so a person knows which pull request a page belongs to.
 */
title: string, 
/**
 * Its page.
 */
url?: string | null, };

export type Run = { 
/**
 * Its id.
 */
id: string, 
/**
 * The commit it proves.
 */
head: string, 
/**
 * The base branch.
 */
base: string, 
/**
 * Where it runs.
 */
source: Source, 
/**
 * Whether it still runs.
 */
state: RunState, 
/**
 * When it opened, in seconds since the epoch.
 */
opened: number, 
/**
 * Its checks, planned ones first in their order, then any it ran besides.
 */
checks: Array<RunCheck>, 
/**
 * What its proof does not show ([`Proof::unshown`]), once done: none for a leg, whose gate
 * says it over every leg.
 */
unshown?: Array<Item>, };

export type RunState = "running" | "done" | "cancelled";

export type Turn = { 
/**
 * The workflow file with its repository (`owner/name/.github/workflows/proof.yml`), the
 * caller's for a reusable workflow.
 */
workflow: string, 
/**
 * Its run number (`GITHUB_RUN_NUMBER`).
 */
number: number, };

export type Source = { "kind": "ci", 
/**
 * The job's id in its workflow (`GITHUB_JOB`), the same for every leg of a matrix.
 */
job: string, 
/**
 * The workflow run's page.
 */
run_url?: string | null, 
/**
 * The workflow run (`GITHUB_RUN_ID`). With the attempt and the runner it names the
 * one job a run is, a leg of a matrix among its siblings, as GitHub's `workflow_job`
 * webhook names it.
 */
run_id: number, 
/**
 * The workflow run's attempt (`GITHUB_RUN_ATTEMPT`), 1 until it is run again.
 */
run_attempt: number, 
/**
 * The runner that took the job (`RUNNER_NAME`).
 */
runner_name: string, 
/**
 * The leg it runs, for a run Fearlezz split over several jobs (`linux`, `macos/ui`):
 * the leg it counts as in review, without waiting for GitHub to name its job.
 */
leg?: string | null, 
/**
 * Every leg the run's plan made, this one among them: the review waits for each.
 */
planned?: Array<string>, 
/**
 * The workflow file its workflow run came from (`.github/workflows/proof.yml`, from
 * `GITHUB_WORKFLOW_REF`): the host knows a repository's proof workflows by its runs.
 */
workflow?: string | null, 
/**
 * Whether it is the gate of a split proof (`fearlezz run --ci --gate`): it runs no
 * check, combines the legs' proofs, and names the plan of its attempt in `planned`.
 */
gate?: boolean, 
/**
 * Which run of its workflow it is. The host alone writes it, from the job's signed
 * token, over whatever the job says.
 */
turn?: Turn | null, } | { "kind": "local", 
/**
 * Who ran it: the login of the CLI's sign in, which the host sets from its token.
 */
login: string, };

export type RunCheck = { 
/**
 * Its id.
 */
id: string, 
/**
 * When it started, in seconds since the epoch by the host's clock.
 */
started?: number | null, 
/**
 * Its entry in the proof, once it ended.
 */
entry?: Check | null, 
/**
 * Its pictures compared with the base commit, once compared.
 */
look?: Look | null, 
/**
 * What each picture of its look shows, by name, as a verdict follows it.
 */
keys?: { [key in string]: string }, 
/**
 * What its run's CLI found comparing its pictures with those a person said something
 * about.
 */
since?: { [key in string]: { [key in string]: boolean } }, };

export type Look = { 
/**
 * The check that took the pictures.
 */
check: string, 
/**
 * The base commit it was compared with.
 */
base_commit: string, 
/**
 * How the check did on the base commit.
 */
base_result: string, 
/**
 * Why there is no before (no base branch, the check fails on the base, the look
 * failed). Then every picture counts as new, for a person to look at.
 */
no_before?: string | null, 
/**
 * Something about the comparison a person should know, such as a base run that passed
 * without taking any pictures.
 */
note?: string | null, 
/**
 * Every picture.
 */
items: Array<Picture>, };

export type Picture = { 
/**
 * Its path below the check's media folder.
 */
name: string, 
/**
 * `still`, `film` or `text`.
 */
kind: string, 
/**
 * How it differs from its before.
 */
change: PictureChange, 
/**
 * The comparison in one line.
 */
summary: string, 
/**
 * The copy of the before inside the look folder, relative to it.
 */
before: string | null, 
/**
 * The copy of the after inside the look folder, relative to it.
 */
after: string | null, 
/**
 * What comparing them found.
 */
comparison: Comparison | null, 
/**
 * Of a changed film: what one more film of the base commit shows. Whether that makes this
 * one a film that varies by itself is for [`Item::varies_by_itself`] to say.
 * None too when it cannot be read or is of another commit than the look's base.
 */
varies?: Varies | null, 
/**
 * Named by the check's `flaky`: compared and shown, but never waits for a person's look.
 */
flaky?: boolean, 
/**
 * Whether nothing is on a new or changed picture: one colour from edge to edge, a film from
 * start to end, while its before, if any, had something on it. The CLI measures it, and it
 * only warns ([`crate::Proof::unshown`]). None when that is not known: for a text, any other
 * picture, one that could not be read, on a push to the default branch, and in a bundle from
 * a CLI that did not write it.
 */
blank?: boolean | null, 
/**
 * A changed text's lines against its before, as the CLI compared them: kept lines folded
 * to a count past a few on each side of a change. None for a still or film, and in a
 * bundle from a CLI that did not write it.
 */
diff?: Array<DiffLine> | null, 
/**
 * The animated WebP copy of a film's after inside the look folder, relative to it: the one
 * form of a film a page that allows only images (a README on GitHub) plays. The CLI makes it
 * only on a CI run that a push to the default branch started, the only runs the host serves
 * pictures of at a stable address; None
 * otherwise, and for a still or text.
 */
webp?: string | null, 
/**
 * What the check said happened in its after film (marks and spans), timing it from them.
 */
marks?: Marks | null, 
/**
 * What the check said happened in its before film, on the base commit.
 */
before_marks?: Marks | null, 
/**
 * Its name in parts, when its check's `names` pattern fits it. None when the check has
 * no pattern or the name does not fit, and in a bundle from a CLI that did not write it.
 */
parts?: PictureParts | null, };

export type PictureChange = "changed" | "timing" | "new" | "gone" | "unreadable" | "same";

export type Varies = { 
/**
 * The GitHub Actions run of this repository that saved that film.
 */
run: number, 
/**
 * The commit that film is of, which has to be the one the look compares with.
 */
commit: string, 
/**
 * The three films it is found in, by what is in their files.
 */
films: Films, 
/**
 * That film, as the before, against the whole film of the change.
 */
shows: Comparison, 
/**
 * The base's film of this run, as the before, against that film.
 */
differs: Comparison, };

export type Films = { 
/**
 * The base commit's, as the base branch's own run saved it.
 */
saved: string, 
/**
 * The base commit's of this run, the picture's before.
 */
before: string, 
/**
 * The change's, the picture's after.
 */
after: string, };

export type PictureParts = { 
/**
 * The screen or page, such as `checkout`.
 */
screen?: string, 
/**
 * The state the screen is in, such as `empty`.
 */
state?: string, 
/**
 * The theme, such as `dark`.
 */
theme?: string, 
/**
 * The viewport or device, such as `mobile`.
 */
viewport?: string, };

export type DiffLine = { "kind": "same", 
/**
 * The line, without its line break.
 */
text: string, } | { "kind": "was", 
/**
 * The line, without its line break.
 */
text: string, } | { "kind": "now", 
/**
 * The line, without its line break.
 */
text: string, } | { "kind": "fold", 
/**
 * How many.
 */
count: number, };

export type Comparison = { 
/**
 * What it comes to.
 */
verdict: Likeness, 
/**
 * A still rather than a film.
 */
still: boolean, 
/**
 * Width and height before.
 */
size_before: [number, number], 
/**
 * Width and height after.
 */
size_after: [number, number], 
/**
 * Length of the before film, in seconds.
 */
total_before: number, 
/**
 * Length of the after film, in seconds.
 */
total_after: number, 
/**
 * The largest shift of a held state, in seconds, and where it is in the before film.
 */
max_shift: number, 
/**
 * Where the largest shift is in the before film, in seconds.
 */
max_shift_at: number | null, 
/**
 * How much longer the after film runs past what its end is timed from (its last anchor
 * or free span) than the before film, in seconds. None for a still, and from a CLI that
 * did not write it.
 */
tail?: number | null, 
/**
 * How much longer the after film runs than the before film outside the time their checks
 * called free, such as a load, in seconds. None for a still, and from a CLI that did not
 * write it.
 */
longer?: number | null, 
/**
 * How many stable states the before film holds.
 */
states_before: number, 
/**
 * How many stable states the after film holds.
 */
states_after: number, 
/**
 * Where the pictures differ.
 */
moments: Array<Moment>, 
/**
 * The states matched between the films.
 */
pairs: Array<Pair>, 
/**
 * The films' marks differ: one has a mark or span the other does not, or in another order.
 */
marks_changed?: boolean, 
/**
 * The films' one timeline, aligned at their marks: a section from each anchor to the next,
 * in order. States are only matched within one section, and a page plays the films on it,
 * so what plays side by side is what was compared. Empty for stills.
 */
timeline?: Array<Section>, 
/**
 * The slow change under a changed still's background, such as a theme's tint, keyed by its
 * most common before and after colour: split off so the change on top of it is keyed apart.
 * None for a film, a still without one, and from a CLI that did not write it.
 */
tint?: Key | null, 
/**
 * What a changed still's change is made of once its tint is split off: each box of it with
 * its key. They say where and roughly what, never that two stills show the same change:
 * other words in the same colours have the same key. Empty for a film, a still of another
 * size, and from a CLI that did not write it.
 */
parts?: Array<ChangePart>, 
/**
 * Everything that changed on a changed still, one spot after another: every pixel that is
 * not equal is in one of them, also what `pairs` does not count, such as smoothing. Which
 * stills one look answers for is read from them ([`same_change`]). Empty for a film, a
 * still of another size or whose marks changed, and from a CLI that did not write it.
 */
spots?: Array<Spot>, };

export type Likeness = "same" | "timing" | "changed";

export type Marks = { 
/**
 * Moments, in order.
 */
marks?: Array<Mark>, 
/**
 * Spans of time, in order.
 */
spans?: Array<Span>, };

export type Mark = { 
/**
 * What happened, as the check wrote it.
 */
name: string, 
/**
 * Seconds into the film.
 */
at: number, 
/**
 * Only for timing, not drawn on the film's timeline.
 */
hidden?: boolean, };

export type Span = { 
/**
 * What happens in it, as the check wrote it.
 */
name: string, 
/**
 * Seconds into the film it starts.
 */
start: number, 
/**
 * Seconds into the film it ends.
 */
end: number, 
/**
 * How its timing counts: the same by default.
 */
timing: Timing, };

export type Timing = "same" | "free";

export type Moment = { 
/**
 * Start and end in the before film, in seconds.
 */
before: [number, number], 
/**
 * Start and end in the after film, in seconds.
 */
after: [number, number], 
/**
 * Where they differ.
 */
box: [number, number, number, number], 
/**
 * How many pixels differ.
 */
px: number, };

export type Pair = { 
/**
 * The state's index in the before film.
 */
before: number, 
/**
 * The state's index in the after film.
 */
after: number, 
/**
 * Frame index of the state in the before film.
 */
before_frame: number, 
/**
 * Frame index of the state in the after film.
 */
after_frame: number, 
/**
 * Start time of the state in the before film, in seconds.
 */
before_at: number, 
/**
 * Start time of the state in the after film, in seconds.
 */
after_at: number, 
/**
 * How many pixels differ.
 */
px: number, 
/**
 * Where they differ.
 */
boxes: Array<[number, number, number, number]>, };

export type ChangePart = { 
/**
 * Where it is.
 */
box: [number, number, number, number], 
/**
 * What it changes.
 */
key: Key, };

export type Spot = { 
/**
 * What changed, as one word: a hash of the exact pixels of its boxes and of what is beside
 * the change, before and after, and of how its boxes lie to each other. The same word is
 * the same change, wherever it is on the page and whatever stands further off.
 */
change: string, 
/**
 * Where it is: one box, or several that may be the ends of one move, since a thing that moved
 * went in one place and came in another.
 */
boxes: Array<[number, number, number, number]>, };

export type Key = string;

export type Section = { 
/**
 * Where it starts on the timeline, in seconds.
 */
at: number, 
/**
 * How long it lasts, in seconds.
 */
length: number, 
/**
 * What the before film shows in it.
 */
before: Footage, 
/**
 * What the after film shows in it.
 */
after: Footage, };

export type Footage = { 
/**
 * Where it starts in the film, in seconds.
 */
from: number, 
/**
 * Where it ends in the film, in seconds.
 */
to: number, 
/**
 * How long into the section it starts, in seconds.
 */
delay: number, };

export type Check = { 
/**
 * Its id.
 */
id: string, 
/**
 * The platform it ran on, in a project that names platforms; the same check can run on
 * several.
 */
platform?: string | null, 
/**
 * The hash of what it read, so CI on a later commit can tell a pass still holds.
 */
key?: string | null, 
/**
 * Where its pass was seen, when it did not run here: the base branch's CI, or for a push to
 * the default branch that of an earlier push, which ran it on the same inputs (that run's
 * page, or the commit without one).
 */
reused?: string | null, 
/**
 * When and on what it really ran, when a push to the default branch ran it and it passed;
 * a pass that stands in for it later keeps this. Only such a pass can stand in for a run
 * of a later push.
 */
on_main?: OnMain | null, 
/**
 * How many proofs it left, such as pictures and texts, when its findings report and every
 * line of its `proof.jsonl` could be read; the files themselves may still not be. An older
 * Fearlezz passed a check with one it could not read and did not say so, so a pass of a
 * check that takes pictures or reports findings stands in for a run only with this; none
 * left (0) says so too.
 */
proofs_read?: number | null, 
/**
 * Whether its tool left a findings report, where that was noted. An older Fearlezz passed a
 * tool that left none though it always writes one, so a pass of such a check stands in for a
 * run only when this says it did.
 */
report_left?: boolean | null, 
/**
 * Whether the last of the commands its step joins ran and gave the exit, for a pass of a
 * check with findings that ended badly: its findings explain that exit only then. An older
 * Fearlezz passed one whose last command never ran and did not say so, so such a pass stands
 * in for a run only with this.
 */
joined_judged?: boolean | null, 
/**
 * Whether its recording got what the check asks for, for a pass of a check that records and
 * has findings, whose exit those explain. An older Fearlezz let them explain a recording that
 * failed and did not say so, so such a pass stands in for a run only with this.
 */
recording_judged?: boolean | null, 
/**
 * Which reading of JUnit and coverage reports judged it, counted up when a report that
 * passed before fails. An older Fearlezz passed one that breaks off and did not say so, so
 * a pass of a check that reads such a report stands in for a run only with this.
 */
readers?: number | null, 
/**
 * The whole command.
 */
run: string, 
/**
 * The stage it belongs to.
 */
stage: string, 
/**
 * How it came out.
 */
outcome: Ran, 
/**
 * How long it ran.
 */
seconds: number, 
/**
 * Its command's exit code, when it ended with one.
 */
exit_code?: number | null, 
/**
 * How many tests ran, for a check that counts them.
 */
tests?: number | null, 
/**
 * Each test case, for a check whose reader names them.
 */
cases?: Array<Case>, 
/**
 * The name of each test its runner skipped, for a check whose reader names them.
 */
skipped?: Array<string>, 
/**
 * What became of the tests that passed on the base commit and do not run now, when a pass
 * of the base commit's inputs was there to compare with.
 */
gone?: Gone | null, 
/**
 * The findings on lines the change touched, worst first.
 */
findings?: Array<Finding>, 
/**
 * How many findings are on lines it did not touch.
 */
findings_elsewhere: number, 
/**
 * Everything it printed: a file in the bundle, relative to it.
 */
output?: string | null, 
/**
 * Why it failed and what to do, for a failed check.
 */
failure?: Item | null, 
/**
 * Why it did not run.
 */
not_run?: string | null, 
/**
 * The same inputs gave both outcomes.
 */
unstable?: boolean, 
/**
 * It failed before it could say anything about its inputs, such as without its secret.
 */
no_answer?: boolean, 
/**
 * It runs on a schedule and not for each change, as it relies on real infrastructure.
 */
scheduled?: boolean, 
/**
 * What red before green showed.
 */
red?: Red | null, };

export type Ran = "passed" | "failed" | "not_run";

export type Case = { 
/**
 * `classname::name`, or the name alone when there is no class.
 */
name: string, 
/**
 * The `file` attribute, which some runners write.
 */
file?: string | null, 
/**
 * It failed: a failure, or a pass only on a rerun that the check's `flaky_tests` does not
 * name.
 */
failed: boolean, 
/**
 * It failed, then passed when the runner ran it again.
 */
flaky?: boolean, 
/**
 * What a failed test printed, from its runner's output, cut short: why it failed.
 */
output?: string | null, };

export type Gone = { 
/**
 * Those that are nowhere in the run.
 */
lost?: Array<string>, 
/**
 * Those the runner skipped.
 */
skipped?: Array<string>, 
/**
 * Those that count as renamed, which nobody is warned of.
 */
renamed?: Array<Renamed>, };

export type Renamed = { 
/**
 * Its name on the base commit.
 */
from: string, 
/**
 * Its name now.
 */
to: string, };

export type Finding = { 
/**
 * Relative to the worktree root; empty when the tool named no file.
 */
file: string, 
/**
 * The line, or 0 when the tool named none.
 */
line: number, 
/**
 * The last line it spans, when it spans more than one.
 */
end_line?: number | null, 
/**
 * How much it matters.
 */
level: Level, 
/**
 * The rule the tool names it by.
 */
rule: string, 
/**
 * What the tool says.
 */
message: string, 
/**
 * What to do about it.
 */
fix?: string | null, 
/**
 * Why it matters.
 */
why?: string | null, 
/**
 * It counts wherever it is, not only on lines the change touched.
 */
anywhere?: boolean, };

export type Level = "hint" | "flag" | "gate";

export type Item = { 
/**
 * What is wrong.
 */
what: string, 
/**
 * Why.
 */
why: string, 
/**
 * What to do about it.
 */
fix: string, };

export type Red = { 
/**
 * What it comes to.
 */
verdict: Verdict, 
/**
 * The change's test files the check reads.
 */
files?: Array<string>, 
/**
 * The tests that failed on the base and pass here (red), or that pass on both (not red).
 */
tests?: Array<string>, 
/**
 * Why it did not run.
 */
why?: string | null, 
/**
 * The change is a fix this does not prove.
 */
blocks?: boolean, };

export type Verdict = "red" | "unbuilt" | "base_fails" | "not_red" | "new" | "did_not_run";

export const UNSHOWN_HEAD = "What this proof does not show";

export const RED_NEXT = "change a test so it fails without the fix; when the change fixes no bug, its pull request title does not start with fix: (nor, before there is one, any of its commits)";

export const DID_NOT_RUN_FIX = "make the check run on the base commit";

export const ASKED_STANDS: Record<AskedStanding, string> = { shown: "shown", waits: "waits for your look", weak: "weak", nothing: "nothing shows this" };
