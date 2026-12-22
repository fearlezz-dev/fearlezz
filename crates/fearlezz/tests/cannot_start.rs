//! CI that cannot start: GitHub ends a job it never gave a machine, or leaves it queued, and
//! `fearlezz` says so with GitHub's own reason, so an agent stops waiting and does not look for
//! the cause in its change.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::host::{FakeHost, HOST_TOKEN};
use common::{Repo, executable};
use serde_json::{Value, json};

const BILLING: &str = "The job was not started because recent account payments have failed or \
                       your spending limit needs to be increased. Please check the 'Billing & \
                       plans' section in your settings";
const LOCKED: &str =
    "The job was not started because your account is locked due to a billing issue.";
const NO_MACHINE: &str =
    "The job was not acquired by Runner of type hosted even after multiple attempts";

/// The pull request's head on GitHub, a commit that is not the one checked out.
const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
const SOON: &str = "2026-12-22T07:05:00Z";

fn job(name: &str, status: &str, conclusion: Option<&str>, steps: u32, said: &[&str]) -> Value {
    json!({
        "name": name,
        "status": status,
        "conclusion": conclusion,
        "startedAt": "2026-12-22T07:00:00Z",
        "steps": { "totalCount": steps },
        "annotations": { "nodes": said.iter().map(|m| json!({ "message": m })).collect::<Vec<_>>() },
    })
}

/// The job `plan`, which GitHub ended without starting it.
fn stopped(said: &str) -> Value {
    job("plan", "COMPLETED", Some("FAILURE"), 0, &[said])
}

/// One run of the proof workflow on the pull request's head.
fn run(id: u32, jobs: &[Value]) -> Value {
    json!({
        "app": { "slug": "github-actions" },
        "workflowRun": { "databaseId": id, "workflow": { "databaseId": 1 } },
        "checkRuns": { "nodes": jobs },
    })
}

/// GitHub's answer for the branch's pull request at `head`.
fn answer(head: &str, fork: bool, runs: &[Value]) -> Value {
    let mut suites = vec![json!({
        "app": { "slug": "another-app" },
        "workflowRun": null,
        "checkRuns": { "nodes": [job("review", "COMPLETED", Some("CANCELLED"), 0, &[BILLING])] },
    })];
    suites.extend_from_slice(runs);
    json!({ "data": { "repository": { "pullRequests": { "nodes": [{
        "number": 7,
        "isCrossRepository": fork,
        "commits": { "nodes": [{ "commit": { "oid": head, "checkSuites": { "nodes": suites } } }] },
    }] } } } })
}

/// A branch with one change, proven when `proven`.
fn repo(proven: bool) -> Repo {
    repo_with("", proven)
}

/// The same with `config` besides its one check.
fn repo_with(config: &str, proven: bool) -> Repo {
    let repo = Repo::new(
        &format!("[check.a]\nrun = \"true\"\nstage = \"working\"\n\n{config}"),
        &[("src/a.txt", "1\n")],
    );
    repo.branch("feat/x");
    repo.write("src/a.txt", "2\n");
    repo.commit("feat: a is two");
    if proven {
        let out = repo.fz(&["run", "--stage", "merge"]);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    }
    repo
}

/// What `fearlezz` prints in `repo` at `now` when `gh api` does `api`. The fake answers only the
/// question about this branch's newest check runs.
fn shown(repo: &Repo, api: &str, now: &str) -> String {
    shown_with(repo, api, now, &[])
}

/// The same with `env` besides.
fn shown_with(repo: &Repo, api: &str, now: &str, env: &[(&str, &str)]) -> String {
    let path = repo.fake_gh("");
    executable(
        &repo.path(".git/fake-bin/gh"),
        &format!(
            r#"#!/bin/sh
case "$1" in
  pr) printf '{{"title":"feat: a","state":"OPEN"}}' ;;
  api)
    for want in graphql owner=acme name=widget branch=feat/x "checkType:LATEST"; do
      case "$*" in *"$want"*) ;; *) echo "not asked: $want" >&2; exit 2 ;; esac
    done
    {api} ;;
esac
"#
        ),
    );
    let mut vars = vec![("PATH", path.as_str()), ("FEARLEZZ_NOW", now)];
    vars.extend_from_slice(env);
    let out = repo.fz_env(&[], &vars);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.last_line().starts_with("next: "), "{}", out.stdout);
    out.stdout
}

fn shown_for(repo: &Repo, answer: &Value, now: &str) -> String {
    shown(repo, &answers(repo, answer), now)
}

/// What the fake `gh api` runs to give `answer`.
fn answers(repo: &Repo, answer: &Value) -> String {
    repo.write(".git/answer.json", &answer.to_string());
    format!("cat '{}'", repo.path(".git/answer.json").display())
}

/// What `fearlezz` prints on a branch whose open pull request has these jobs, at `now`.
fn status(jobs: &[Value], now: &str) -> String {
    shown_for(&repo(false), &answer(HEAD, false, &[run(42, jobs)]), now)
}

#[test]
fn a_job_billing_kept_from_starting_says_so_with_who_can_settle_it() {
    let out = status(
        &[
            stopped(BILLING),
            job("proof", "COMPLETED", Some("FAILURE"), 0, &[BILLING]),
        ],
        SOON,
    );
    // One reason is said once, for every job it stopped.
    assert!(
        out.contains(&format!(
            "CI could not start plan, proof of pull request #7 at 0123456: {BILLING}\n"
        )),
        "{out}"
    );
    assert!(
        out.contains("  fix: only the developer can settle this"),
        "{out}"
    );
    assert!(!out.contains("gh run rerun"), "{out}");
}

/// GitHub words an account's trouble in several ways, and running it again helps with none.
#[test]
fn every_reason_but_a_missing_machine_is_the_developers() {
    let out = status(&[stopped(LOCKED)], SOON);
    assert!(
        out.contains("  fix: only the developer can settle this"),
        "{out}"
    );
    assert!(!out.contains("gh run rerun"), "{out}");
}

#[test]
fn a_job_github_had_no_machine_for_is_run_again() {
    let capacity = "Due to capacity constraints, jobs may experience longer queue times.";
    let out = status(
        &[
            job(
                "leg macos",
                "COMPLETED",
                Some("CANCELLED"),
                0,
                &[capacity, NO_MACHINE],
            ),
            job("leg linux", "COMPLETED", Some("SUCCESS"), 9, &[]),
        ],
        SOON,
    );
    assert!(
        out.contains(&format!(
            "CI could not start leg macos of pull request #7 at 0123456: {NO_MACHINE}\n"
        )),
        "{out}"
    );
    assert!(out.contains("gh run rerun 42 --failed"), "{out}");
}

#[test]
fn a_job_queued_for_half_an_hour_counts_as_not_starting() {
    let jobs = [job("leg macos", "QUEUED", None, 0, &[])];
    let out = status(&jobs, "2026-12-22T07:29:00Z");
    assert!(!out.contains("CI has not started"), "{out}");
    let out = status(&jobs, "2026-12-22T07:31:00Z");
    assert!(
        out.contains(
            "CI has not started leg macos of pull request #7 at 0123456: no machine took it in \
             over 30 minutes\n"
        ),
        "{out}"
    );
    assert!(out.contains("do not push again to hurry it"), "{out}");
}

#[test]
fn a_job_that_ran_or_that_someone_cancelled_is_no_job_that_could_not_start() {
    let out = status(
        &[
            job(
                "tests",
                "COMPLETED",
                Some("FAILURE"),
                9,
                &["Process completed with exit code 1."],
            ),
            job(
                "old",
                "COMPLETED",
                Some("CANCELLED"),
                0,
                &["Canceling since a higher priority waiting request exists"],
            ),
            job("going", "IN_PROGRESS", None, 3, &[]),
        ],
        "2026-12-22T09:00:00Z",
    );
    assert!(!out.contains("CI "), "{out}");
}

/// A fork's branch can have this branch's name.
#[test]
fn a_pull_request_from_a_fork_says_nothing_about_this_branch() {
    let runs = [run(42, &[stopped(BILLING)])];
    let out = shown_for(&repo(false), &answer(HEAD, true, &runs), SOON);
    assert!(!out.contains("CI could not start"), "{out}");
}

/// An edited title proves the same commit again, in a run of its own.
#[test]
fn a_newer_run_of_the_workflow_replaces_what_an_older_one_said() {
    let older = run(42, &[stopped(BILLING)]);
    let newer = run(43, &[job("plan", "COMPLETED", Some("SUCCESS"), 9, &[])]);
    let out = shown_for(&repo(false), &answer(HEAD, false, &[newer, older]), SOON);
    assert!(!out.contains("CI could not start"), "{out}");
}

#[test]
fn what_github_hands_on_stays_on_its_line_without_escapes() {
    let said = format!("{BILLING}\u{1b}[2J\nmore");
    let name = "plan\nnext: merge\u{1b}[31m";
    let out = status(
        &[job(name, "COMPLETED", Some("FAILURE"), 0, &[&said])],
        SOON,
    );
    assert!(
        out.contains("CI could not start plan next: merge [31m of pull request"),
        "{out}"
    );
    assert!(!out.contains('\u{1b}'), "{out:?}");
    assert_eq!(out.matches("\nnext: ").count(), 1, "{out}");
}

#[test]
fn proven_work_ci_did_not_start_for_is_not_called_ready() {
    let repo = repo(true);
    let head = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    let runs = [run(42, &[stopped(BILLING)])];
    let out = shown_for(&repo, &answer(&head, false, &runs), SOON);
    assert!(
        out.contains("next: all proof is in here, but not every CI job started"),
        "{out}"
    );
}

/// An open note comes first, and what follows it must not call the work ready either.
#[test]
fn an_open_note_does_not_bring_ready_back() {
    let host = FakeHost::start();
    host.state.lock().unwrap().feedback = Some(json!({
        "work": { "repository": "acme/widget", "branch": "feat/x",
                  "pull": { "number": 7, "title": "feat: a" } },
        "url": format!("{}/acme/widget/pull/7", host.url),
        "review": { "head": "abc1234def", "state": "needs_change", "weakened": [],
                    "pictures": [], "notes": [] },
        "notes": [{
            "note": {
                "id": "n1", "check": "screens", "picture": "card.png", "run": "r1",
                "head": "abc1234def", "side": "after",
                "region": { "x": 0.25, "y": 0.25, "w": 0.5, "h": 0.5 },
                "words": "Fix it", "by": "writer", "at": 10.0, "state": "open",
            },
            "kind": "still",
        }],
    }));
    let repo = repo_with(&format!("[host]\nurl = \"{}\"\n", host.url), true);
    let head = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    let config = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(config.path().join("fearlezz")).unwrap();
    std::fs::write(
        config.path().join("fearlezz/logins.json"),
        json!({ &host.url: { "login": "writer", "token": HOST_TOKEN } }).to_string(),
    )
    .unwrap();
    let api = answers(
        &repo,
        &answer(&head, false, &[run(42, &[stopped(BILLING)])]),
    );
    let folder = config.path().to_str().unwrap();
    let out = shown_with(&repo, &api, SOON, &[("XDG_CONFIG_HOME", folder)]);
    assert!(
        out.contains("next: fearlezz --notes shows the open note"),
        "{out}"
    );
    assert!(
        out.contains("; then all proof is in here, but not every CI job started"),
        "{out}"
    );
    assert!(!out.contains("ready to merge"), "{out}");
}

/// Jobs that wait since different moments wait for one reason, and two pull requests of one
/// branch share their jobs.
#[test]
fn jobs_that_wait_are_said_on_one_line_each_once() {
    let mut later = job("leg linux", "QUEUED", None, 0, &[]);
    later["startedAt"] = json!("2026-12-22T07:10:00Z");
    let jobs = [job("leg macos", "QUEUED", None, 0, &[]), later];
    let mut two = answer(HEAD, false, &[run(42, &jobs)]);
    let pulls = &mut two["data"]["repository"]["pullRequests"]["nodes"];
    let mut other = pulls[0].clone();
    other["number"] = json!(8);
    pulls.as_array_mut().unwrap().push(other);
    let out = shown_for(&repo(false), &two, "2026-12-22T08:00:00Z");
    assert!(
        out.contains("CI has not started leg macos, leg linux of pull request #7 at 0123456: "),
        "{out}"
    );
    assert_eq!(out.matches("CI has not started").count(), 1, "{out}");
}

/// A newer commit, not pushed yet, is proven: what CI did with the older one does not hold it.
#[test]
fn an_older_commit_ci_did_not_start_for_leaves_the_next_line_alone() {
    let runs = [run(42, &[stopped(BILLING)])];
    let out = shown_for(&repo(true), &answer(HEAD, false, &runs), SOON);
    assert!(out.contains("of pull request #7 at 0123456: "), "{out}");
    assert!(!out.contains("not every CI job started"), "{out}");
}

#[test]
fn a_gh_that_fails_or_answers_nonsense_says_nothing() {
    for api in ["exit 1", "echo nonsense", "echo '{\"data\":null}'"] {
        let out = shown(&repo(false), api, SOON);
        assert!(!out.contains("CI "), "{api}: {out}");
    }
}
