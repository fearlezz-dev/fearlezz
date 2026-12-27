//! Workflows GitHub starts only once someone who may write says so: a pull request from a fork
//! by someone new to the repository, or one a bot or GitHub's own agent opened. GitHub holds
//! each run and offers to start them on the pull request's page; the host only leads there.
//!
//! GitHub calls such a run `completed` with the conclusion `action_required`, which its docs do
//! not explain, and other things can end that way too. So one counts only when nothing about it
//! is unclear: a `pull_request` run (`held`) at the newest commit of exactly one open pull
//! request (`may_wait`), the newest of its workflow there, and, which the host asks GitHub, with no
//! job yet. A run waiting for an environment or its timer is `waiting`, and Fearlezz's own
//! review is a check run, so neither is ever one.

use serde::{Deserialize, Serialize};

/// A pull request whose workflows wait for someone to start them on GitHub, as the home page
/// says it: apart from the asks, so it is never counted with them and notifies nobody.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Start {
    /// `owner/name` as GitHub spells it.
    pub repository: String,
    /// The pull request's number.
    pub pull: u64,
    /// Its title.
    pub title: String,
    /// Its page on GitHub, where they are started.
    pub url: String,
    /// Since when the oldest of them waits, in seconds since the epoch.
    pub since: f64,
}

/// A workflow run at its newest attempt, as GitHub lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// Its id.
    pub id: u64,
    /// The id of its workflow.
    pub workflow: u64,
    /// What started it, such as `push` or `pull_request`.
    pub event: String,
    /// GitHub's `status` of it.
    pub status: String,
    /// GitHub's `conclusion` of it, once it has one.
    pub conclusion: Option<String>,
    /// The commit it is of.
    pub head: String,
    /// The branch of that commit.
    pub branch: Option<String>,
    /// The repository of that branch; None for a fork that is gone.
    pub from: Option<String>,
    /// When it was made, in seconds since the epoch.
    pub since: f64,
}

/// An open pull request, as GitHub lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its page on GitHub.
    pub url: String,
    /// Its newest commit.
    pub head: String,
    /// The branch it is from.
    pub branch: String,
    /// The repository of that branch; None for a fork that is gone.
    pub from: Option<String>,
}

impl Run {
    /// Whether a pull request started it and GitHub holds it until someone lets it start.
    fn is_held(&self) -> bool {
        self.event == "pull_request"
            && self.status == "completed"
            && self.conclusion.as_deref() == Some("action_required")
    }

    /// Whether it is of the newest commit of `pull`, on its own branch.
    fn is_of(&self, pull: &Open) -> bool {
        let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
        self.head == pull.head
            && self.branch.as_deref() == Some(pull.branch.as_str())
            && matches!((&self.from, &pull.from), (Some(a), Some(b)) if same(a, b))
    }
}

/// The pull requests of `pulls` that one of `runs` may wait at: it holds a run of their newest
/// commit. Two from one branch leave it unclear whose run it is, so neither is one.
pub fn may_wait<'a>(runs: &[Run], pulls: &'a [Open]) -> Vec<&'a Open> {
    pulls
        .iter()
        .filter(|pull| {
            runs.iter().any(|run| {
                run.is_held()
                    && run.is_of(pull)
                    && pulls.iter().filter(|other| run.is_of(other)).count() == 1
            })
        })
        .collect()
}

/// The runs of `runs`, every one GitHub lists at the newest commit of `pull`, that it holds
/// there: the newest a pull request started of each workflow, when that one is held. An older
/// one was replaced, and starting it would prove nothing.
pub fn held<'a>(pull: &Open, runs: &'a [Run]) -> Vec<&'a Run> {
    let of_it = |run: &&Run| run.event == "pull_request" && run.is_of(pull);
    runs.iter()
        .filter(of_it)
        .filter(|run| run.is_held())
        .filter(|run| {
            !runs
                .iter()
                .filter(of_it)
                .any(|other| other.workflow == run.workflow && other.id > run.id)
        })
        .collect()
}
