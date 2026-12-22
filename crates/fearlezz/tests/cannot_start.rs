//! CI that cannot start: GitHub ends a job it never gave a machine, or leaves it queued, and
//! `fearlezz` says so with GitHub's own reason, so an agent stops waiting and does not look for
//! the cause in its change.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;
use serde_json::{Value, json};

const BILLING: &str = "The job was not started because recent account payments have failed or \
                       your spending limit needs to be increased. Please check the 'Billing & \
                       plans' section in your settings";
const NO_MACHINE: &str =
    "The job was not acquired by Runner of type hosted even after multiple attempts";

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

/// What `fearlezz` prints on a branch whose open pull request has these jobs, at `now`.
fn status(jobs: &[Value], now: &str) -> String {
    status_of(jobs, now, false)
}

fn status_of(jobs: &[Value], now: &str, fork: bool) -> String {
    let repo = Repo::new(
        "[check.a]\nrun = \"true\"\nstage = \"working\"\n",
        &[("src/a.txt", "1\n")],
    );
    repo.branch("feat/x");
    repo.write("src/a.txt", "2\n");
    repo.commit("feat: a is two");
    let path = repo.fake_gh("");
    let answer = json!({ "data": { "repository": { "pullRequests": { "nodes": [{
        "number": 7,
        "isCrossRepository": fork,
        "commits": { "nodes": [{ "commit": { "checkSuites": { "nodes": [
            { "app": { "slug": "another-app" }, "workflowRun": null, "checkRuns": { "nodes": [
                job("review", "COMPLETED", Some("CANCELLED"), 0, &["The job was not ours"]),
            ] } },
            { "app": { "slug": "github-actions" }, "workflowRun": { "databaseId": 42 },
              "checkRuns": { "nodes": jobs } },
        ] } } }] },
    }] } } } });
    repo.write(".git/answer.json", &answer.to_string());
    repo.write(
        ".git/fake-bin/gh",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  pr) printf '{{\"title\":\"feat: a\",\"state\":\"OPEN\"}}' ;;\n  \
             api) cat '{}' ;;\nesac\n",
            repo.path(".git/answer.json").display()
        ),
    );
    let out = repo.fz_env(&[], &[("PATH", &path), ("FEARLEZZ_NOW", now)]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.last_line().starts_with("next: "), "{}", out.stdout);
    out.stdout
}

const SOON: &str = "2026-12-22T07:05:00Z";

#[test]
fn a_job_billing_kept_from_starting_says_so_with_who_can_settle_it() {
    let out = status(
        &[
            job("plan", "COMPLETED", Some("FAILURE"), 0, &[BILLING]),
            job("proof", "COMPLETED", Some("FAILURE"), 0, &[BILLING]),
        ],
        SOON,
    );
    // One reason is said once, for every job it stopped.
    assert!(
        out.contains(&format!(
            "CI could not start plan, proof of pull request #7: {BILLING}\n"
        )),
        "{out}"
    );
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
            "CI could not start leg macos of pull request #7: {NO_MACHINE}\n"
        )),
        "{out}"
    );
    assert!(out.contains("gh run rerun 42 --failed"), "{out}");
}

#[test]
fn a_job_queued_for_half_an_hour_counts_as_not_starting() {
    let jobs = [job("leg macos", "QUEUED", None, 0, &[])];
    let out = status(&jobs, "2026-12-22T07:29:00Z");
    assert!(!out.contains("CI could not start"), "{out}");
    let out = status(&jobs, "2026-12-22T07:31:00Z");
    assert!(
        out.contains("CI could not start leg macos of pull request #7: it has waited 31 minutes for a machine\n"),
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
    assert!(!out.contains("CI could not start"), "{out}");
}

/// A fork's branch can have this branch's name.
#[test]
fn a_pull_request_from_a_fork_says_nothing_about_this_branch() {
    let jobs = [job("plan", "COMPLETED", Some("FAILURE"), 0, &[BILLING])];
    assert!(!status_of(&jobs, SOON, true).contains("CI could not start"));
}
