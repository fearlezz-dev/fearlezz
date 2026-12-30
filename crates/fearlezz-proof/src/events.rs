//! A run as it streams to the proof host, and as the host shows it live: what CI sends while
//! its checks run (protocol version 2 of `ee/README.md`), and what a page of the work receives.
//! The core writes the first half, the host reads it and writes the second, and the page reads
//! the second through TypeScript types generated from these.
//!
//! A run opens with its planned checks, each check says when it starts and when it ends (its
//! entry in the proof, with the files it made), and done closes it with `proof.json`. Files go
//! by content: each call that names files answers which the host lacks.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::asked::Shown;
use crate::early::Early;
use crate::floor::Weakening;
use crate::look::Look;
use crate::notes::Note;
use crate::review::{Accept, AskKind, Job, Review, Since, State as ReviewState, Verdict};
use crate::said::Said;
use crate::starts::Start;
use crate::{Check, Item, Proof, Pull};

/// The content keys of a look's pictures (`review::key`), by picture name.
pub type Keys = BTreeMap<String, String>;

/// The files a call names, by their path in the proof bundle.
pub type Files = BTreeMap<String, File>;

/// One file, by content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct File {
    /// Its SHA-256, 64 lowercase hex digits: the name the host keeps it under.
    pub sha256: String,
    /// Its size in bytes.
    pub size: u64,
}

/// Which run of its workflow a workflow run is, as GitHub counts them. Running one again keeps its
/// number, and runs of two workflows are counted apart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Turn {
    /// The workflow file with its repository (`owner/name/.github/workflows/proof.yml`), the
    /// caller's for a reusable workflow.
    pub workflow: String,
    /// Its run number (`GITHUB_RUN_NUMBER`).
    pub number: u64,
}

impl Turn {
    /// Whether it began after `other`; none when their numbers do not say.
    pub fn after(&self, other: &Turn) -> Option<bool> {
        (self.workflow == other.workflow && self.number != other.number)
            .then_some(self.number > other.number)
    }
}

/// Where a run runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// A CI job, which proves itself with its OIDC token.
    Ci {
        /// The job's id in its workflow (`GITHUB_JOB`), the same for every leg of a matrix.
        job: String,
        /// The workflow run's page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run_url: Option<String>,
        /// The workflow run (`GITHUB_RUN_ID`). With the attempt and the runner it names the
        /// one job a run is, a leg of a matrix among its siblings, as GitHub's `workflow_job`
        /// webhook names it.
        run_id: u64,
        /// The workflow run's attempt (`GITHUB_RUN_ATTEMPT`), 1 until it is run again.
        run_attempt: u32,
        /// The runner that took the job (`RUNNER_NAME`).
        runner_name: String,
        /// The leg it runs, for a run Fearlezz split over several jobs (`linux`, `macos/ui`):
        /// the leg it counts as in review, without waiting for GitHub to name its job.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leg: Option<String>,
        /// Every leg the run's plan made, this one among them: the review waits for each.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        planned: Vec<String>,
        /// The workflow file its workflow run came from (`.github/workflows/proof.yml`, from
        /// `GITHUB_WORKFLOW_REF`): the host knows a repository's proof workflows by its runs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        workflow: Option<String>,
        /// Whether it is the gate of a split proof (`fearlezz run --ci --gate`): it runs no
        /// check, combines the legs' proofs, and names the plan of its attempt in `planned`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        gate: bool,
        /// Which run of its workflow it is. The host alone writes it, from the job's signed
        /// token, over whatever the job says.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn: Option<Turn>,
    },
    /// A developer's machine, signed in to the host: unproven, and never reviewed, though a
    /// person may leave notes on its pictures.
    Local {
        /// Who ran it: the login of the CLI's sign in, which the host sets from its token.
        #[serde(default)]
        login: String,
    },
}

/// Opens a run: what CI, or a signed in CLI, sends before any check runs.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Open {
    /// `owner/name` on GitHub.
    pub repository: String,
    /// The branch the work is on: a pull request's head branch, or the pushed branch.
    pub branch: String,
    /// The pull request the run proves, when it proves one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<Pull>,
    /// The full commit people know: the pull request's head, or the pushed commit.
    pub head: String,
    /// The base branch.
    pub base: String,
    /// Where it runs.
    pub source: Source,
    /// The checks it will run, in order.
    pub checks: Vec<String>,
}

/// What opening a run answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Opened {
    /// The run's id, for the calls that follow.
    pub run: String,
    /// The host's page of the work, where the run shows live.
    pub url: String,
}

/// One check of a run starting or ending.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// The check starts.
    Started {
        /// Its id.
        check: String,
    },
    /// The check ended, or could not run.
    Finished {
        /// Its entry in the proof; `output` names its output among `files`.
        check: Box<Check>,
        /// The files it made, its pictures among them.
        #[serde(default)]
        files: Files,
        /// Its pictures compared with the base commit, for a check that takes pictures; their
        /// paths are among `files`. `done` carries every look again, as the final word.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        look: Option<Box<Look>>,
        /// What comparing its pictures with those a person said something about (the run's
        /// [`Approved`](crate::review::Approved)) found.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        since: Since,
    },
}

/// The files the host lacks, by SHA-256: send each with its bytes before done.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Missing {
    /// Their SHA-256s.
    pub missing: Vec<String>,
}

/// What a CI run's change weakens, asked before the run judges it: whether an admin accepted
/// exactly that of the run's head.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Weakened {
    /// What it weakens.
    pub weakened: Vec<Weakening>,
}

/// What asking about the weakenings answers: the admin's accept of exactly those of the run's
/// head, or none.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Accepted {
    /// The accept.
    pub accepted: Option<Accept>,
}

/// Closes a run with its proof. Refused while a file of the run is missing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Done {
    /// `proof.json`.
    pub proof: Box<Proof>,
    /// Every file of the proof bundle but `proof.json` itself.
    pub files: Files,
}

/// What closing a run answers.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Closed {
    /// The host's page of the work.
    pub url: String,
}

/// A piece of work: one branch of one repository.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Work {
    /// `owner/name` as GitHub spells it.
    pub repository: String,
    /// Its branch.
    pub branch: String,
    /// Its pull request, once a run named one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<Pull>,
    /// Whether its pull request is closed or merged, or its branch deleted: no review is asked
    /// of it any more, and its repository's page folds it away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
}

/// Whether a run still runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    /// Opened and not closed.
    Running,
    /// Closed with its proof.
    Done,
    /// Its job ended without closing it.
    Cancelled,
}

/// One check of a run as the host knows it: planned, started, or ended with its entry.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RunCheck {
    /// Its id.
    pub id: String,
    /// When it started, in seconds since the epoch by the host's clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<f64>,
    /// Its entry in the proof, once it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<Check>,
    /// Its pictures compared with the base commit, once compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// What each picture of its look shows, by name, as a verdict follows it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: Keys,
    /// What its run's CLI found comparing its pictures with those a person said something
    /// about.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub since: Since,
}

/// One run of the work, as a page shows it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Run {
    /// Its id.
    pub id: String,
    /// The commit it proves.
    pub head: String,
    /// The base branch.
    pub base: String,
    /// Where it runs.
    pub source: Source,
    /// Whether it still runs.
    pub state: RunState,
    /// When it opened, in seconds since the epoch.
    pub opened: f64,
    /// Its checks, planned ones first in their order, then any it ran besides.
    pub checks: Vec<RunCheck>,
    /// What its proof does not show ([`Proof::unshown`]), once done: none for a leg, whose gate
    /// says it over every leg.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unshown: Vec<Item>,
}

/// Everything the host holds of a work, as a page needs it: the work and its runs, newest
/// first, as of event `seq`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Snapshot {
    /// The last event it includes; a page applies only later ones.
    pub seq: u64,
    /// The work.
    pub work: Work,
    /// Its runs, newest first.
    pub runs: Vec<Run>,
    /// Where review of its newest head stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    /// What was asked of it, from its pull request's description, with where each part stands on
    /// its newest head. Not named `asked`, which pages from before the host sent it read as
    /// another shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what_for: Option<Shown>,
    /// Every verdict given on its pictures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verdicts: Vec<Verdict>,
    /// Every early yes given on the stills of its local runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub early: Vec<Early>,
    /// Its CI jobs that wait for a runner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting: Vec<Job>,
    /// Its open notes, oldest first, on whichever run they were made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
}

/// What changed in a run.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// A run opened, with the work as it is now.
    Opened {
        /// The work.
        work: Work,
        /// The new run.
        run: Run,
    },
    /// A check started.
    Started {
        /// Its id.
        check: String,
        /// When, in seconds since the epoch.
        at: f64,
    },
    /// A check ended.
    Finished {
        /// Its entry.
        check: Check,
        /// Its pictures compared with the base commit, when it takes pictures.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        look: Option<Box<Look>>,
        /// What each picture of the look shows, as a verdict follows it.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        keys: Keys,
        /// What the run's CLI found comparing its pictures with those a person said something
        /// about.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        since: Since,
    },
    /// The run closed, with each check's final entry (red before green and instability are
    /// known only at the end) and every look.
    Done {
        /// Every check's entry.
        checks: Vec<Check>,
        /// Every look, each of the check named by its `check`.
        looks: Vec<Look>,
        /// What each picture of each look shows, by check.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        keys: BTreeMap<String, Keys>,
        /// What its proof does not show, as [`Run::unshown`] keeps it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unshown: Vec<Item>,
    },
    /// Its job ended without closing it.
    Cancelled {},
}

/// What changed in the work as a whole.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WorkChange {
    /// Someone gave a verdict on a picture; it replaces one on the same content. Saying it
    /// looks right settles what the notes made on it asked, so they are resolved with it; a note
    /// made on another picture showing the same change only lets go of this one
    /// (`Note::looks_right_on`).
    Verdict {
        /// The verdict.
        verdict: Verdict,
        /// The picture's notes the verdict resolved, as they are now.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        resolved: Vec<Note>,
        /// The notes that let go of the picture and stay open on the others, as they are now.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        narrowed: Vec<Note>,
    },
    /// Someone gave an early yes on a still of a local run; it replaces theirs or another's on
    /// the same picture.
    Early {
        /// The early yes.
        early: Early,
    },
    /// Someone took back every verdict on a picture, and the early yes on it.
    Withdrawn {
        /// The check that took the picture.
        check: String,
        /// The picture's name.
        picture: String,
    },
    /// Someone said several things of the pictures of one run at once: looks right, or that taken
    /// back.
    Said(Said),
    /// Someone changed the words of notes: one, or a group linked by `link`.
    Edited {
        /// The notes as they are now.
        notes: Vec<Note>,
    },
    /// Its pull request was closed or merged, or opened again.
    Closed {
        /// Whether it is closed now.
        closed: bool,
    },
    /// Where review of the newest head stands now.
    Review {
        /// The review, none while the work has no head.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        review: Option<Review>,
        /// What was asked of the work, where its parts stand now, none when its pull request's
        /// description does not say. It stands on what the review does, so they come together.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        what_for: Option<Shown>,
    },
    /// Someone made a note.
    Note {
        /// The note as it is now.
        note: Note,
    },
    /// Someone resolved notes: one, or a group linked by `link`. A resolved note leaves the page.
    Resolved {
        /// The notes as they are now.
        notes: Vec<Note>,
    },
    /// The CI jobs that wait for a runner now.
    Waiting {
        /// Every one.
        waiting: Vec<Job>,
    },
}

/// One message on a page's live connection: the snapshot first, then each event after it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Live {
    /// Everything as of now.
    Snapshot(Snapshot),
    /// One change of one run.
    Event {
        /// Its place in the work's events; each is one more than the one before.
        seq: u64,
        /// The run it changes.
        run: String,
        /// What changed.
        change: Box<Change>,
    },
    /// One change of the work as a whole.
    Work {
        /// Its place in the work's events.
        seq: u64,
        /// What changed.
        change: Box<WorkChange>,
    },
}

/// One work as its repository's page lists it: where its newest run stands and what waits on
/// it. The host sends it again whenever the work changes.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Listed {
    /// The work.
    pub work: Work,
    /// Its page's path on the host: its pull request's, or its branch's.
    pub path: String,
    /// Its last event: a listing of the work with a higher one replaces this.
    pub seq: u64,
    /// When it last changed, in seconds since the epoch.
    pub active: f64,
    /// Its newest run, none before its first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<Latest>,
    /// How many pictures of its head wait for a verdict.
    pub pictures: u32,
    /// How many notes on it are open.
    pub notes: u32,
    /// Whether what its head weakens waits for an admin's accept.
    pub weakened: bool,
    /// The base branch its head conflicts with while it is open, wherever its proof stands: a
    /// work that passed keeps saying so beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<String>,
    /// Whether CI failed what its open pull request holds now while its newest run is a local one,
    /// which does not say so ([`Listed::hides_failed_ci`]). Where it stands does not say it either.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ci_failed: bool,
    /// Where its head stands, as [`Listed::worded`] derives it from the stored review.
    #[serde(default)]
    pub standing: Standing,
    /// Where it stands, in a few words.
    #[serde(default)]
    pub word: String,
    /// What waits on it, each as a short phrase.
    #[serde(default)]
    pub waits: Vec<String>,
}

impl Listed {
    fn newest_is_local(&self) -> bool {
        matches!(
            &self.latest,
            Some(Latest {
                source: Source::Local { .. },
                ..
            })
        )
    }

    /// Whether its newest run, a local one, hides that CI failed its open pull request: `review`,
    /// the stored one, is of exactly `head`, the newest commit the host knows of it, and failed for
    /// more than what the change weakens, which waits for an admin instead. False when that is not
    /// known, also for a review stored before the host kept why its proof failed.
    pub fn hides_failed_ci(&self, head: Option<&str>, review: Option<&Review>) -> bool {
        self.newest_is_local()
            && self.work.pull.is_some()
            && !self.work.closed
            && review.is_some_and(|r| {
                head == Some(r.head.as_str()) && r.state == ReviewState::Failed && r.broken
            })
    }

    /// The listed work with where it stands and what waits on it. What waits comes from its
    /// counts: pictures without a verdict, open notes, and a weakening for an admin. Where it
    /// stands is, as on the work's own page, its newest run while that runs, stops or fails,
    /// and otherwise where `review`, the stored review of its head, says, so a listing never
    /// disagrees with that page: CI not yet started on a new head and a leg still
    /// running both run, and a weakening that waits for an accept waits for a person. A head no
    /// CI ran for because it conflicts with its base is a merge conflict whatever its newest run
    /// said; one CI did prove stands where its proof does. A local run newest, which never moves
    /// the review, or a work with no review yet, stands where its newest run does, passed checks
    /// with anything open waiting for a person.
    pub fn worded(self, review: Option<&Review>) -> Listed {
        let mut waits = Vec::new();
        if self.pictures > 0 {
            waits.push(format!(
                "{} to look at",
                crate::plural(self.pictures, "picture")
            ));
        }
        if self.notes > 0 {
            waits.push(crate::plural(self.notes, "open note"));
        }
        if self.weakened {
            waits.push("a weakening to accept".to_owned());
        }
        let reviewed = review.filter(|_| !self.newest_is_local());
        // A word other than the standing's own, where the review says more.
        let mut said = None;
        // In the work page's order (`ee/app/src/standing.ts`): its newest run while it runs,
        // stops or fails, and only then what the review says.
        let standing = match (&self.latest, reviewed) {
            _ if review.is_some_and(|r| r.state == ReviewState::Conflict) => Standing::Conflict,
            (None, _) => Standing::None,
            (Some(l), _) if l.state == RunState::Running => Standing::Running,
            (Some(l), _) if l.state == RunState::Cancelled => Standing::Cancelled,
            (Some(l), _) if l.failed > 0 => Standing::Failed,
            (Some(_), Some(review)) => match review.state {
                ReviewState::Ci => {
                    said = Some("waits for CI");
                    Standing::Running
                }
                ReviewState::Running => Standing::Running,
                ReviewState::Conflict => Standing::Conflict,
                ReviewState::Failed if review.weakenings_wait() => Standing::Waits,
                ReviewState::Failed => Standing::Failed,
                ReviewState::Cancelled => Standing::Cancelled,
                ReviewState::NeedsChange => {
                    said = Some("needs change");
                    Standing::Failed
                }
                ReviewState::Waits => Standing::Waits,
                ReviewState::Approved => Standing::Passed,
            },
            (Some(_), None) if !waits.is_empty() => Standing::Waits,
            (Some(_), None) => Standing::Passed,
        };
        let word = said.unwrap_or(standing.word());
        let word = match &self.conflict {
            Some(base) if standing == Standing::Conflict => format!("{word} with {base}"),
            _ => word.to_owned(),
        };
        Listed {
            standing,
            word,
            waits,
            ..self
        }
    }
}

/// Where a listed work stands: its newest run, or a head no CI runs for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ListedStanding"))]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// It has no run yet.
    #[default]
    None,
    /// It runs.
    Running,
    /// Its checks passed and nothing waits on it.
    Passed,
    /// Its checks passed and something waits for a person.
    Waits,
    /// A check failed.
    Failed,
    /// It ended without its proof.
    Cancelled,
    /// Its head conflicts with its base, so no CI runs for it.
    Conflict,
}

impl Standing {
    /// Where it stands, in a few words.
    pub fn word(self) -> &'static str {
        match self {
            Standing::None => "no run yet",
            Standing::Running => "running",
            Standing::Passed => "passed",
            Standing::Waits => "waits for a person",
            Standing::Failed => "failed",
            Standing::Cancelled => "stopped",
            Standing::Conflict => "merge conflict",
        }
    }
}

/// The newest run of a listed work.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Latest {
    /// The commit it proves.
    pub head: String,
    /// Where it runs: a local run is unproven.
    pub source: Source,
    /// Whether it still runs.
    pub state: RunState,
    /// How many of its checks failed so far.
    pub failed: u32,
}

/// One message on a repository page's live connection: its works first, newest activity
/// first, then each work again as it changes.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Listing {
    /// The works of the repository as of now, as many as the host lists.
    Snapshot {
        /// `owner/name` as GitHub spells it.
        repository: String,
        /// Its default branch, whose work the page shows apart; none when the host cannot tell.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        main: Option<String>,
        /// Its works, newest activity first.
        works: Vec<Listed>,
        /// Whether more of its works may be open than the host lists, so what is not here may need
        /// something too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        cut: bool,
    },
    /// One work as it is now.
    Work(Box<Listed>),
}

/// What the home page shows a signed in person: the works that wait for them, their own, and
/// every repository of the host they may see.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Home {
    /// Their GitHub login.
    pub login: String,
    /// What waits for this person to act, the longest waiting first.
    #[serde(default)]
    pub asks: Vec<Waiting>,
    /// Pull requests whose workflows wait for someone to start them on GitHub, where this person
    /// may, the longest waiting first. They are no asks: nothing counts them or notifies of them.
    #[serde(default)]
    pub starts: Vec<Start>,
    /// Repositories where workflows this person may start may wait too, which the host could not
    /// read since: a webhook said so, the read after one was started failed, or what it read is too
    /// old to show. In the order of their repositories, and no asks either.
    #[serde(default)]
    pub starts_unread: Vec<String>,
    /// How many repositories GitHub did not answer about, so what waits there is not known.
    #[serde(default)]
    pub unsure: u32,
    /// Whether the host still finds which repositories they may see, so more may wait there.
    #[serde(default)]
    pub finding: bool,
    /// The open works `asks` are of, each once. Newest first.
    pub waits: Vec<Listed>,
    /// Open works of theirs: their pull requests and their local runs. Newest first.
    pub mine: Vec<Listed>,
    /// The repositories they may see, newest activity first.
    pub repositories: Vec<Watched>,
}

/// One thing a work's open pull request asks of a person who may do it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Waiting {
    /// What it asks.
    pub kind: AskKind,
    /// The work that asks it.
    pub work: Work,
    /// The work's page on the host.
    pub path: String,
    /// What it asks, in a few plain words.
    pub words: String,
    /// Since when it waits, in seconds since the epoch.
    pub since: f64,
}

/// One repository on the home page: where its default branch stands and how many of its open
/// works wait for a person or fail.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Watched {
    /// `owner/name` as GitHub spells it.
    pub repository: String,
    /// Its default branch's work, when the host knows the branch and holds its work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main: Option<Listed>,
    /// How many of its other open works wait for a person.
    pub waiting: u32,
    /// How many of its other open works fail, or conflict with their base.
    pub failing: u32,
    /// When any of its works last changed, in seconds since the epoch.
    pub active: f64,
}

/// A live share link of a work, as the host lists it to a person with write access: who made
/// it and when, never the link itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Share {
    /// Its id, which revokes it.
    pub id: String,
    /// The GitHub login of who made it.
    pub made_by: String,
    /// When, in seconds since the epoch.
    pub made_at: f64,
}
