//! How a repository's proof holds up over its recent CI runs.

use fearlezz_proof::health::{
    CheckHealth, Counted, FailingTest, FlakyTest, Health, Mark, RunHealth,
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
    }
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
