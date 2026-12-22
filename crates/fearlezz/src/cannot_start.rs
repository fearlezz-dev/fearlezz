//! CI that cannot start: the jobs of this branch's pull request GitHub never gave a machine
//! (billing, a spending limit, no runner free) or has left queued for long. Nothing of the
//! change ran there, so `fearlezz` says GitHub's own reason and what to do instead of letting an
//! agent wait or look for the cause in its work.
//!
//! `gh` is asked only for a branch with an open pull request ([`crate::title`]), and an answer
//! is kept a minute. When it cannot be asked nothing is said: this never fails a command.

use std::collections::BTreeMap;
use std::process::Command;
use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::files::kept;
use crate::git::Git;

/// How long `gh` may take to answer.
const BUDGET: Duration = Duration::from_secs(5);

/// How long a job may wait for a machine before it counts as one that cannot start. GitHub
/// gives up on its own runners after about 15 minutes; a job for a self hosted runner that is
/// away waits up to a day.
const QUEUED: i64 = 30;

/// How GitHub starts what it says of a job it never started; a job someone cancelled, or a
/// newer run replaced, reads otherwise.
const NEVER: &str = "The job was not ";

const QUERY: &str = "query($owner:String!,$name:String!,$branch:String!){\
repository(owner:$owner,name:$name){pullRequests(headRefName:$branch,states:OPEN,first:5){\
nodes{number isCrossRepository commits(last:1){nodes{commit{oid checkSuites(first:50){nodes{\
app{slug} workflowRun{databaseId workflow{databaseId}} \
checkRuns(first:50,filterBy:{checkType:LATEST}){nodes{\
name status conclusion startedAt steps(first:1){totalCount} \
annotations(first:5){nodes{message}}}}}}}}}}}}}";

/// A job GitHub did not start, or has not yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Job {
    pull: u64,
    name: String,
    /// The commit CI was to prove: the pull request's head on GitHub.
    commit: String,
    /// The workflow run it belongs to.
    run: u64,
    why: Why,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Why {
    /// GitHub ended it without starting it, in its own words.
    Said(String),
    /// It has waited for a machine since then.
    Queued(Timestamp),
}

/// What to say about the jobs of the branch's pull request that did not start.
#[derive(Default)]
pub(crate) struct Stopped {
    /// Each reason once, with the jobs it holds and what to do.
    pub lines: Vec<String>,
    /// Whether CI was to prove the commit checked out here, not an older one.
    pub here: bool,
}

/// The jobs of the branch's pull request that did not start; none when all started or GitHub
/// cannot be asked.
pub(crate) fn of(git: &Git, now: Timestamp) -> Stopped {
    if crate::title::of(git).is_err() {
        return Stopped::default();
    }
    let (Some(repository), Ok(branch)) = (git.github_repository(), git.branch()) else {
        return Stopped::default();
    };
    let key = format!("{}\n{branch}", git.common.display());
    let jobs: Vec<Job> = kept("cannot-start", &key, || {
        ask(git, &repository, &branch).unwrap_or_default()
    });
    let head = git.head().unwrap_or_default();
    let mut stopped = Stopped::default();
    let mut said: Vec<(Said, Vec<Job>)> = Vec::new();
    for job in jobs {
        let Some(why) = job.said(now) else {
            continue;
        };
        stopped.here |= job.commit == head;
        match said.iter_mut().find(|(w, _)| *w == why) {
            Some((_, same)) => same.push(job),
            None => said.push((why, vec![job])),
        }
    }
    for (Said { lead, why, fix }, jobs) in said {
        let names: Vec<&str> = jobs.iter().map(|j| j.name.as_str()).collect();
        let (pull, commit) = jobs
            .first()
            .map_or((0, ""), |j| (j.pull, j.commit.get(..7).unwrap_or_default()));
        stopped.lines.push(format!(
            "{lead} {} of pull request #{pull} at {commit}: {why}",
            names.join(", ")
        ));
        stopped.lines.push(format!("  fix: {fix}"));
    }
    stopped
}

/// Why jobs did not start and what to do, the same for each job it holds.
#[derive(PartialEq, Eq)]
struct Said {
    lead: &'static str,
    why: String,
    fix: String,
}

impl Job {
    /// Why it did not start and what to do, or None while it has not waited long.
    fn said(&self, now: Timestamp) -> Option<Said> {
        match &self.why {
            // Only for want of a machine does running it again help. Every other reason GitHub
            // gives (a payment, a spending limit, a budget, a locked account) is one of the
            // account's.
            Why::Said(why) if why.contains("not acquired") => Some(Said {
                lead: "CI could not start",
                why: why.clone(),
                fix: format!(
                    "once the run has ended, run it again with gh run rerun {} --failed (this \
                     line can be a minute behind), and tell the developer when that ends the \
                     same way; nothing in the change caused it",
                    self.run
                ),
            }),
            Why::Said(why) => Some(Said {
                lead: "CI could not start",
                why: why.clone(),
                fix: "only the developer can settle this, in GitHub's settings: tell them, and \
                      neither push nor run it again before they have; nothing in the change \
                      caused it"
                    .into(),
            }),
            Why::Queued(since) => (now.duration_since(*since).as_mins() >= QUEUED).then(|| Said {
                lead: "CI has not started",
                why: format!("no machine took it in over {QUEUED} minutes"),
                fix: "tell the developer, and do not push again to hurry it: a new run waits for \
                      the same machine"
                    .into(),
            }),
        }
    }
}

/// The jobs `gh` says never started, or wait to; None when it gives no answer that reads.
fn ask(git: &Git, repository: &str, branch: &str) -> Option<Vec<Job>> {
    let (owner, name) = repository.split_once('/')?;
    let mut cmd = Command::new("gh");
    cmd.args(["api", "graphql"])
        .args(["-f", &format!("query={QUERY}")])
        .args(["-f", &format!("owner={owner}")])
        .args(["-f", &format!("name={name}")])
        .args(["-f", &format!("branch={branch}")])
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .current_dir(&git.root);
    let out = crate::process::read(&mut cmd, Some(BUDGET)).ok()?;
    let answer: Value = serde_json::from_slice(&out).ok()?;
    Some(jobs(&answer))
}

/// The jobs of GitHub Actions in `answer` that never started or are queued, each once.
fn jobs(answer: &Value) -> Vec<Job> {
    let mut found: Vec<Job> = Vec::new();
    for pull in nodes(&answer["data"]["repository"]["pullRequests"]) {
        // A fork's branch can have the same name; it is not this one.
        if pull["isCrossRepository"] != false {
            continue;
        }
        for commit in nodes(&pull["commits"]) {
            let commit = &commit["commit"];
            for (id, suite) in newest(nodes(&commit["checkSuites"])) {
                for run in nodes(&suite["checkRuns"]) {
                    let name = plain(run["name"].as_str().unwrap_or_default());
                    // Two pull requests of one branch share its commit and its runs.
                    if found.iter().any(|j| j.run == id && j.name == name) {
                        continue;
                    }
                    if let Some(why) = why(run) {
                        found.push(Job {
                            pull: pull["number"].as_u64().unwrap_or_default(),
                            name,
                            commit: commit["oid"].as_str().unwrap_or_default().to_string(),
                            run: id,
                            why,
                        });
                    }
                }
            }
        }
    }
    found
}

/// The newest run of each GitHub Actions workflow among one commit's `suites`, with its id,
/// which only grows: a run it replaced on the same commit no longer says anything.
fn newest(suites: &[Value]) -> Vec<(u64, &Value)> {
    let mut newest: BTreeMap<u64, (u64, &Value)> = BTreeMap::new();
    for suite in suites {
        let run = &suite["workflowRun"];
        let (Some(id), Some(workflow)) = (
            run["databaseId"].as_u64(),
            run["workflow"]["databaseId"].as_u64(),
        ) else {
            continue;
        };
        if suite["app"]["slug"] == "github-actions"
            && newest.get(&workflow).is_none_or(|(before, _)| *before < id)
        {
            newest.insert(workflow, (id, suite));
        }
    }
    newest.into_values().collect()
}

fn nodes(of: &Value) -> &[Value] {
    of["nodes"].as_array().map_or(&[], Vec::as_slice)
}

/// `said` as one line of a terminal: what GitHub hands on can hold line breaks and escapes.
fn plain(said: &str) -> String {
    let said: String = said
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Why the job `run` did not start, when it ran no step and GitHub says it never started it or
/// still has it queued.
fn why(run: &Value) -> Option<Why> {
    if run["steps"]["totalCount"].as_u64() != Some(0) {
        return None;
    }
    match run["status"].as_str()? {
        "COMPLETED" => nodes(&run["annotations"])
            .iter()
            .filter_map(|a| a["message"].as_str())
            .find(|m| m.starts_with(NEVER))
            .map(|m| Why::Said(plain(m))),
        "QUEUED" => Some(Why::Queued(run["startedAt"].as_str()?.parse().ok()?)),
        _ => None,
    }
}
