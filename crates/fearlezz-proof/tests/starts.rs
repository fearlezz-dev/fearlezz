//! Which open pull requests wait for someone to let their workflows start on GitHub: only a run
//! GitHub holds for that at the pull request's own newest commit, never one that runs, ended,
//! waits for something else, or was replaced.

use fearlezz_proof::starts::{Open, Run, held, may_wait};

fn run(id: u64) -> Run {
    Run {
        id,
        workflow: 7,
        event: "pull_request".into(),
        status: "completed".into(),
        conclusion: Some("action_required".into()),
        head: "new".into(),
        branch: Some("fix".into()),
        from: Some("someone/site".into()),
        since: id as f64,
    }
}

fn open(number: u64) -> Open {
    Open {
        number,
        title: "A fix".into(),
        url: format!("https://github.com/owner/site/pull/{number}"),
        head: "new".into(),
        branch: "fix".into(),
        from: Some("someone/site".into()),
    }
}

fn ids(pull: &Open, runs: &[Run]) -> Vec<u64> {
    held(pull, runs).iter().map(|r| r.id).collect()
}

fn numbers(runs: &[Run], pulls: &[Open]) -> Vec<u64> {
    may_wait(runs, pulls).iter().map(|p| p.number).collect()
}

#[test]
fn a_run_github_holds_at_the_newest_commit_waits() {
    assert_eq!(ids(&open(1), &[run(1)]), [1]);
    assert_eq!(numbers(&[run(1)], &[open(1)]), [1]);
    // GitHub's names of repositories ignore case.
    let shouted = Run {
        from: Some("Someone/Site".into()),
        ..run(1)
    };
    assert_eq!(ids(&open(1), &[shouted]), [1]);
}

#[test]
fn a_pull_request_of_the_repository_itself_waits_too() {
    // One a bot or GitHub's own agent opened.
    let from = Some("owner/site".to_owned());
    let own = Open {
        from: from.clone(),
        ..open(1)
    };
    assert_eq!(ids(&own, &[Run { from, ..run(1) }]), [1]);
}

#[test]
fn ci_that_runs_ended_or_waits_for_something_else_is_no_start_approval() {
    for (status, conclusion) in [
        ("queued", None),
        ("requested", None),
        ("pending", None),
        ("in_progress", None),
        // An environment's reviewers or its wait timer.
        ("waiting", None),
        ("completed", Some("success")),
        // What GitHub makes of one nobody approved for 30 days.
        ("completed", Some("failure")),
        ("completed", Some("cancelled")),
        ("completed", Some("stale")),
        ("completed", None),
        // Says two things at once.
        ("waiting", Some("action_required")),
    ] {
        let other = Run {
            status: status.into(),
            conclusion: conclusion.map(Into::into),
            ..run(1)
        };
        assert!(
            ids(&open(1), &[other]).is_empty(),
            "{status} {conclusion:?}"
        );
    }
}

#[test]
fn only_a_run_a_pull_request_started_waits_for_its_start() {
    for event in [
        "push",
        "pull_request_target",
        "workflow_dispatch",
        "schedule",
        "dynamic",
    ] {
        let other = Run {
            event: event.into(),
            ..run(1)
        };
        assert!(ids(&open(1), &[other]).is_empty(), "{event}");
    }
}

#[test]
fn a_run_of_an_older_commit_or_another_branch_is_not_the_pull_requests() {
    let others = [
        Run {
            head: "old".into(),
            ..run(1)
        },
        Run {
            branch: Some("other".into()),
            ..run(1)
        },
        Run {
            branch: None,
            ..run(1)
        },
        Run {
            from: Some("other/site".into()),
            ..run(1)
        },
        Run {
            from: None,
            ..run(1)
        },
    ];
    for other in others {
        assert!(
            ids(&open(1), std::slice::from_ref(&other)).is_empty(),
            "{other:?}"
        );
        assert!(
            numbers(std::slice::from_ref(&other), &[open(1)]).is_empty(),
            "{other:?}"
        );
    }
    // A fork that is gone names nothing to match.
    let gone = Open {
        from: None,
        ..open(1)
    };
    assert!(
        ids(
            &gone,
            &[Run {
                from: None,
                ..run(1)
            }]
        )
        .is_empty()
    );
}

#[test]
fn a_newer_run_of_the_same_workflow_replaces_a_held_one() {
    let going = Run {
        status: "in_progress".into(),
        conclusion: None,
        ..run(2)
    };
    // Whatever order GitHub lists them in.
    assert!(ids(&open(1), &[going.clone(), run(1)]).is_empty());
    assert!(ids(&open(1), &[run(1), going.clone()]).is_empty());
    // Another workflow's run replaces nothing.
    let other = Run {
        workflow: 8,
        ..going
    };
    assert_eq!(ids(&open(1), &[other, run(1)]), [1]);
    // Of two held runs of one workflow only the newest is left to start.
    assert_eq!(ids(&open(1), &[run(1), run(2)]), [2]);
}

#[test]
fn two_pull_requests_from_one_branch_leave_it_unclear_which_waits() {
    assert!(numbers(&[run(1)], &[open(1), open(2)]).is_empty());
    let other = Open {
        branch: "more".into(),
        ..open(3)
    };
    assert_eq!(numbers(&[run(1)], &[open(1), other]), [1]);
}
