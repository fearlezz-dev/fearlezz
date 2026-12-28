//! Review on the proof host: a person's verdict on each picture, an admin's accept of a head's
//! weakenings, and where review of a head stands. The host derives a head's review from its CI
//! runs, the work's verdicts and the head's accept, shows it on the work's page and writes it to
//! GitHub as its check run and pull request comment, so the page and GitHub say one thing.
//!
//! A verdict follows the picture, not the run: it is kept by check, picture name and content, so
//! a picture that did not change keeps its verdict across pushes and runs of the same work.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::early::Early;
use crate::events::{Run, RunCheck, RunState, Source, Turn};
use crate::floor::{Part, Weakening};
use crate::look::{Item, Look};
use crate::media::Marks;
use crate::notes::{Note, NoteState};
use crate::{Check, Proof, Ran, short};

/// What a person may do on a repository, as GitHub's collaborator permission says it. Which
/// act needs which role is the host's one rule (`Act` in its `say.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Read, or nothing.
    #[serde(rename = "read")]
    Less,
    /// Write or maintain.
    Write,
    /// Admin.
    Admin,
}

impl Role {
    /// The role GitHub's `permission` field names: `admin`, `write`, or anything less. It reads
    /// back what `word` wrote.
    pub fn of(permission: &str) -> Role {
        match permission {
            "admin" => Role::Admin,
            "write" => Role::Write,
            _ => Role::Less,
        }
    }

    /// The role's word, as GitHub says it: `admin`, `write` or `read`.
    pub fn word(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Write => "write",
            Role::Less => "read",
        }
    }
}

/// Who looks at a work's page, as the host answers `GET /api/v2/viewer/<owner>/<name>`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(untagged)]
pub enum Viewer {
    /// A signed in person, and what GitHub lets them do on the repository.
    Signed {
        /// Their GitHub login.
        login: String,
        /// Their role on the repository.
        role: Role,
    },
    /// Nobody signed in.
    Out {
        /// Always null.
        login: (),
    },
}

/// A person's word that one picture looks right, as its content was when they gave it. What
/// should change is never a verdict: it is an open note on the picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "PictureVerdict"))]
pub struct Verdict {
    /// The check that took the picture.
    pub check: String,
    /// The picture's name in its look.
    pub picture: String,
    /// What the picture showed, as [`key`] names it.
    pub key: String,
    /// Their GitHub login.
    pub by: String,
    /// When, in seconds since the epoch.
    pub at: f64,
    /// The run they gave it on.
    pub run: String,
    /// The commit that run proved.
    pub head: String,
}

/// An admin's accept of exactly the weakenings of one head their proof showed. A CI run of that
/// head asks for it before it judges what it weakens, and passes when it covers that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Accept {
    /// The commit it accepts the weakenings of.
    pub head: String,
    /// What it accepts, as the proof it was given on showed it.
    pub weakened: Vec<Weakening>,
    /// Their GitHub login.
    pub by: String,
    /// When, in seconds since the epoch.
    pub at: f64,
}

impl Accept {
    /// Whether it accepts exactly `weakened` at `head`: nothing more, nothing less. It compares
    /// each part and the ways it weakened, in any order, never the part as it was and is now:
    /// that TOML is how a reader sees the change, and rendering it otherwise accepts nothing new.
    pub fn covers(&self, head: &str, weakened: &[Weakening]) -> bool {
        fn sorted(w: &[Weakening]) -> Vec<(&Part, Vec<&str>)> {
            let mut w: Vec<_> = w.iter().map(accepted_as).collect();
            w.sort();
            w.dedup();
            w
        }
        self.head == head && sorted(&self.weakened) == sorted(weakened)
    }
}

/// What an accept of `w` is of: its part, and the ways it weakened in one order.
fn accepted_as(w: &Weakening) -> (&Part, Vec<&str>) {
    let mut hows: Vec<&str> = w.hows.iter().map(String::as_str).collect();
    hows.sort_unstable();
    hows.dedup();
    (&w.part, hows)
}

/// Where review of a head stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ReviewState"))]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// No CI run of the head has opened yet.
    Ci,
    /// No CI ran for the head, and GitHub says it conflicts with its base: it cannot build the
    /// merge commit, so it runs no pull request workflow until a push resolves it.
    Conflict,
    /// A CI run of the head is running.
    Running,
    /// The proof of the head failed: a check, or what it weakens while no admin accepted it.
    Failed,
    /// A CI job of the head has no proof: every run of it ended without one.
    Cancelled,
    /// An open note says what should change: the agent has notes to act on.
    NeedsChange,
    /// A picture waits for a look.
    Waits,
    /// Every picture to look at looks right and every weakening is accepted.
    Approved,
}

/// Where one picture stands in review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "PictureStanding"))]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// Not looked at yet: no open note on it, and no looks right verdict on its content.
    Waits,
    /// An open note on it says what should change.
    NeedsChange,
    /// A person said its content looks right.
    LooksRight,
}

/// One picture of the head's runs a person looks at: changed, new, gone, timing or unreadable,
/// and not flaky.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ReviewPicture"))]
pub struct Picture {
    /// The check that took it.
    pub check: String,
    /// Its name in its look.
    pub name: String,
    /// What it shows, as [`key`] names it.
    pub key: String,
    /// Where it stands: an open note on it outweighs a looks right verdict.
    pub standing: Standing,
    /// The looks right verdict on it, when someone gave one on this content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// What a person said about what it showed before it changed, so it shows for a look
    /// again; none when nothing was said about other content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_since: Option<ChangedSince>,
    /// Its verdict holds only because its check read the same inputs as when the verdict was
    /// given, while the picture itself differs: the check gives other pictures for the same
    /// code. Shown, never waited on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unstable: bool,
    /// Its verdict is an early yes ([`Early`]): given on a local run that showed exactly this,
    /// which CI then took itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub early: bool,
}

/// What a person said about what a picture showed before: it changed since. The verdict and
/// the notes stay as they were; a person says looks right again, or resolves the notes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ChangedSince {
    /// The newest looks right verdict on what it showed before, when none is on what it shows
    /// now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    /// The ids of its open notes made on what it showed before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Where review of one head stands, and what waits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Review {
    /// The commit it is of.
    pub head: String,
    /// Where it stands.
    pub state: State,
    /// Every picture to look at, in the order of its runs and looks.
    pub pictures: Vec<Picture>,
    /// What the head weakens, as its proofs show it: it fails the proof until an admin accepts
    /// it, and the accept runs the proof job again.
    pub weakened: Vec<Weakening>,
    /// The id of the run an accept is of: the newest done one that weakens something and has the
    /// word on the head ([`Word::Current`]). None when there is no such run: then nothing is offered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_accept: Option<String>,
    /// The accept of exactly those weakenings, once an admin gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<Accept>,
    /// Whether its proof failed for more than what it weakens: a check failed, so its head needs
    /// a push whatever an admin says of the weakening.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub broken: bool,
    /// The work's open notes on pictures the head asks a person to look at, oldest first: they
    /// follow the work, not the head, and one whose picture the head does not show lapses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// Where the preview deploy of the head lives, as its proof names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    /// What never reached the host, when that is why the review is cancelled.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<Missing>,
    /// The base branch GitHub says the head conflicts with, wherever its proof stands: one that
    /// was approved before its base moved on stays approved, and cannot merge until a push
    /// resolves it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<String>,
    /// Whether its pull request is a draft, wherever its proof stands: GitHub merges none, so
    /// nobody is asked to merge it until it is ready for review.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub draft: bool,
    /// Why it has not settled though GitHub says nothing more of its CI will come.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuck: Option<Stuck>,
    /// Where merging it stands, once it is approved, no draft and GitHub says it merges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merging: Option<Merging>,
    /// That a merge a person asked for was withdrawn before GitHub made it, and why, in plain
    /// words, wherever the proof stands since; none once a person asked again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_withdrawn: Option<String>,
    /// Where it stands in one line, as [`Review::title_for`] says it to each role; empty in a
    /// review stored before the host sent it, until [`Review::titled`].
    #[serde(default)]
    pub title: Title,
}

/// What a head asks of a person, in the order a page shows them. Anything its agent or its CI
/// has to do first (a failed check, an open note, a run still going) asks nobody.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum AskKind {
    /// Merge it: it is proven, every picture looks right and GitHub can merge it.
    Merge,
    /// Look at its changed pictures.
    Look,
    /// Accept that it proves less than its base requires, or not.
    Accept,
    /// Look into why its review does not settle, since the host's own sweep could not.
    Stuck,
    /// Resolve its conflict with its base: no CI proves it, or nobody can merge it, until then.
    Conflict,
}

impl AskKind {
    /// The role a person needs to do what it asks.
    pub fn needs(self) -> Role {
        match self {
            AskKind::Accept => Role::Admin,
            AskKind::Merge | AskKind::Look | AskKind::Stuck | AskKind::Conflict => Role::Write,
        }
    }
}

/// One thing a head asks of a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// What it asks.
    pub kind: AskKind,
    /// What it asks, in a few plain words.
    pub words: String,
}

/// Where merging an approved head stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Merging {
    /// A person may merge it.
    Ready {},
    /// A person asked for the merge, and GitHub did not say yet that it merged.
    Asked {},
    /// GitHub merged it.
    Merged {},
    /// GitHub would not merge it. A person may ask again.
    Refused {
        /// Why, in plain words.
        why: String,
    },
}

/// What GitHub last said of whether a pull request merges into its base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Merges<'a> {
    /// It does.
    Cleanly,
    /// It conflicts with this base branch.
    Conflicts(&'a str),
    /// GitHub has not said yet.
    Unknown,
}

/// How long after GitHub said the head's CI ended a review that has not settled counts as
/// stuck, in seconds: the time the host's own writes may take to land.
pub const STUCK_GRACE: f64 = 120.0;

/// The longest the sweep waits between two looks at a work whose review waits on CI, in
/// seconds (the host's `reconcile.rs`).
pub const SWEEP: f64 = 600.0;

/// A review that has not settled though GitHub says its CI ended: what Check again reads again
/// from GitHub, and what a person may need to act on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Stuck {
    /// Why.
    pub cause: StuckCause,
    /// When GitHub said the head's last attempt ended, in seconds since the epoch.
    pub since: f64,
    /// The cause in one plain sentence.
    pub said: String,
}

/// Why a review is stuck.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StuckCause {
    /// It still says CI is proving, while GitHub says every attempt of the head ended: a run
    /// never said done, and no job the host knows closed it.
    Proving,
    /// It says the proof was cancelled, while GitHub says every job of the head passed: the proof
    /// never reached the host.
    Cancelled,
}

impl Stuck {
    fn of(cause: StuckCause, since: f64) -> Stuck {
        let said = match cause {
            StuckCause::Proving => {
                "Review still says CI is proving, though GitHub says the proof workflow ended"
            }
            StuckCause::Cancelled => {
                "Review says the proof was cancelled, though GitHub says every job passed"
            }
        };
        Stuck {
            cause,
            since,
            said: said.to_owned(),
        }
    }

    /// Whether it is past the grace at `now`, so a page says it is stuck.
    pub fn shown(&self, now: f64) -> bool {
        now - self.since >= STUCK_GRACE
    }

    /// Whether at `now` the sweep must have looked at it again since it got stuck and left it
    /// stuck: only then does it need a person.
    pub fn past_sweep(&self, now: f64) -> bool {
        now - self.since >= STUCK_GRACE + SWEEP
    }
}

/// Whether review that stands at `state` is stuck, from what GitHub said of the head's
/// attempts and jobs: it waits on CI though every attempt ended, or it says cancelled though
/// every job of the newest attempts passed. `running` is whether a run of the head still says
/// it runs, the one way it waits on CI after every attempt ended.
fn stuck(state: State, actions: &Actions, running: bool, unopened_going: bool) -> Option<Stuck> {
    let attempts = &actions.attempts;
    if attempts.is_empty()
        || attempts
            .iter()
            .any(|a| !actions.ended((a.run_id, a.run_attempt)))
    {
        return None;
    }
    let since = attempts.iter().filter_map(|a| a.heard).reduce(f64::max)?;
    match state {
        State::Running if running && !unopened_going => Some(Stuck::of(StuckCause::Proving, since)),
        State::Cancelled => {
            // The newest attempt of each workflow run, and its jobs.
            let newest: Vec<(u64, u32)> = attempts
                .iter()
                .map(|a| (a.run_id, a.run_attempt))
                .filter(|(run, attempt)| {
                    !attempts
                        .iter()
                        .any(|b| b.run_id == *run && b.run_attempt > *attempt)
                })
                .collect();
            let jobs: Vec<&ActionsJob> = actions
                .jobs
                .iter()
                .filter(|j| newest.contains(&(j.run_id, j.run_attempt)))
                .collect();
            let said = |j: &&ActionsJob, words: &[&str]| {
                j.conclusion.as_deref().is_some_and(|c| words.contains(&c))
            };
            let passed = jobs.iter().any(|j| said(j, &["success"]))
                && jobs.iter().all(|j| said(j, &["success", "skipped"]));
            passed.then(|| Stuck::of(StuckCause::Cancelled, since))
        }
        _ => None,
    }
}

/// Where review of a head stands in one line, said to a person of each role, so a page shows
/// the line its viewer can act on without wording it again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ReviewTitle"))]
pub struct Title {
    /// To someone who may only read: signed out, through a share link, or read access. GitHub's
    /// check run and comment say this one.
    pub read: String,
    /// To someone with write access, who gives verdicts.
    pub write: String,
    /// To an admin, who also accepts weakenings.
    pub admin: String,
}

/// A CI job that waits for a runner, before Fearlezz in it opens a run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Job {
    /// Its name, as its workflow names it.
    pub name: String,
    /// The commit it will prove.
    pub head: String,
    /// Its page on GitHub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Since when it waits, in seconds since the epoch.
    pub since: f64,
}

/// What a picture or text shows, as a verdict follows it: the SHA-256 of its own file (its
/// after), from `sha`, the SHA-256 of a file of the run by its path; a gone one is the one it
/// was (`gone:<before>`). Only the picture a person saw counts, so a base drawn again keeps it;
/// whether another picture looks the same as it is what a run's CLI compares ([`Since`]).
/// None while a file it names is not known.
pub fn key(item: &Item, sha: impl Fn(&str) -> Option<String>) -> Option<String> {
    match (&item.after, &item.before) {
        (Some(after), _) => sha(after),
        (None, Some(before)) => Some(format!("gone:{}", sha(before)?)),
        (None, None) => None,
    }
}

/// What a run's CLI found comparing each picture of a check with pictures a person said
/// something about ([`approved`]): by picture name, the key of each and whether the picture
/// looks the same as it now, by the one comparison the CLI and the page share (a film that only
/// changed its timing does not).
pub type Since = BTreeMap<String, BTreeMap<String, bool>>;

/// The pictures a person said something about, which a run compares its own with: by check
/// and picture name, the key of the newest looks right on it and of the picture each open
/// note was made on, each with what its check said happened in that film (its marks), which
/// a film is timed from.
pub type Approved = BTreeMap<String, BTreeMap<String, BTreeMap<String, Option<Marks>>>>;

/// The pictures of `runs` (every run known) a person said something about, which a new run
/// compares its own with: the newest looks right on each picture, and the picture each open
/// note was made on.
pub fn approved(runs: &[ProvenRun], verdicts: &[Verdict], notes: &[Note]) -> Approved {
    let mut approved = Approved::new();
    let mut newest: BTreeMap<(&str, &str), &Verdict> = BTreeMap::new();
    for v in verdicts {
        let at = newest.entry((&v.check, &v.picture)).or_insert(v);
        if v.at > at.at {
            *at = v;
        }
    }
    let mut add = |check: &str, name: &str, key: &str, run: &str| {
        let marks = item_in(runs, run, check, name).and_then(|i| i.marks.clone());
        let known = approved
            .entry(check.to_owned())
            .or_default()
            .entry(name.to_owned())
            .or_default()
            .entry(key.to_owned())
            .or_default();
        if known.is_none() {
            *known = marks;
        }
    };
    for ((check, name), v) in newest {
        add(check, name, &v.key, &v.run);
    }
    for n in notes.iter().filter(|n| n.state == NoteState::Open) {
        for picture in n.pictures() {
            if let Some(key) = key_in(runs, &n.run, &n.check, picture) {
                add(&n.check, picture, key, &n.run);
            }
        }
    }
    approved
}

/// Picture `name` of `check` as run `id` showed it, when that run is among `runs`.
fn item_in<'a>(runs: &'a [ProvenRun], id: &str, check: &str, name: &str) -> Option<&'a Item> {
    let (run, _) = runs.iter().find(|(run, _)| run.id == id)?;
    let check = run.checks.iter().find(|c| c.id == check)?;
    check.look.as_ref()?.items.iter().find(|i| i.name == name)
}

/// Why what was said about another look of a picture still holds for it now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Alike {
    /// It shows the same: the same file, or one its run's CLI found the same.
    Shows,
    /// It shows something else, but its check read the same inputs on the same platform as in
    /// the run it was said on, so nothing a change did made it differ.
    SameInputs,
}

/// Whether picture `name` of `check` (in a run of `runs`, every run known), now `key`, holds
/// what was said about the picture of key `then` that run `run` showed, and why. None when
/// it shows something else on other inputs, or the run said on or its inputs are not known.
fn alike(
    runs: &[ProvenRun],
    (check, name, key): (&RunCheck, &str, &str),
    (then, run): (&str, &str),
) -> Option<Alike> {
    let compared = check.since.get(name).and_then(|s| s.get(then)).copied();
    if then == key || compared == Some(true) {
        return Some(Alike::Shows);
    }
    let inputs = |c: &RunCheck| {
        let entry = c.entry.as_ref()?;
        Some((entry.platform.clone(), entry.key.clone()?))
    };
    let (said, _) = runs.iter().find(|(r, _)| r.id == run)?;
    let was = said.checks.iter().find(|c| c.id == check.id)?;
    (inputs(check)? == inputs(was)?).then_some(Alike::SameInputs)
}

/// The content key `check` gave picture `name` in run `id`, when that run is among `runs`.
fn key_in<'a>(runs: &'a [ProvenRun], id: &str, check: &str, name: &str) -> Option<&'a String> {
    let (run, _) = runs.iter().find(|(run, _)| run.id == id)?;
    run.checks.iter().find(|c| c.id == check)?.keys.get(name)
}

/// What was said about another look of picture `name` of `check` (`run_check` its check in the
/// run shown), whose content is now `key`: the newest looks right verdict on a picture that
/// does not look alike (unless one is on a picture alike), and the open notes made on a run
/// whose picture does not look alike. A note whose run is not known says nothing.
fn changed_since(
    runs: &[ProvenRun],
    (run_check, name, key): (&RunCheck, &str, &str),
    verdicts: &[Verdict],
    verdict: Option<&Verdict>,
    open: &[&Note],
) -> Option<ChangedSince> {
    let check = run_check.id.as_str();
    let now = (run_check, name, key);
    let verdict = match verdict {
        Some(_) => None,
        None => verdicts
            .iter()
            .filter(|v| v.check == check && v.picture == name)
            .max_by(|a, b| a.at.total_cmp(&b.at))
            .filter(|v| alike(runs, now, (&v.key, &v.run)).is_none())
            .cloned(),
    };
    let notes: Vec<String> = open
        .iter()
        .filter(|n| n.on(check, name))
        .filter(|n| {
            key_in(runs, &n.run, check, name)
                .is_some_and(|then| alike(runs, now, (then, &n.run)).is_none())
        })
        .map(|n| n.id.clone())
        .collect();
    (verdict.is_some() || !notes.is_empty()).then_some(ChangedSince { verdict, notes })
}

/// Each picture or text of the live runs a person looks at, once per content, with its
/// verdict, where it stands and what was said about it before it changed (`runs` are every run
/// known, to find what an open note was made on). A picture without a verdict and without an open
/// note takes an early yes that counts for each live run showing it.
fn looked_at(
    live: &[&ProvenRun],
    runs: &[ProvenRun],
    verdicts: &[Verdict],
    early: &[Early],
    open: &[&Note],
) -> Vec<Picture> {
    let mut pictures: Vec<Picture> = Vec::new();
    for (run, _) in live {
        for check in &run.checks {
            let Some(look) = &check.look else { continue };
            // A film found to vary by itself asks nobody, but what a person asked for on it stays.
            let noted = |i: &Item| open.iter().any(|n| n.on(&check.id, &i.name));
            for item in look
                .items
                .iter()
                .filter(|i| i.to_look_at() || i.varies_by_itself() && noted(i))
            {
                let Some(key) = check.keys.get(&item.name) else {
                    continue;
                };
                if pictures
                    .iter()
                    .any(|p| p.check == check.id && p.name == item.name && &p.key == key)
                {
                    continue;
                }
                // The newest looks right on a picture that looks alike; unstable when each
                // holds only by the inputs.
                let now = (check, item.name.as_str(), key.as_str());
                let holding: Vec<(&Verdict, Alike)> = verdicts
                    .iter()
                    .filter(|v| v.check == check.id && v.picture == item.name)
                    .filter_map(|v| Some((v, alike(runs, now, (&v.key, &v.run))?)))
                    .collect();
                let unstable =
                    !holding.is_empty() && holding.iter().all(|(_, why)| *why == Alike::SameInputs);
                let verdict = holding
                    .iter()
                    .map(|(v, _)| *v)
                    .max_by(|a, b| a.at.total_cmp(&b.at))
                    .cloned();
                let noted = noted(item);
                // Another run may show the same after and not what the early yes was about: its
                // before may be another. It counts only where it counts for each of them.
                let yes = early
                    .iter()
                    .filter(|_| verdict.is_none() && !noted)
                    .find(|yes| {
                        live.iter()
                            .filter(|(run, _)| shows(run, now))
                            .all(|(run, _)| yes.counts(&run.id, (&check.id, &item.name, key)))
                    });
                let early = yes.is_some();
                let verdict = verdict.or_else(|| yes.map(Early::verdict));
                let standing = match (noted, &verdict) {
                    (true, _) => Standing::NeedsChange,
                    (false, Some(_)) => Standing::LooksRight,
                    (false, None) => Standing::Waits,
                };
                let changed_since = changed_since(
                    runs,
                    (check, &item.name, key),
                    verdicts,
                    verdict.as_ref(),
                    open,
                );
                pictures.push(Picture {
                    check: check.id.clone(),
                    name: item.name.clone(),
                    key: key.clone(),
                    standing,
                    verdict,
                    changed_since,
                    unstable,
                    early,
                });
            }
        }
    }
    pictures
}

/// Whether `run` shows the picture `name` of `check` with the content `key`, to be looked at.
fn shows(run: &Run, (check, name, key): (&RunCheck, &str, &str)) -> bool {
    run.checks.iter().filter(|c| c.id == check.id).any(|c| {
        c.keys.get(name).is_some_and(|k| k == key)
            && c.look
                .as_ref()
                .is_some_and(|l| l.items.iter().any(|i| i.name == name && i.to_look_at()))
    })
}

/// What GitHub told the host of a head's CI: GitHub Actions through its webhooks, and whether
/// its pull request merges, which the host asks once no CI came.
#[derive(Clone, Debug, Default)]
pub struct Actions {
    /// The display name GitHub gives each run's job, by run id (see [`Leg`]).
    pub legs: BTreeMap<String, String>,
    /// The head's attempts of the repository's proof workflows, as GitHub's `workflow_run`
    /// webhook said them or GitHub answered the host's schedule: one still going keeps the
    /// review waiting, and one that ended ends the legs its plan made.
    pub attempts: Vec<Attempt>,
    /// The head's jobs, as GitHub's `workflow_job` webhook named them, which name the job of a
    /// leg without its proof.
    pub jobs: Vec<ActionsJob>,
    /// The base branch GitHub said the head's pull request conflicts with, so it starts no pull
    /// request workflow for it from then on.
    pub conflict: Option<String>,
    /// Whether GitHub said the head's pull request is a draft.
    pub draft: bool,
}

/// One attempt of a workflow run of a proof workflow.
#[derive(Clone, Debug, PartialEq)]
pub struct Attempt {
    /// The workflow run (`GITHUB_RUN_ID`).
    pub run_id: u64,
    /// The attempt, 1 until it is run again.
    pub run_attempt: u32,
    /// Whether it completed, however it ended (passed, failed, cancelled or skipped).
    pub ended: bool,
    /// When the host last heard where it stands, in seconds since the epoch: for one that
    /// ended, about when it ended. None for one heard before the host kept it.
    pub heard: Option<f64>,
}

/// One Actions job of a workflow run attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionsJob {
    /// GitHub's id of the job, which `POST /actions/jobs/<id>/rerun` takes.
    pub id: u64,
    /// The workflow run it is a job of.
    pub run_id: u64,
    /// The attempt it is a job of.
    pub run_attempt: u32,
    /// Its display name (`leg macos`, `proof (macos-latest)`).
    pub name: String,
    /// How it ended (`success`, `failure`, `cancelled`), once it completed.
    pub conclusion: Option<String>,
}

/// A leg of the head's proof that has no proof though nothing more of it can come, with why:
/// the one list the title, the summary and the page say it from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ReviewMissing"))]
#[serde(tag = "cause", rename_all = "snake_case")]
pub enum Missing {
    /// A leg whose every run ended without saying done: its job was cancelled, or its stream
    /// stopped when the host refused a step.
    Ended {
        /// The leg's id, as a split proof's plan names it (`macos`).
        leg: Option<String>,
        /// Its job, when the attempt has one job that is it.
        job: Option<LegJob>,
    },
    /// A leg a plan made that opened no run before its attempt completed: its job never
    /// reached the host.
    Unopened {
        /// The leg's id, as the plan names it (`macos`).
        leg: String,
        /// Its job, when the attempt has one job that names it.
        job: Option<LegJob>,
    },
    /// No run of the head reached the host before an attempt of the proof workflow completed.
    Workflow {
        /// The workflow run (`GITHUB_RUN_ID`).
        run_id: u64,
        /// Its newest attempt that completed.
        run_attempt: u32,
    },
}

/// The Actions job of a leg, as the page links it and a person runs it again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LegJob {
    /// GitHub's id of the job.
    pub id: u64,
    /// Its display name (`leg macos`).
    pub name: String,
}

impl Missing {
    /// Its line in the check run's summary.
    fn line(&self) -> String {
        let (leg, job, why) = match self {
            Missing::Workflow {
                run_id,
                run_attempt,
            } => {
                return format!(
                    "- the proof workflow, run {run_id} attempt {run_attempt}: no run of the \
                     head reached the host"
                );
            }
            Missing::Ended { leg, job } => (leg.as_deref(), job, "ended without its proof"),
            Missing::Unopened { leg, job } => (Some(leg.as_str()), job, "never reached the host"),
        };
        match (leg, job) {
            (Some(leg), Some(job)) => format!("- `{leg}`, job \"{}\": {why}", job.name),
            (Some(leg), None) => format!("- `{leg}`: {why}"),
            (None, Some(job)) => format!("- job \"{}\": {why}", job.name),
            (None, None) => format!("- a CI job: {why}"),
        }
    }
}

/// Whether job `name` names leg `leg`: the leg alone, or one word of it (`leg macos`,
/// `leg (macos, macos-latest)`).
fn names_leg(name: &str, leg: &str) -> bool {
    name == leg
        || name
            .split(|c: char| c.is_whitespace() || "(),".contains(c))
            .any(|word| word == leg)
}

impl Actions {
    /// The one job of attempt (`run_id`, `run_attempt`) that `is` the leg: the one place a
    /// GitHub job is matched to a leg. None when no job, or several, match.
    fn job(&self, (run_id, run_attempt): (u64, u32), is: impl Fn(&str) -> bool) -> Option<LegJob> {
        let mut matching = self
            .jobs
            .iter()
            .filter(|j| j.run_id == run_id && j.run_attempt == run_attempt && is(&j.name));
        match (matching.next(), matching.next()) {
            (Some(job), None) => Some(LegJob {
                id: job.id,
                name: job.name.clone(),
            }),
            _ => None,
        }
    }

    /// The job of `leg` in attempt `attempt`.
    fn job_of(&self, leg: &Leg<'_>, attempt: (u64, u32)) -> Option<LegJob> {
        match leg {
            // A leg named alone may be the gate's job too (the leg `proof` of a project without
            // platforms): a job that names it among other words is the leg's.
            Leg::Planned(id) => self
                .job(attempt, |name| name != *id && names_leg(name, id))
                .or_else(|| self.job(attempt, |name| name == *id)),
            Leg::Named { name, .. } => self.job(attempt, |n| n == *name),
            Leg::Gate | Leg::Unknown { .. } => None,
        }
    }

    /// Whether attempt `attempt` ended: GitHub said it completed, or a newer attempt of its
    /// workflow run is known, since GitHub runs a workflow again only once its attempt ended.
    /// An attempt that waits for a person to approve it is said only `requested`, and approving
    /// it runs the next attempt, so no `completed` ever comes for it.
    fn ended(&self, (run_id, run_attempt): (u64, u32)) -> bool {
        self.attempts.iter().any(|a| {
            a.run_id == run_id
                && (a.run_attempt > run_attempt || a.run_attempt == run_attempt && a.ended)
        })
    }

    /// Whether an attempt of a proof workflow of the head has not ended.
    fn going(&self) -> bool {
        let mut attempts = self.attempts.iter();
        attempts.any(|a| !self.ended((a.run_id, a.run_attempt)))
    }
}

/// Whether `run` is the gate of a split proof.
fn is_gate(run: &Run) -> bool {
    matches!(run.source, Source::Ci { gate: true, .. })
}

/// The job of a CI run.
fn job_of(run: &Run) -> Option<&str> {
    match &run.source {
        Source::Ci { job, .. } => Some(job),
        Source::Local { .. } => None,
    }
}

/// The turn GitHub's token gave a CI run.
fn turn_of(run: &Run) -> Option<&Turn> {
    match &run.source {
        Source::Ci { turn, .. } => turn.as_ref(),
        Source::Local { .. } => None,
    }
}

/// The workflow run of a CI run.
fn workflow_run(run: &Run) -> Option<u64> {
    attempt_of(run).map(|(id, _)| id)
}

/// The workflow run and attempt of a CI run.
fn attempt_of(run: &Run) -> Option<(u64, u32)> {
    match &run.source {
        Source::Ci {
            run_id,
            run_attempt,
            ..
        } => Some((*run_id, *run_attempt)),
        Source::Local { .. } => None,
    }
}

/// Each leg of `head`, with its newest run, and its newest run that did not end without its
/// proof, if it has one. `runs` are newest first.
fn legs<'a>(
    head: &str,
    runs: &'a [ProvenRun],
    actions: &'a Actions,
) -> Vec<(Leg<'a>, &'a Run, Option<&'a ProvenRun>)> {
    let mut seen: Vec<(Leg<'_>, &Run, Option<&ProvenRun>)> = Vec::new();
    for entry in runs {
        let Some(leg) = Leg::of(&entry.0, head, &actions.legs) else {
            continue;
        };
        let counts = (entry.0.state != RunState::Cancelled).then_some(entry);
        match seen.iter_mut().find(|(l, ..)| *l == leg) {
            Some((_, _, chosen)) => *chosen = chosen.or(counts),
            None => seen.push((leg, &entry.0, counts)),
        }
    }
    seen
}

/// Each leg a plan of `head` made that is not among `seen`, its [`legs`], since it has not opened
/// a run, with the newest attempt that planned it and whether every attempt that did ended.
fn unopened<'a>(
    head: &str,
    runs: &'a [ProvenRun],
    actions: &Actions,
    seen: &[(Leg<'_>, &Run, Option<&ProvenRun>)],
) -> Vec<(&'a str, (u64, u32), bool)> {
    // The plans that count: the newest attempt of each workflow run of the head, since running
    // it again plans anew and may leave out a leg whose pass it reuses. A leg's run and the
    // gate's name the plan, the gate's also when it is empty.
    let mut plans: Vec<((u64, u32), &[String])> = Vec::new();
    for (run, _) in runs.iter().filter(|(run, _)| run.head == head) {
        let (
            Some(attempt),
            Source::Ci {
                planned, leg, gate, ..
            },
        ) = (attempt_of(run), &run.source)
        else {
            continue;
        };
        if leg.is_none() && !gate {
            continue;
        }
        match plans.iter_mut().find(|((id, _), _)| *id == attempt.0) {
            Some(plan) if plan.0.1 < attempt.1 => *plan = (attempt, planned),
            Some(_) => {}
            None => plans.push((attempt, planned)),
        }
    }
    let mut unopened: Vec<(&str, (u64, u32), bool)> = Vec::new();
    for (attempt, planned) in plans {
        let ended = actions.ended(attempt);
        for leg in planned {
            if seen.iter().any(|(l, ..)| *l == Leg::Planned(leg)) {
                continue;
            }
            match unopened.iter_mut().find(|(l, ..)| l == leg) {
                Some((_, newest, all_ended)) => {
                    *all_ended &= ended;
                    *newest = (*newest).max(attempt);
                }
                None => unopened.push((leg, attempt, ended)),
            }
        }
    }
    unopened
}

/// What CI showed of a head: what a part of what was asked is looked up in.
#[derive(Clone, Debug, Default)]
pub struct Evidence<'a> {
    /// The entry of each check, a check on several platforms once for each.
    pub checks: Vec<&'a Check>,
    /// Its pictures compared with the base commit.
    pub looks: Vec<&'a Look>,
    /// The checks that may still come out otherwise: those of a run still going, since a check's
    /// entry comes before red before green judged it, and every one while CI goes on and a leg
    /// gave no proof yet (it opened no run, or stopped), since nothing says which it takes.
    pub pending: Vec<&'a str>,
    /// The checks a leg ended without proving, though another may have: those its newest run
    /// listed, or every one when it opened no run, since nothing says which it takes. None once a
    /// gate that finished after it speaks for them.
    pub lost: Vec<&'a str>,
}

/// What CI showed of `head`: the checks and looks of the newest run of each leg that did not end
/// without its proof, as [`review`] takes them, and the checks the newest finished gate adds. Only
/// the gate holds a pass its plan reused, or one a leg that ran again with fewer checks no longer
/// has, so it keeps speaking for each check, on each platform, that no leg took up again after it.
/// It holds no looks: those stay with the legs that took them.
#[must_use]
pub fn evidence<'a>(head: &str, runs: &'a [ProvenRun], actions: &'a Actions) -> Evidence<'a> {
    let at = |run: &Run| runs.iter().position(|(r, _)| r.id == run.id);
    let seen = legs(head, runs, actions);
    let unopened = unopened(head, runs, actions, &seen);
    let goes_on = actions.going()
        || unopened.iter().any(|(.., ended)| !ended)
        || (seen.iter().filter_map(|(.., chosen)| *chosen))
            .any(|(run, _)| run.state == RunState::Running);
    let stopped = |(leg, _, chosen): &(Leg<'_>, &Run, Option<&ProvenRun>)| {
        *leg != Leg::Gate && chosen.is_none()
    };
    let waiting = goes_on && (!unopened.is_empty() || seen.iter().any(stopped));
    let gone: Vec<&Run> = (seen.iter().filter(|leg| !goes_on && stopped(leg)))
        .map(|(_, newest, _)| *newest)
        .collect();
    let proving: Vec<(Leg<'_>, &Run)> = seen
        .into_iter()
        .filter_map(|(leg, _, chosen)| Some((leg, &chosen?.0)))
        .filter(|(_, run)| !is_gate(run))
        .collect();
    let gate = runs
        .iter()
        .find(|(run, _)| run.head == head && is_gate(run) && run.state == RunState::Done);
    // Each check a leg took up again after the gate, with the entry that says its platform: its
    // own, or, while it runs, the one an earlier run of the leg gave it. None says nothing of it.
    let mut again: Vec<(&str, Option<&Check>)> = Vec::new();
    for (leg, run) in &proving {
        if gate.is_none_or(|(gate, _)| at(run) > at(gate)) {
            continue;
        }
        for check in &run.checks {
            let before = || {
                runs.iter()
                    .filter(|(r, _)| Leg::of(r, head, &actions.legs).as_ref() == Some(leg))
                    .flat_map(|(r, _)| &r.checks)
                    .filter(|c| c.id == check.id)
                    .find_map(|c| c.entry.as_ref())
            };
            again.push((&check.id, check.entry.as_ref().or_else(before)));
        }
    }
    let added = gate
        .and_then(|(_, proof)| proof.as_ref())
        .into_iter()
        .flat_map(|proof| &proof.checks)
        .filter(|check| {
            !again.iter().any(|(id, entry)| {
                *id == check.id && entry.is_none_or(|e| e.platform == check.platform)
            })
        });
    let own = || proving.iter().flat_map(|(_, run)| &run.checks);
    let checks: Vec<&Check> = own()
        .filter_map(|c| c.entry.as_ref())
        .chain(added)
        .collect();
    let going = proving
        .iter()
        .filter(|(_, run)| run.state == RunState::Running)
        .flat_map(|(_, run)| &run.checks)
        .map(|c| c.id.as_str());
    let any = checks.iter().filter(|_| waiting).map(|c| c.id.as_str());
    let pending: BTreeSet<&str> = going.chain(any).collect();
    let never = !goes_on
        && unopened.iter().any(|(_, attempt, _)| {
            gate.is_none_or(|(gate, _)| attempt_of(gate).is_none_or(|a| a < *attempt))
        });
    let lost: BTreeSet<&str> = gone
        .into_iter()
        .filter(|run| gate.is_none_or(|(gate, _)| at(run) < at(gate)))
        .flat_map(|run| &run.checks)
        .map(|c| c.id.as_str())
        .chain(checks.iter().filter(|_| never).map(|c| c.id.as_str()))
        .collect();
    Evidence {
        looks: own().filter_map(|c| c.look.as_ref()).collect(),
        pending: pending.into_iter().collect(),
        lost: lost.into_iter().collect(),
        checks,
    }
}

/// The review of `head` from the work's runs (newest first, each with its proof once done),
/// what GitHub Actions said of their jobs (`actions`), its verdicts, its early yeses, its notes
/// and the head's accept. Only CI runs of the head count, the newest of each leg that did not end without its
/// proof: a workflow run again replaces the legs it ran, every other leg keeps its newest run,
/// and a run again that is cancelled replaces nothing, so the older run's failure and pictures
/// stay in review. While a run or an attempt of a proof workflow of the head is still going,
/// nothing is taken as lost. Once none is, a leg without proof is [`Missing`] and keeps the
/// review from approving: one whose every run was cancelled, one the newest attempt of a
/// workflow run planned that opened no run, or, with no run of the head at all, the proof
/// workflow that ended without reaching the host. A head with no run and no attempt whose pull
/// request GitHub says conflicts with its base is [`State::Conflict`]: no CI will come.
pub fn review(
    head: &str,
    runs: &[(Run, Option<Proof>)],
    actions: &Actions,
    verdicts: &[Verdict],
    early: &[Early],
    notes: &[Note],
    accept: Option<&Accept>,
) -> Review {
    let seen = legs(head, runs, actions);
    let unopened = unopened(head, runs, actions, &seen);
    let live: Vec<&ProvenRun> = seen.iter().filter_map(|(.., chosen)| *chosen).collect();
    let unopened_going = unopened.iter().any(|(.., ended)| !ended);
    let running = live.iter().any(|(run, _)| run.state == RunState::Running);
    let going = unopened_going || actions.going() || running;
    let mut missing: Vec<Missing> = Vec::new();
    if !going {
        for (leg, newest, chosen) in &seen {
            if chosen.is_none() {
                let job = attempt_of(newest).and_then(|a| actions.job_of(leg, a));
                let leg = match leg {
                    Leg::Planned(id) => Some((*id).to_owned()),
                    Leg::Gate | Leg::Named { .. } | Leg::Unknown { .. } => None,
                };
                missing.push(Missing::Ended { leg, job });
            }
        }
        for (leg, attempt, _) in &unopened {
            missing.push(Missing::Unopened {
                leg: (*leg).to_owned(),
                job: actions.job_of(&Leg::Planned(leg), *attempt),
            });
        }
        let workflow = actions
            .attempts
            .iter()
            .map(|a| (a.run_id, a.run_attempt))
            .max();
        if let (true, Some((run_id, run_attempt))) = (seen.is_empty(), workflow) {
            missing.push(Missing::Workflow {
                run_id,
                run_attempt,
            });
        }
    }

    let open: Vec<&Note> = notes.iter().filter(|n| n.is_open()).collect();
    let pictures = looked_at(&live, runs, verdicts, early, &open);
    // An open note holds review on a picture the head asks a person to look at, and on a film
    // that varies by itself: one on a picture renamed, removed or no longer changed lapses, since
    // nothing shows it.
    let open: Vec<&Note> = open
        .into_iter()
        .filter(|n| pictures.iter().any(|p| n.on(&p.check, &p.name)))
        .collect();
    // What the live runs weaken, first as the run to accept reads it, which need not be live: a run
    // of an older workflow run may have opened last. Two runs may read one weakening differently,
    // when the base branch moved between them, and the host holds an accept to exactly what its
    // run weakens.
    let live_weaker = || {
        live.iter()
            .filter_map(|(_, proof)| proof.as_ref())
            .flat_map(|proof| &proof.weakened)
    };
    let to_accept = live_weaker()
        .next()
        .and_then(|_| to_accept(head, runs, &actions.legs));
    let mut weakened: Vec<Weakening> = Vec::new();
    let read_by_it = to_accept.iter().flat_map(|(_, weakened)| *weakened);
    for w in read_by_it.chain(live_weaker()) {
        if !weakened.iter().any(|k| accepted_as(k) == accepted_as(w)) {
            weakened.push(w.clone());
        }
    }
    let to_accept = to_accept.map(|(run, _)| run.id.clone());
    // A proof is a CI run's word, and the preview becomes a link on the page and in the
    // pull request's comment, so only a plain web address is taken.
    let preview = live
        .iter()
        .find_map(|(_, proof)| proof.as_ref()?.preview.clone())
        .filter(|url| web_address(url));
    let accept = accept
        .filter(|a| !weakened.is_empty() && a.covers(head, &weakened))
        .cloned();

    // With a leg missing the gate fails for that leg's checks, which the missing leg already
    // names.
    let judged = || {
        live.iter()
            .filter(|(run, _)| run.state == RunState::Done && (!is_gate(run) || missing.is_empty()))
            .map(|(_, proof)| proof.as_ref())
    };
    let failed = judged().any(|p| p.is_none_or(|p| failed(p, head, accept.as_ref())));
    let broken = judged().any(|p| p.is_none_or(broken));
    // GitHub ran nothing for the head, and says it conflicts: nothing will run until a push. A
    // head CI did run for stands where its proof says, with the conflict beside it.
    let no_ci = seen.is_empty() && actions.attempts.is_empty();
    let state = if no_ci && actions.conflict.is_some() {
        State::Conflict
    } else if seen.is_empty() && missing.is_empty() {
        State::Ci
    } else if going {
        State::Running
    } else if failed {
        State::Failed
    } else if !missing.is_empty() {
        State::Cancelled
    } else if !open.is_empty() {
        State::NeedsChange
    } else if pictures.iter().any(|p| p.standing == Standing::Waits) {
        State::Waits
    } else {
        State::Approved
    };
    Review {
        head: head.to_owned(),
        state,
        pictures,
        weakened,
        to_accept,
        accept,
        broken,
        notes: open.into_iter().cloned().collect(),
        preview,
        stuck: stuck(state, actions, running, unopened_going),
        merging: None,
        merge_withdrawn: None,
        missing,
        conflict: actions.conflict.clone(),
        draft: actions.draft,
        title: Title::default(),
    }
    .titled()
}

/// Whether the proof of a done run of `head` failed, as the host judges it: something to fix, a
/// failed check, or what it weakens unless `accept`, the host's own accept of the head, covers
/// it. The accept a proof names is the run's word, so the host never takes it alone.
pub fn failed(proof: &Proof, head: &str, accept: Option<&Accept>) -> bool {
    let weakened =
        !proof.weakened.is_empty() && accept.is_none_or(|a| !a.covers(head, &proof.weakened));
    weakened || broken(proof)
}

/// Whether `proof` failed for more than what it weakens: something to fix, or a failed check.
fn broken(proof: &Proof) -> bool {
    proof.to_fix() > 0 || proof.checks.iter().any(|c| c.outcome == Ran::Failed)
}

/// Whether `url` is a plain `http://` or `https://` address with a host: nothing that runs
/// script, breaks a line or reads as Markdown.
fn web_address(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    !rest.is_empty()
        && !rest.starts_with('/')
        && !rest
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "\"'<>()[]{}`\\".contains(c))
}

/// A run with its proof once done.
type ProvenRun = (Run, Option<Proof>);

/// Whether a CI run has the word on its head, so what it weakens may be accepted: an accept is of
/// the whole head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// It has: no newer run took its place.
    Current,
    /// A newer run took its place, or it was cancelled.
    Replaced,
    /// Another workflow run proved the head too, and nothing says which of them is newer.
    Unclear,
}

/// Whether CI run `id` has the word on `head`, from the same `runs` (newest first) and `legs`
/// [`review`] reads: no newer run that was not cancelled speaks for the head in its place.
///
/// Within one workflow run the later run is the newer one, since GitHub runs an attempt only once
/// the one before it ended, and the gate after its legs. Of two workflow runs only their signed
/// [`Turn`]s say which is newer, never which opened first: a runner may come late, and running a
/// workflow again proves the merge commit it began with. The newer one speaks for the head whatever
/// its jobs are called, since the base branch may have renamed or split them, and an accept is of
/// the whole head. For the same reason neither has the word when their turns do not say, as of two
/// workflow files or of a run from before the host kept them. Review itself keeps the newest opened
/// run of each job, so a live run may have no word.
pub fn word_of(id: &str, head: &str, runs: &[ProvenRun], legs: &BTreeMap<String, String>) -> Word {
    let mine = runs
        .iter()
        .enumerate()
        .find(|(_, (run, _))| run.id == id && run.state != RunState::Cancelled);
    let Some((at, (run, _))) = mine else {
        return Word::Replaced;
    };
    let Some(leg) = Leg::of(run, head, legs) else {
        return Word::Replaced;
    };
    let mut word = Word::Current;
    for (place, (other, _)) in runs.iter().enumerate() {
        if place == at || other.state == RunState::Cancelled {
            continue;
        }
        let Some(other_leg) = Leg::of(other, head, legs) else {
            continue;
        };
        let newer = if workflow_run(other) == workflow_run(run) {
            Some(place < at && stands_in((&other_leg, other), (&leg, run)))
        } else {
            turn_of(other)
                .zip(turn_of(run))
                .and_then(|(other, mine)| other.after(mine))
        };
        match newer {
            Some(true) => return Word::Replaced,
            Some(false) => {}
            None => word = Word::Unclear,
        }
    }
    word
}

/// Whether the later of these two runs of one workflow run speaks in place of the other. They prove
/// the same leg, or one is the gate of a split proof and the other a leg it is judged over. And
/// while GitHub named the job of only one of two runs of a job, or of neither, two attempts may be
/// the same leg, so they are taken as that.
fn stands_in((leg, run): (&Leg<'_>, &Run), (other_leg, other): (&Leg<'_>, &Run)) -> bool {
    let split = |leg: &Leg<'_>| matches!(leg, Leg::Planned(_) | Leg::Gate);
    let unnamed = |leg: &Leg<'_>| matches!(leg, Leg::Unknown { .. });
    leg == other_leg
        || split(leg) && split(other_leg) && (*leg == Leg::Gate || *other_leg == Leg::Gate)
        || (unnamed(leg) || unnamed(other_leg))
            && job_of(run) == job_of(other)
            && attempt_of(run) != attempt_of(other)
}

/// The run an accept of what `head` weakens is of, and what it weakens: the newest done one that
/// weakens something and has the word.
fn to_accept<'a>(
    head: &str,
    runs: &'a [ProvenRun],
    legs: &BTreeMap<String, String>,
) -> Option<(&'a Run, &'a [Weakening])> {
    runs.iter()
        .filter(|(run, _)| run.state == RunState::Done)
        .filter_map(|(run, proof)| Some((run, proof.as_ref()?.weakened.as_slice())))
        .filter(|(_, weakened)| !weakened.is_empty())
        .find(|(run, _)| word_of(&run.id, head, runs, legs) == Word::Current)
}

/// The leg of a CI job a run proves: the job (`GITHUB_JOB`) with the display name GitHub gives
/// it, which tells the legs of a matrix apart (`proof (macos-latest)`) and stays the same when
/// a workflow runs again. Only GitHub knows that name; the host learns it from the
/// `workflow_job` webhook, by the run's workflow run, attempt and runner. Until it has, the run
/// is a leg of its own, so no newer run replaces it and its pictures never drop out of review.
#[derive(PartialEq)]
enum Leg<'a> {
    /// A leg of a proof Fearlezz split over several jobs, as the run names it.
    Planned(&'a str),
    /// The gate of a split proof: its newest run stands for every attempt.
    Gate,
    Named {
        job: &'a str,
        name: &'a str,
    },
    Unknown {
        run: &'a str,
    },
}

impl<'a> Leg<'a> {
    /// The leg of `run` when it is a CI run of `head`.
    fn of(run: &'a Run, head: &str, legs: &'a BTreeMap<String, String>) -> Option<Leg<'a>> {
        let Source::Ci { job, leg, gate, .. } = &run.source else {
            return None;
        };
        if run.head != head {
            return None;
        }
        Some(match (leg, legs.get(&run.id)) {
            (Some(leg), _) => Leg::Planned(leg),
            (None, _) if *gate => Leg::Gate,
            (None, Some(name)) => Leg::Named { job, name },
            (None, None) => Leg::Unknown { run: &run.id },
        })
    }
}

impl Review {
    /// The pictures that wait for a look.
    pub fn waiting(&self) -> impl Iterator<Item = &Picture> {
        self.standing(Standing::Waits)
    }

    /// The pictures that stand at `standing`.
    pub fn standing(&self, standing: Standing) -> impl Iterator<Item = &Picture> {
        self.pictures.iter().filter(move |p| p.standing == standing)
    }

    /// The pictures open notes are on, by check and name, once each in the order of the notes:
    /// what needs change, whether or not the head's runs show it to look at.
    pub fn noted(&self) -> Vec<(&str, &str)> {
        let mut noted: Vec<(&str, &str)> = Vec::new();
        for n in &self.notes {
            for picture in n.pictures() {
                let at = (n.check.as_str(), picture);
                if !noted.contains(&at) {
                    noted.push(at);
                }
            }
        }
        noted
    }

    /// Whether the weakenings wait for an admin's accept.
    pub fn weakenings_wait(&self) -> bool {
        !self.weakened.is_empty() && self.accept.is_none()
    }

    /// What the head asks of people at `now` (seconds since the epoch), with what GitHub said of
    /// its merge, in the order of [`AskKind`]. It is for a work with an open pull request whose
    /// newest head this review is of: anything else asks nobody.
    pub fn asks(&self, merges: Merges<'_>, now: f64) -> Vec<Ask> {
        let mut asks = Vec::new();
        let mut ask = |kind, words| asks.push(Ask { kind, words });
        match (self.state, merges) {
            (State::Approved, Merges::Cleanly) if self.draft => {}
            (State::Approved, Merges::Cleanly) => match &self.merging {
                Some(Merging::Asked {} | Merging::Merged {}) => {}
                Some(Merging::Refused { why }) => ask(AskKind::Merge, why.clone()),
                Some(Merging::Ready {}) | None => {
                    let words = match &self.merge_withdrawn {
                        Some(why) => why.as_str(),
                        None if self.pictures.is_empty() => "Proven, and nothing to look at.",
                        None => "Proven, and every picture looks right.",
                    };
                    ask(AskKind::Merge, words.to_owned());
                }
            },
            (State::Approved, Merges::Conflicts(base)) => ask(
                AskKind::Conflict,
                format!("Approved, but it conflicts with {base}."),
            ),
            (State::Conflict, _) => {
                let base = self.conflict.as_deref().unwrap_or("its base");
                ask(
                    AskKind::Conflict,
                    format!("It conflicts with {base}, so no CI proves it."),
                );
            }
            (State::Waits, _) => {
                let pictures = crate::plural(self.waiting().count(), "picture");
                ask(AskKind::Look, format!("{pictures} to look at."));
            }
            (State::Failed, _) if self.weakenings_wait() && !self.broken => ask(
                AskKind::Accept,
                "It proves less than its base requires.".to_owned(),
            ),
            _ => {}
        }
        if let Some(stuck) = self.stuck.as_ref().filter(|s| s.past_sweep(now)) {
            ask(AskKind::Stuck, format!("{}.", stuck.said));
        }
        asks
    }

    /// The review with its [`Title`] derived from where it stands.
    pub fn titled(self) -> Review {
        let title = Title {
            read: self.title_for(Role::Less),
            write: self.title_for(Role::Write),
            admin: self.title_for(Role::Admin),
        };
        Review { title, ..self }
    }

    /// Where it stands in one line, as the check run's title and the comment say it.
    pub fn title(&self) -> String {
        self.title_for(Role::Less)
    }

    /// Where it stands in one line, said to a person of `role`: what waits for their look or
    /// their accept says so, when they may give it.
    pub fn title_for(&self, role: Role) -> String {
        let head = short(&self.head);
        match self.state {
            State::Ci => format!("Waiting for CI to prove {head}"),
            State::Conflict => {
                let base = self.conflict.as_deref().unwrap_or("its base");
                format!("Merge conflict with {base} at {head}: rebase on {base} or merge it in")
            }
            State::Running => format!("CI is proving {head}"),
            State::Failed if self.weakenings_wait() => {
                let whose = if role == Role::Admin {
                    "your"
                } else {
                    "an admin's"
                };
                format!("The proof of {head} failed: what it weakens waits for {whose} accept")
            }
            State::Failed => format!("The proof of {head} failed"),
            State::Cancelled => self.missing_title(),
            State::NeedsChange => {
                let n = self.noted().len();
                let verb = if n == 1 { "needs" } else { "need" };
                format!("{} {verb} change at {head}", crate::plural(n, "picture"))
            }
            State::Waits => {
                let whose = if role >= Role::Write { "your" } else { "a" };
                match self.waiting().count() {
                    1 => format!("1 picture waits for {whose} look at {head}"),
                    n => format!("{n} pictures wait for {whose} look at {head}"),
                }
            }
            State::Approved if self.pictures.is_empty() && self.weakened.is_empty() => {
                format!("Proven at {head}, with nothing to review")
            }
            State::Approved => format!("Everything looks right at {head}"),
        }
    }

    /// What has no proof in one line, and what a person runs again: the proof workflow, the
    /// legs that never reached the host, or else a job that ended without its proof.
    fn missing_title(&self) -> String {
        let head = short(&self.head);
        if self
            .missing
            .iter()
            .any(|m| matches!(m, Missing::Workflow { .. }))
        {
            return format!(
                "The proof workflow of {head} ended without reaching the host: re-run it"
            );
        }
        let unopened: Vec<(&str, Option<&LegJob>)> = self
            .missing
            .iter()
            .filter_map(|m| match m {
                Missing::Unopened { leg, job } => Some((leg.as_str(), job.as_ref())),
                Missing::Ended { .. } | Missing::Workflow { .. } => None,
            })
            .collect();
        if unopened.is_empty() {
            return format!("A CI job of {head} ended without its proof: run it again");
        }
        let legs: Vec<&str> = unopened.iter().map(|(leg, _)| *leg).collect();
        let jobs: Option<Vec<String>> = unopened
            .iter()
            .map(|(_, job)| job.map(|j| format!("\"{}\"", j.name)))
            .collect();
        let (what, rerun) = match (legs.len(), jobs) {
            (1, Some(jobs)) => ("leg", format!("re-run job {}", jobs.join(", "))),
            (1, None) => ("leg", "re-run its job".to_owned()),
            (_, Some(jobs)) => ("legs", format!("re-run jobs {}", jobs.join(", "))),
            (_, None) => ("legs", "re-run their jobs".to_owned()),
        };
        format!(
            "{what} {} of {head} never reached the host: {rerun}",
            legs.join(", ")
        )
    }

    /// What waits and what is settled, in Markdown, as the check run's summary says it.
    pub fn summary(&self) -> String {
        let mut lines = vec![format!("{}.", self.title())];
        lines.extend(self.merge_withdrawn.iter().map(|why| format!("\n{why}")));
        if self.state == State::Conflict {
            lines.push(
                "\nGitHub cannot build the merge commit of a pull request that conflicts with \
                 its base, so it runs no pull request workflow and no CI proves the head. A push \
                 that resolves the conflict starts the proof again."
                    .into(),
            );
        }
        if !self.missing.is_empty() {
            lines.push("\nWithout proof, for a person or an agent to run again:".into());
            lines.extend(self.missing.iter().map(Missing::line));
        }
        let waiting: Vec<&Picture> = self.waiting().collect();
        if !waiting.is_empty() {
            lines.push("\nPictures that wait for a look:".into());
            lines.extend(
                waiting
                    .iter()
                    .map(|p| format!("- `{}` {}", p.check, p.name)),
            );
        }
        let changed: Vec<String> = self
            .pictures
            .iter()
            .filter_map(|p| {
                let since = p.changed_since.as_ref()?;
                // Its open note, made on what it shows now, is what waits: it is said below.
                if p.standing == Standing::NeedsChange && since.notes.is_empty() {
                    return None;
                }
                let what = match (&since.verdict, since.notes.len()) {
                    (Some(v), 0) => format!("{} said it looks right", v.by),
                    (_, 1) => "its note".to_owned(),
                    (_, _) => "its notes".to_owned(),
                };
                Some(format!("- `{}` {}, changed since {what}", p.check, p.name))
            })
            .collect();
        if !changed.is_empty() {
            lines.push("\nPictures that changed since a person looked, to look at again:".into());
            lines.extend(changed);
        }
        if !self.notes.is_empty() {
            lines.push("\nPictures that need change, by their open notes:".into());
            lines.extend(self.notes.iter().map(|n| {
                let at = n.time.map(|t| format!(" at {t:.2} s")).unwrap_or_default();
                let more = n.more();
                format!(
                    "- `{}` {}{more}, {}{at}: {} ({})",
                    n.check,
                    n.picture,
                    n.side.label(),
                    quote(&n.words),
                    n.by
                )
            }));
        }
        let right: Vec<(&Picture, &Verdict)> = self
            .standing(Standing::LooksRight)
            .filter_map(|p| Some((p, p.verdict.as_ref()?)))
            .collect();
        if !right.is_empty() {
            lines.push("\nPictures that look right:".into());
            lines.extend(
                right
                    .iter()
                    .map(|(p, v)| format!("- `{}` {}, by {}", p.check, p.name, v.by)),
            );
        }
        if !self.weakened.is_empty() {
            lines.push(match &self.accept {
                Some(a) => format!("\nWhat it weakens, accepted by {}:", a.by),
                None => "\nWhat it weakens, which fails the proof until an admin accepts it on \
                         the work's page:"
                    .into(),
            });
            lines.extend(self.weakened.iter().map(|w| format!("- {w}")));
        }
        lines.join("\n") + "\n"
    }
}

/// A person's words on one line of Markdown, quoted, with every character Markdown gives a
/// meaning escaped, so they never become a link, a picture, a mention or markup of their own.
fn quote(words: &str) -> String {
    let mut line = String::new();
    for (i, word) in words.split_whitespace().enumerate() {
        if i > 0 {
            line.push(' ');
        }
        for c in word.chars() {
            if "\\`*_{}[]()#+-.!|<>~@&:".contains(c) {
                line.push('\\');
            }
            line.push(c);
        }
    }
    format!("\u{201c}{line}\u{201d}")
}

/// The content key of each picture of a look, by name, from the SHA-256s of the run's files
/// by path; a picture whose files are not all known has none yet.
pub fn keys(items: &[Item], files: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    items
        .iter()
        .filter_map(|item| {
            let key = key(item, |path| files.get(path).cloned())?;
            Some((item.name.clone(), key))
        })
        .collect()
}
