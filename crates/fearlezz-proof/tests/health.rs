//! How a repository's proof holds up over its recent CI runs.

use std::collections::BTreeMap;

use fearlezz_proof::health::{
    CheckHealth, CiJob, Counted, FailingTest, FlakyTest, Flip, Health, Lane, LaneCheck, Mark,
    RunHealth,
};
use fearlezz_proof::{Case, Check, Ran};
use serde_json::json;

fn check(id: &str, outcome: Ran, seconds: f64, flaky: &[&str], reused: bool) -> Check {
    let mut value = json!({
        "id": id,
        "run": "true",
        "stage": "working",
        "outcome": outcome,
        "seconds": seconds,
    });
    if reused {
        value["reused"] = json!("https://example.com/run");
    }
    let mut check: Check = serde_json::from_value(value).expect("a check");
    check.cases = flaky
        .iter()
        .map(|name| Case {
            name: (*name).to_owned(),
            file: None,
            failed: false,
            flaky: true,
            output: None,
        })
        .collect();
    check
}

fn counted(at: f64, checks: Vec<Check>) -> Counted {
    Counted {
        at,
        took: 60.0,
        branch: "main".into(),
        path: "/owner/repo/work/main".into(),
        checks,
        job: CiJob {
            attempt: format!("{at}/1"),
            name: "proof".into(),
            gate: false,
            planned: vec![],
        },
        started: BTreeMap::new(),
    }
}

/// A run of the attempt `attempt` on the job `name`, opened `at` and ending `took` later, its
/// checks starting at the given times.
fn on_job(attempt: &str, name: &str, at: f64, took: f64, checks: Vec<(Check, f64)>) -> Counted {
    Counted {
        at,
        took,
        branch: "main".into(),
        path: "/owner/repo/work/main".into(),
        started: checks
            .iter()
            .map(|(c, from)| (c.id.clone(), *from))
            .collect(),
        checks: checks.into_iter().map(|(c, _)| c).collect(),
        job: CiJob {
            attempt: attempt.into(),
            name: name.into(),
            gate: false,
            planned: vec![],
        },
    }
}

/// The run as a leg of a proof split over `planned`.
fn planned(mut run: Counted, planned: &[&str]) -> Counted {
    run.job.planned = planned.iter().map(|l| (*l).to_owned()).collect();
    run
}

fn failing(mut check: Check, names: &[&str]) -> Check {
    check.cases.extend(names.iter().map(|name| Case {
        name: (*name).to_owned(),
        file: None,
        failed: true,
        flaky: false,
        output: None,
    }));
    check
}

#[test]
fn checks_count_their_failures_and_times_and_flaky_tests_how_often() {
    let runs = vec![
        counted(
            300.0,
            vec![
                check("tests", Ran::Passed, 40.0, &["a::b"], false),
                check("lint", Ran::Passed, 5.0, &[], true),
            ],
        ),
        counted(
            200.0,
            vec![
                check("tests", Ran::Failed, 90.0, &["a::b", "c::d"], false),
                check("lint", Ran::Failed, 4.0, &[], false),
            ],
        ),
        counted(
            100.0,
            vec![
                check("tests", Ran::Passed, 50.0, &[], false),
                check("look", Ran::NotRun, 0.0, &[], false),
            ],
        ),
    ];
    let health = Health::of(&runs);
    assert_eq!(health.runs, 3, "every run counts");
    assert_eq!(
        health.checks,
        vec![
            CheckHealth {
                id: "tests".into(),
                platform: None,
                ran: 3,
                failed: 1,
                median: 50.0,
                slowest: 90.0,
                newest: 40.0,
                trail: vec![
                    Mark::Passed { seconds: 40.0 },
                    Mark::Failed { seconds: 90.0 },
                    Mark::Passed { seconds: 50.0 },
                ],
            },
            // The reused pass never ran, and a check that could not run here is not counted.
            CheckHealth {
                id: "lint".into(),
                platform: None,
                ran: 1,
                failed: 1,
                median: 4.0,
                slowest: 4.0,
                newest: 4.0,
                trail: vec![Mark::Reused, Mark::Failed { seconds: 4.0 }, Mark::Absent],
            },
        ]
    );
    assert_eq!(
        health.flaky,
        vec![
            FlakyTest {
                check: "tests".into(),
                name: "a::b".into(),
                times: 2,
                last: 300.0,
            },
            FlakyTest {
                check: "tests".into(),
                name: "c::d".into(),
                times: 1,
                last: 200.0,
            },
        ]
    );
}

/// `check` having read the inputs `key`.
fn read(key: &str, mut check: Check) -> Check {
    check.key = Some(key.to_owned());
    check
}

#[test]
fn a_check_that_passed_and_failed_on_the_same_inputs_flips() {
    let ran = |id: &str, outcome: Ran| check(id, outcome, 1.0, &[], false);
    let mut broken = counted(300.0, vec![read("a", ran("tests", Ran::Failed))]);
    broken.path = "/owner/repo/work/feat%2Fx".into();
    let runs = vec![
        counted(
            400.0,
            vec![
                read("a", ran("tests", Ran::Passed)),
                read("c", ran("lint", Ran::Passed)),
            ],
        ),
        broken,
        counted(
            200.0,
            vec![
                read("b", ran("tests", Ran::Failed)),
                read("d", ran("lint", Ran::Failed)),
            ],
        ),
        counted(100.0, vec![read("b", ran("tests", Ran::Passed))]),
    ];
    assert_eq!(
        Health::of(&runs).flips,
        vec![Flip {
            check: "tests".into(),
            times: 2,
            last: 300.0,
            path: "/owner/repo/work/feat%2Fx".into(),
        }],
        "lint failed on other inputs than it passed on; last and path say where tests last failed"
    );
}

#[test]
fn only_two_answers_about_the_same_inputs_are_a_flip() {
    let ran = |outcome: Ran| read("a", check("tests", outcome, 1.0, &[], false));
    let flips = |other: Check| {
        let runs = [
            counted(2.0, vec![ran(Ran::Failed)]),
            counted(1.0, vec![other]),
        ];
        !Health::of(&runs).flips.is_empty()
    };
    assert!(flips(ran(Ran::Passed)));
    assert!(!flips(ran(Ran::Failed)));
    assert!(!flips(ran(Ran::NotRun)));
    // A reused pass is another run's answer, on inputs that run counts for itself.
    assert!(!flips(read(
        "a",
        check("tests", Ran::Passed, 0.0, &[], true)
    )));
    // Without the hash of what it read nobody can say the inputs were the same.
    assert!(!flips(check("tests", Ran::Passed, 1.0, &[], false)));
    // The same files on another platform are another question.
    let mut macos = ran(Ran::Passed);
    macos.platform = Some("macos".into());
    assert!(!flips(macos));

    // A check that never got going, such as without its secret, gave no answer.
    let mut unasked = ran(Ran::Failed);
    unasked.no_answer = true;
    let runs = [
        counted(2.0, vec![unasked]),
        counted(1.0, vec![ran(Ran::Passed)]),
    ];
    assert_eq!(Health::of(&runs).flips, []);

    // A scheduled check asks real servers too, which change with nothing here changed.
    let nightly = |outcome: Ran| {
        let mut check = ran(outcome);
        check.scheduled = true;
        check
    };
    let runs = [
        counted(2.0, vec![nightly(Ran::Failed)]),
        counted(1.0, vec![nightly(Ran::Passed)]),
    ];
    assert_eq!(Health::of(&runs).flips, []);
}

#[test]
fn a_check_on_two_platforms_is_timed_on_each_apart() {
    let on = |platform: &str, seconds: f64| {
        let mut c = check("tests", Ran::Passed, seconds, &[], false);
        c.platform = Some(platform.into());
        c
    };
    let health = Health::of(&[counted(1.0, vec![on("linux", 30.0), on("macos", 300.0)])]);
    let timed: Vec<(Option<&str>, f64)> = health
        .checks
        .iter()
        .map(|c| (c.platform.as_deref(), c.median))
        .collect();
    assert_eq!(timed, [(Some("macos"), 300.0), (Some("linux"), 30.0)]);
}

#[test]
fn each_run_says_what_failed_and_what_was_reused() {
    let mut macos = check("tests", Ran::Failed, 70.0, &[], false);
    macos.platform = Some("macos".into());
    let mut newest = counted(
        300.0,
        vec![
            check("lint", Ran::Failed, 3.0, &[], false),
            macos,
            check("fmt", Ran::Passed, 1.0, &[], true),
        ],
    );
    newest.branch = "feat/x".into();
    newest.path = "/owner/repo/work/feat%2Fx".into();
    newest.took = 120.0;
    let runs = vec![
        newest,
        counted(200.0, vec![check("fmt", Ran::Passed, 2.0, &[], false)]),
    ];
    let health = Health::of(&runs);
    assert_eq!(
        health.history,
        vec![
            RunHealth {
                at: 300.0,
                took: 120.0,
                branch: "feat/x".into(),
                path: "/owner/repo/work/feat%2Fx".into(),
                passed: false,
                failed: vec!["lint".into(), "tests on macos".into()],
                reused: 1,
            },
            RunHealth {
                at: 200.0,
                took: 60.0,
                branch: "main".into(),
                path: "/owner/repo/work/main".into(),
                passed: true,
                failed: vec![],
                reused: 0,
            },
        ],
        "newest first, failures named in run order"
    );
    for c in &health.checks {
        assert_eq!(
            c.trail.len(),
            health.history.len(),
            "{} aligns with the runs",
            c.id
        );
    }
    let lint = health.checks.iter().find(|c| c.id == "lint").expect("lint");
    assert_eq!(
        lint.trail,
        [Mark::Failed { seconds: 3.0 }, Mark::Absent],
        "absent from the run it was not in"
    );
}

#[test]
fn reuses_save_their_checks_typical_time() {
    let runs = vec![
        counted(
            400.0,
            vec![
                check("tests", Ran::Passed, 0.0, &[], true),
                check("look", Ran::Passed, 0.0, &[], true),
            ],
        ),
        counted(300.0, vec![check("tests", Ran::Passed, 0.0, &[], true)]),
        counted(200.0, vec![check("tests", Ran::Passed, 30.0, &[], false)]),
        counted(100.0, vec![check("tests", Ran::Passed, 50.0, &[], false)]),
    ];
    let health = Health::of(&runs);
    assert_eq!(health.reused, 3, "every reused entry counts");
    // The median of 30 and 50 is 50; a look that never ran saves nothing.
    assert_eq!(health.saved, 100.0, "two reuses of tests at its median");
}

#[test]
fn failing_tests_are_named_most_often_first_at_most_ten() {
    let names: Vec<String> = (0..12).map(|i| format!("t{i:02}")).collect();
    let many: Vec<&str> = names.iter().map(String::as_str).collect();
    let runs = vec![
        counted(
            300.0,
            vec![failing(
                check("tests", Ran::Failed, 10.0, &["only::flaky"], false),
                &["a::b"],
            )],
        ),
        counted(
            200.0,
            vec![failing(
                check("tests", Ran::Failed, 10.0, &[], false),
                &many,
            )],
        ),
        counted(
            100.0,
            vec![failing(
                check("tests", Ran::Failed, 10.0, &[], false),
                &["a::b", "t11"],
            )],
        ),
    ];
    let health = Health::of(&runs);
    assert_eq!(health.failing.len(), 10, "at most ten");
    assert_eq!(
        health.failing[0],
        FailingTest {
            check: "tests".into(),
            name: "a::b".into(),
            times: 2,
            last: 300.0,
        },
        "most often first, then most recent"
    );
    assert_eq!(health.failing[1].name, "t11", "twice, last at 200");
    assert!(
        health.failing.iter().all(|t| t.name != "only::flaky"),
        "a test that only passed on a rerun is flaky, not failing"
    );
}

#[test]
fn a_run_spends_its_time_in_one_lane_per_job_timed_from_its_attempts_first_opening() {
    let gate = |attempt: &str, at: f64, took: f64| {
        let mut run = on_job(attempt, "gate", at, took, vec![]);
        run.job.gate = true;
        run
    };
    let legs = ["linux", "macos"];
    let runs = vec![
        // The newest attempt: linux opens first, macos 20 seconds later and paces it, and the
        // gate opens once both ended.
        planned(
            on_job(
                "9/1",
                "linux",
                1000.0,
                100.0,
                vec![
                    (check("tests", Ran::Passed, 60.0, &[], false), 1010.0),
                    (check("fmt", Ran::Passed, 0.0, &[], true), 1000.0),
                ],
            ),
            &legs,
        ),
        planned(
            on_job(
                "9/1",
                "macos",
                1020.0,
                300.0,
                vec![(check("ios", Ran::Failed, 200.0, &[], false), 1040.0)],
            ),
            &legs,
        ),
        planned(gate("9/1", 1325.0, 5.0), &legs),
        // Its failed leg run again: an attempt without linux, so it is not timed.
        planned(
            on_job(
                "9/2",
                "macos",
                5000.0,
                280.0,
                vec![(check("ios", Ran::Passed, 190.0, &[], false), 5010.0)],
            ),
            &legs,
        ),
        // An older attempt, a single job of the same lanes.
        on_job(
            "8/2",
            "linux",
            500.0,
            80.0,
            vec![(check("tests", Ran::Passed, 50.0, &[], false), 520.0)],
        ),
    ];
    let health = Health::of(&runs);
    assert_eq!(
        health.runs, 4,
        "a gate repeats its legs' checks, so it is no run of its own"
    );
    assert_eq!(health.history.len(), 4);
    let time = &health.time;
    assert_eq!(time.attempts, 2, "the rerun of only macos is not timed");
    // The newest attempt took 330 (from 1000 to the gate's end), the older 80: the median of
    // the two is the larger, as every median here is.
    assert_eq!(time.took, 330.0);
    assert_eq!(
        time.lanes,
        vec![
            Lane {
                name: "linux".into(),
                gate: false,
                opens: 0.0,
                ends: 100.0,
                checks: vec![LaneCheck {
                    check: "tests".into(),
                    from: 20.0,
                    seconds: 60.0,
                    ran: 2,
                    failed: 0,
                }],
            },
            Lane {
                name: "macos".into(),
                gate: false,
                opens: 20.0,
                ends: 320.0,
                checks: vec![LaneCheck {
                    check: "ios".into(),
                    from: 40.0,
                    seconds: 200.0,
                    ran: 1,
                    failed: 1,
                }],
            },
            Lane {
                name: "gate".into(),
                gate: true,
                opens: 325.0,
                ends: 330.0,
                checks: vec![],
            },
        ],
        "a reused pass takes no time; the gate comes last"
    );
}
