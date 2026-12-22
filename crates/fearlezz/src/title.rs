//! The title of this change: the pull request's, since with a squash merge it is the commit.
//! In CI it is the event file's; locally it is the title of the current branch's open pull
//! request as `gh` tells it, so local runs and CI judge the same words. Red before green and
//! the `commits` check both read it here, so they never disagree; [`crate::cannot_start`] reads
//! only whether there is an open pull request to ask about, and the final stage whether it comes
//! from a fork.
//!
//! Asking `gh` takes most of a second over the network, and every `fearlezz` (each hook too)
//! hashes the `commits` check's inputs, so an answer is kept a minute per branch in the user's
//! cache folder, and once per command in memory. A cold cache waits for `gh` at most five
//! seconds. `gh` is asked only when the `origin` remote is on GitHub; another remote, or none,
//! never runs it. A missing `gh`, no sign in, no network or no open pull request all mean no
//! title, kept with why (`NoTitle`) so a run can say it; asking never fails a run.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::files::kept;
use crate::git::Git;

/// How long `gh` may take to answer before the change has no title.
const BUDGET: Duration = Duration::from_secs(5);

/// The pull requests this command found, per worktree root, so it asks at most once.
static ASKED: OnceLock<Mutex<HashMap<PathBuf, Asked>>> = OnceLock::new();

/// The change's title, or why it has none.
pub(crate) type Found = Result<Title, NoTitle>;

/// The title of the change's pull request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Title(pub String);

/// The branch's pull request as `gh` told it, open or not, or why there is none.
type Asked = Result<Pull, NoTitle>;

/// What is asked of a pull request.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pull {
    title: String,
    open: bool,
    /// None when `gh` did not say.
    whose: Option<Whose>,
}

/// Whose work it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Whose {
    /// The project's own: of someone who can write to the repository.
    Own,
    /// The pull request with this number, from a fork.
    Fork(u64),
}

/// Why the change has no title.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum NoTitle {
    /// The GitHub Actions run is not for a pull request, such as a push.
    NoPullRequestEvent,
    /// The `origin` remote is missing or not on GitHub, so `gh` was not asked.
    NotOnGitHub,
    /// No branch is checked out.
    NoBranch,
    /// `gh` is not installed.
    NoGh,
    /// The branch has no open pull request.
    NoOpenPull,
    /// `gh` gave no answer within its budget.
    Late,
    /// `gh` failed, with the first line it printed on stderr.
    GhFailed(String),
}

impl fmt::Display for NoTitle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NoTitle::NoPullRequestEvent => write!(f, "the workflow runs for no pull request"),
            NoTitle::NotOnGitHub => write!(f, "origin is not on GitHub"),
            NoTitle::NoBranch => write!(f, "no branch is checked out"),
            NoTitle::NoGh => write!(f, "gh is not installed"),
            NoTitle::NoOpenPull => write!(f, "no open pull request"),
            NoTitle::Late => write!(f, "gh gave no answer in {} s", BUDGET.as_secs()),
            NoTitle::GhFailed(said) if said.is_empty() => write!(f, "gh failed"),
            NoTitle::GhFailed(said) => write!(f, "gh failed: {said}"),
        }
    }
}

/// The change's title: CI's event file first, else (outside GitHub Actions) the open pull
/// request of the branch `git` has checked out, else why there is none.
pub(crate) fn of(git: &Git) -> Found {
    let workflow = crate::action::Workflow::read();
    if let Some(title) = workflow.title() {
        return Ok(Title(title.to_string()));
    }
    // On a runner the event is the whole truth; a push has no pull request to ask about.
    if workflow.actions {
        return Err(NoTitle::NoPullRequestEvent);
    }
    let pull = pull(git)?;
    if pull.open {
        Ok(Title(pull.title))
    } else {
        Err(NoTitle::NoOpenPull)
    }
}

/// Whose the work here is, a fork's also when its pull request is closed or merged; none when
/// that is not known. A branch without a pull request is the developer's own, and so is any
/// in a repository with no remote but folders on this machine. Of any other remote that is not
/// plainly GitHub's nobody can be asked, so it is not known.
pub(crate) fn whose(git: &Git) -> Option<Whose> {
    // A runner's results stay on it, so there it is never asked.
    if crate::action::Workflow::read().actions {
        return None;
    }
    match pull(git) {
        Ok(pull) => pull.whose,
        Err(NoTitle::NoOpenPull) => Some(Whose::Own),
        Err(NoTitle::NotOnGitHub) => git.only_on_this_machine().then_some(Whose::Own),
        Err(
            NoTitle::NoPullRequestEvent
            | NoTitle::NoBranch
            | NoTitle::NoGh
            | NoTitle::Late
            | NoTitle::GhFailed(_),
        ) => None,
    }
}

/// The branch's pull request, asked at most once per command.
fn pull(git: &Git) -> Asked {
    let asked = ASKED.get_or_init(Mutex::default);
    if let Some(known) = asked.lock().ok().and_then(|a| a.get(&git.root).cloned()) {
        return known;
    }
    let pull = local(git);
    if let Ok(mut asked) = asked.lock() {
        asked.insert(git.root.clone(), pull.clone());
    }
    pull
}

/// The branch's pull request, from the kept answer while it is fresh, else from `gh`.
/// Without a GitHub `origin` or a branch there is none, before `gh` is ever asked.
fn local(git: &Git) -> Asked {
    git.github_repository().ok_or(NoTitle::NotOnGitHub)?;
    let branch = git.branch().ok().ok_or(NoTitle::NoBranch)?;
    let key = format!("{}\n{branch}", git.common.display());
    kept("pull", &key, || ask(git))
}

/// What `gh pr view` says about the checked out branch's pull request.
fn ask(git: &Git) -> Asked {
    use crate::process::Failed;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Said {
        number: Option<u64>,
        title: String,
        state: String,
        is_cross_repository: Option<bool>,
    }
    let mut cmd = Command::new("gh");
    cmd.args([
        "pr",
        "view",
        "--json",
        "number,title,state,isCrossRepository",
    ])
    .env("GH_PROMPT_DISABLED", "1")
    .env("GH_NO_UPDATE_NOTIFIER", "1")
    .current_dir(&git.root);
    let out = match crate::process::read(&mut cmd, Some(BUDGET)) {
        Ok(out) => out,
        Err(Failed::Start { .. }) => return Err(NoTitle::NoGh),
        Err(Failed::Late { .. }) => return Err(NoTitle::Late),
        // gh's own words for a branch with no pull request at all.
        Err(Failed::Exit { stderr, .. }) if stderr.starts_with("no pull requests found") => {
            return Err(NoTitle::NoOpenPull);
        }
        Err(Failed::Exit { stderr, .. }) => {
            let said = stderr.lines().next().unwrap_or_default().trim();
            return Err(NoTitle::GhFailed(said.to_string()));
        }
    };
    let said: Said = serde_json::from_slice(&out)
        .map_err(|e| NoTitle::GhFailed(format!("its answer is not the JSON asked for: {e}")))?;
    Ok(Pull {
        title: said.title,
        open: said.state == "OPEN",
        whose: match (said.is_cross_repository, said.number) {
            (Some(false), _) => Some(Whose::Own),
            (Some(true), Some(number)) => Some(Whose::Fork(number)),
            _ => None,
        },
    })
}
