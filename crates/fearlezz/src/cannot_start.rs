//! CI that cannot start: the jobs of this branch's pull request GitHub never gave a machine
//! (billing, a spending limit, no runner free) or has left queued for long. Nothing of the
//! change ran there, so `fearlezz` says GitHub's own reason and what to do instead of letting an
//! agent wait or look for the cause in its work.
//!
//! `gh` is asked only for a branch with an open pull request ([`crate::title`]), and an answer
//! is kept a minute. When it cannot be asked nothing is said: this never fails a command.

use std::process::Command;
use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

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
nodes{number isCrossRepository commits(last:1){nodes{commit{checkSuites(first:20){nodes{\
app{slug} workflowRun{databaseId} checkRuns(first:50,filterBy:{checkType:LATEST}){nodes{\
name status conclusion startedAt steps(first:1){totalCount} \
annotations(first:5){nodes{message}}}}}}}}}}}}}";

/// A job GitHub did not start, or has not yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Job {
    pull: u64,
    name: String,
    /// The workflow run it belongs to.
    run: Option<u64>,
    why: Why,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Why {
    /// GitHub ended it without starting it, in its own words.
    Said(String),
    /// It has waited for a machine since then.
    Queued(Timestamp),
}

/// The lines saying which jobs of the branch's pull request could not start, each reason once
/// with what to do; none when all started or GitHub cannot be asked.
pub(crate) fn lines(git: &Git, now: Timestamp) -> Vec<String> {
    if crate::title::of(git).is_err() {
        return Vec::new();
    }
    let (Some(repository), Ok(branch)) = (git.github_repository(), git.branch()) else {
        return Vec::new();
    };
    let key = format!("{}\n{branch}", git.common.display());
    let jobs: Vec<Job> = kept("cannot-start", &key, || {
        ask(git, &repository, &branch).unwrap_or_default()
    });
    let mut said: Vec<(String, String, Vec<Job>)> = Vec::new();
    for job in jobs {
        let Some((why, fix)) = job.said(now) else {
            continue;
        };
        match said.iter_mut().find(|(w, f, _)| *w == why && *f == fix) {
            Some((_, _, same)) => same.push(job),
            None => said.push((why, fix, vec![job])),
        }
    }
    said.into_iter()
        .flat_map(|(why, fix, jobs)| {
            let names: Vec<&str> = jobs.iter().map(|j| j.name.as_str()).collect();
            let pull = jobs.first().map_or(0, |j| j.pull);
            [
                format!(
                    "CI could not start {} of pull request #{pull}: {why}",
                    names.join(", ")
                ),
                format!("  fix: {fix}"),
            ]
        })
        .collect()
}

impl Job {
    /// Why it did not start and what to do, or None while it has not waited long.
    fn said(&self, now: Timestamp) -> Option<(String, String)> {
        match &self.why {
            Why::Said(why) if why.contains("payment") || why.contains("spending limit") => Some((
                why.clone(),
                "only the developer can settle this, in GitHub's billing settings: tell them, \
                 and neither push nor run it again before they have; nothing in the change \
                 caused it"
                    .into(),
            )),
            Why::Said(why) => {
                let again = self.run.map_or("gh run rerun --failed".into(), |id| {
                    format!("gh run rerun {id} --failed")
                });
                Some((
                    why.clone(),
                    format!(
                        "run it again with {again}, and tell the developer when that ends the \
                         same way; nothing in the change caused it"
                    ),
                ))
            }
            Why::Queued(since) => {
                let minutes = now.duration_since(*since).as_mins();
                (minutes >= QUEUED).then(|| {
                    (
                        format!("it has waited {minutes} minutes for a machine"),
                        "tell the developer, and do not push again to hurry it: a new run waits \
                         for the same machine"
                            .into(),
                    )
                })
            }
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
    let answer: serde_json::Value = serde_json::from_slice(&out).ok()?;
    Some(jobs(&answer))
}

/// The jobs of GitHub Actions in `answer` that never started or are queued.
fn jobs(answer: &serde_json::Value) -> Vec<Job> {
    let nodes = |v: &serde_json::Value| v["nodes"].as_array().cloned().unwrap_or_default();
    let mut found = Vec::new();
    for pull in nodes(&answer["data"]["repository"]["pullRequests"]) {
        // A fork's branch can have the same name; it is not this one.
        if pull["isCrossRepository"] != false {
            continue;
        }
        let suites = nodes(&pull["commits"])
            .iter()
            .flat_map(|c| nodes(&c["commit"]["checkSuites"]))
            .filter(|s| s["app"]["slug"] == "github-actions")
            .collect::<Vec<_>>();
        for suite in suites {
            for run in nodes(&suite["checkRuns"]) {
                let Some(why) = why(&run, &nodes(&run["annotations"])) else {
                    continue;
                };
                found.push(Job {
                    pull: pull["number"].as_u64().unwrap_or_default(),
                    name: run["name"].as_str().unwrap_or_default().to_string(),
                    run: suite["workflowRun"]["databaseId"].as_u64(),
                    why,
                });
            }
        }
    }
    found
}

/// Why the job `run` did not start, when it ran no step and GitHub says it never started it or
/// still has it queued.
fn why(run: &serde_json::Value, said: &[serde_json::Value]) -> Option<Why> {
    if run["steps"]["totalCount"].as_u64() != Some(0) {
        return None;
    }
    match run["status"].as_str()? {
        "COMPLETED" => said
            .iter()
            .filter_map(|a| a["message"].as_str())
            .find(|m| m.starts_with(NEVER))
            .map(|m| Why::Said(m.split_whitespace().collect::<Vec<_>>().join(" "))),
        "QUEUED" => Some(Why::Queued(run["startedAt"].as_str()?.parse().ok()?)),
        _ => None,
    }
}
