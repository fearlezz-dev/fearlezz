//! How a repository's proof holds up over its recent CI runs: each run and what came of it,
//! each check's failures and time, the tests that failed or passed only when run again, and
//! the time reused passes saved. The host reads the runs; this only counts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Check, Ran};

/// How many failing tests it names at most.
const FAILING: usize = 10;

/// The health of a repository's proof over `runs` recent CI runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Health {
    /// How many runs it counts.
    pub runs: u32,
    /// Each run it counts, newest first.
    pub history: Vec<RunHealth>,
    /// Each check that ran in them, slowest typical time first.
    pub checks: Vec<CheckHealth>,
    /// Each test that passed only when run again, most often first.
    pub flaky: Vec<FlakyTest>,
    /// Each test that failed, most often first and then most recent, at most ten.
    pub failing: Vec<FailingTest>,
    /// How many check entries in the runs were a pass reused from an earlier run.
    pub reused: u32,
    /// The seconds those reuses saved, each at its check's typical time; a check that never
    /// ran in these runs saves nothing it can count.
    pub saved: f64,
}

/// One CI run and what came of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RunHealth {
    /// When it opened, in seconds since the epoch.
    pub at: f64,
    /// How long it took from opening to its last word, in seconds.
    pub took: f64,
    /// The branch it proved.
    pub branch: String,
    /// The path of its work's page on the host.
    pub path: String,
    /// Whether no check failed in it.
    pub passed: bool,
    /// The name of each check that failed in it, in the order it ran them.
    pub failed: Vec<String>,
    /// How many of its checks were a pass reused from an earlier run.
    pub reused: u32,
}

impl RunHealth {
    /// What came of `run`.
    fn of(run: &Counted) -> RunHealth {
        let failed: Vec<String> = run
            .checks
            .iter()
            .filter(|c| c.reused.is_none() && c.outcome == Ran::Failed)
            .map(Check::name)
            .collect();
        RunHealth {
            at: run.at,
            took: run.took,
            branch: run.branch.clone(),
            path: run.path.clone(),
            passed: failed.is_empty(),
            failed,
            reused: small(run.checks.iter().filter(|c| c.reused.is_some()).count()),
        }
    }
}

/// One check on one platform over the runs it ran in; a pass reused from an earlier run does
/// not count.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct CheckHealth {
    /// Its id.
    pub id: String,
    /// The platform it ran on, in a project that names platforms: each times apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// How many times it ran.
    pub ran: u32,
    /// How many of those it failed.
    pub failed: u32,
    /// Its typical time: the median of its times, in seconds.
    pub median: f64,
    /// Its longest time, in seconds.
    pub slowest: f64,
    /// Its time in the newest run it ran in, in seconds.
    pub newest: f64,
    /// What it did in each run, in the order of `history`.
    pub trail: Vec<Mark>,
}

/// What a check did in one run.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "HealthMark"))]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Mark {
    /// It ran and passed.
    Passed {
        /// Its time, in seconds.
        seconds: f64,
    },
    /// It ran and failed.
    Failed {
        /// Its time, in seconds.
        seconds: f64,
    },
    /// A pass reused from an earlier run stood in for it.
    Reused,
    /// It was not in the run, or could not run there.
    Absent,
}

impl Mark {
    /// What `check`, the entry of a run, says it did there.
    fn of(check: &Check) -> Mark {
        if check.reused.is_some() {
            return Mark::Reused;
        }
        match check.outcome {
            Ran::Passed => Mark::Passed {
                seconds: check.seconds,
            },
            Ran::Failed => Mark::Failed {
                seconds: check.seconds,
            },
            Ran::NotRun => Mark::Absent,
        }
    }
}

/// A test that failed and then passed when its runner ran it again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FlakyTest {
    /// The check that ran it.
    pub check: String,
    /// Its name.
    pub name: String,
    /// In how many runs it did.
    pub times: u32,
    /// When it last did, in seconds since the epoch.
    pub last: f64,
}

/// A test that failed in a run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FailingTest {
    /// The check that ran it.
    pub check: String,
    /// Its name.
    pub name: String,
    /// In how many runs it failed.
    pub times: u32,
    /// When it last failed, in seconds since the epoch.
    pub last: f64,
}

/// One CI run as the host read it, what `Health::of` counts.
#[derive(Clone, Debug)]
pub struct Counted {
    /// When it opened, in seconds since the epoch.
    pub at: f64,
    /// How long it took, in seconds.
    pub took: f64,
    /// The branch it proved.
    pub branch: String,
    /// The path of its work's page on the host.
    pub path: String,
    /// Its checks' entries, in the order it ran them.
    pub checks: Vec<Check>,
}

/// A check by its id and platform.
type Key<'a> = (&'a str, Option<&'a str>);

/// Each check's failures and times.
type Tally<'a> = BTreeMap<Key<'a>, (u32, Vec<f64>)>;

/// A test by its check and name, with how often and when it last did what is counted.
type Tests<'a> = BTreeMap<(&'a str, &'a str), (u32, f64)>;

/// Counts the test `name` of `check` in a run opened `at`.
fn count<'a>(tests: &mut Tests<'a>, check: &'a str, name: &'a str, at: f64) {
    let (times, last) = tests.entry((check, name)).or_insert((0, at));
    *times += 1;
    *last = last.max(at);
}

/// The tests counted, most often first and then most recent.
fn sorted(tests: Tests<'_>) -> Vec<(String, String, u32, f64)> {
    let mut tests: Vec<(String, String, u32, f64)> = tests
        .into_iter()
        .map(|((check, name), (times, last))| (check.to_owned(), name.to_owned(), times, last))
        .collect();
    tests.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.3.total_cmp(&a.3)));
    tests
}

/// A count as the model keeps it.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Health {
    /// The health of `runs`, newest first.
    #[must_use]
    pub fn of(runs: &[Counted]) -> Health {
        let mut checks: Tally<'_> = BTreeMap::new();
        let mut flaky: Tests<'_> = BTreeMap::new();
        let mut failing: Tests<'_> = BTreeMap::new();
        for run in runs {
            for check in run
                .checks
                .iter()
                .filter(|c| c.reused.is_none() && c.outcome != Ran::NotRun)
            {
                let (failed, times) = checks
                    .entry((&check.id, check.platform.as_deref()))
                    .or_default();
                *failed += u32::from(check.outcome == Ran::Failed);
                times.push(check.seconds);
                for case in &check.cases {
                    if case.flaky {
                        count(&mut flaky, &check.id, &case.name, run.at);
                    }
                    if case.failed {
                        count(&mut failing, &check.id, &case.name, run.at);
                    }
                }
            }
        }
        let mut checks: Vec<CheckHealth> = checks
            .into_iter()
            .map(|((id, platform), (failed, times))| {
                let newest = times.first().copied().unwrap_or_default();
                let mut sorted = times.clone();
                sorted.sort_by(f64::total_cmp);
                let trail = runs
                    .iter()
                    .map(|run| {
                        run.checks
                            .iter()
                            .find(|c| c.id == id && c.platform.as_deref() == platform)
                            .map_or(Mark::Absent, Mark::of)
                    })
                    .collect();
                CheckHealth {
                    id: id.to_owned(),
                    platform: platform.map(str::to_owned),
                    ran: small(times.len()),
                    failed,
                    median: sorted.get(sorted.len() / 2).copied().unwrap_or_default(),
                    slowest: sorted.last().copied().unwrap_or_default(),
                    newest,
                    trail,
                }
            })
            .collect();
        checks.sort_by(|a, b| {
            b.median
                .total_cmp(&a.median)
                .then_with(|| a.id.cmp(&b.id))
                .then_with(|| a.platform.cmp(&b.platform))
        });
        let reuses = || {
            runs.iter()
                .flat_map(|r| &r.checks)
                .filter(|c| c.reused.is_some())
        };
        let saved = reuses()
            .filter_map(|reuse| {
                checks
                    .iter()
                    .find(|c| c.id == reuse.id && c.platform == reuse.platform)
                    .map(|c| c.median)
            })
            .sum();
        Health {
            runs: small(runs.len()),
            history: runs.iter().map(RunHealth::of).collect(),
            checks,
            flaky: sorted(flaky)
                .into_iter()
                .map(|(check, name, times, last)| FlakyTest {
                    check,
                    name,
                    times,
                    last,
                })
                .collect(),
            failing: sorted(failing)
                .into_iter()
                .take(FAILING)
                .map(|(check, name, times, last)| FailingTest {
                    check,
                    name,
                    times,
                    last,
                })
                .collect(),
            reused: small(reuses().count()),
            saved,
        }
    }
}
