//! How a repository's proof holds up over its recent CI runs.

use fearlezz_proof::health::{CheckHealth, FlakyTest, Health};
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

#[test]
fn checks_count_their_failures_and_times_and_flaky_tests_how_often() {
    let runs = vec![
        (
            300.0,
            vec![
                check("tests", Ran::Passed, 40.0, &["a::b"], false),
                check("lint", Ran::Passed, 5.0, &[], true),
            ],
        ),
        (
            200.0,
            vec![
                check("tests", Ran::Failed, 90.0, &["a::b", "c::d"], false),
                check("lint", Ran::Failed, 4.0, &[], false),
            ],
        ),
        (
            100.0,
            vec![
                check("tests", Ran::Passed, 50.0, &[], false),
                check("look", Ran::NotRun, 0.0, &[], false),
            ],
        ),
    ];
    let health = Health::of(&runs);
    assert_eq!(health.runs, 3);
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
    let health = Health::of(&[(1.0, vec![on("linux", 30.0), on("macos", 300.0)])]);
    let timed: Vec<(Option<&str>, f64)> = health
        .checks
        .iter()
        .map(|c| (c.platform.as_deref(), c.median))
        .collect();
    assert_eq!(timed, [(Some("macos"), 300.0), (Some("linux"), 30.0)]);
}
