//! How a repository's proof holds up over its recent CI runs: each run and what came of it,
//! each check's failures and time, the checks that passed and failed on the same inputs, the
//! tests that failed or passed only when run again, the time reused passes saved, and how a run
//! spends its time over its CI jobs. The host reads the runs; this only counts.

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
    /// Each check that passed and failed on the same inputs, most often first.
    pub flips: Vec<Flip>,
    /// Each test that passed only when run again, most often first.
    pub flaky: Vec<FlakyTest>,
    /// Each test that failed, most often first and then most recent, at most ten.
    pub failing: Vec<FailingTest>,
    /// How many check entries in the runs were a pass reused from an earlier run.
    pub reused: u32,
    /// The seconds those reuses saved, each at its check's typical time; a check that never
    /// ran in these runs saves nothing it can count.
    pub saved: f64,
    /// How a run spends its time over its CI jobs.
    pub time: Spend,
}

/// How a run spends its time: one lane per CI job of a workflow attempt, every time a median
/// over the attempts, in seconds from the attempt's first opening. The time before that, the
/// runner's queue and setup until Fearlezz opens, the host never hears of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Spend {
    /// How many workflow attempts it times.
    pub attempts: u32,
    /// How long an attempt typically took, from its first opening to its last word.
    pub took: f64,
    /// Each job's lane, those opening first first, the gate of a split proof last.
    pub lanes: Vec<Lane>,
}

/// One CI job's lane: when it opens and ends, and each check it ran on the way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Lane {
    /// The job: the leg it ran, or its id in the workflow.
    pub name: String,
    /// Whether it is the gate of a split proof, which opens once the legs ended and combines
    /// their proofs.
    pub gate: bool,
    /// When it opens.
    pub opens: f64,
    /// When it says its last word.
    pub ends: f64,
    /// Each check it ran, the first to start first; a reused pass takes no time and is left out.
    pub checks: Vec<LaneCheck>,
}

/// One check in a lane.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct LaneCheck {
    /// Its name, with its platform when it names one.
    pub check: String,
    /// When it starts.
    pub from: f64,
    /// How long it runs.
    pub seconds: f64,
    /// In how many attempts it ran.
    pub ran: u32,
    /// In how many of those it failed.
    pub failed: u32,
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

/// A check that passed in one run and failed in another though it read the same inputs on the
/// same platform: it is flaky, or reads something nobody declared. A scheduled check is left out,
/// since the real infrastructure it relies on changes by itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Flip {
    /// Its name, with its platform when it names one.
    pub check: String,
    /// On how many different inputs it gave both answers.
    pub times: u32,
    /// When it last failed on any of those, in seconds since the epoch.
    pub last: f64,
    /// The path of the work's page where it did.
    pub path: String,
}

/// What a check answered about the same inputs over the runs.
#[derive(Default)]
struct Answers<'a> {
    passed: bool,
    /// The newest run it failed in.
    failed: Option<&'a Counted>,
}

/// The checks that flip in `runs`, given newest first.
fn flips(runs: &[&Counted]) -> Vec<Flip> {
    let mut answers: BTreeMap<(String, &str), Answers<'_>> = BTreeMap::new();
    for run in runs {
        for check in &run.checks {
            let Some(key) = check.key.as_deref() else {
                continue;
            };
            if check.reused.is_some()
                || check.scheduled
                || check.no_answer
                || check.outcome == Ran::NotRun
            {
                continue;
            }
            let answer = answers.entry((check.name(), key)).or_default();
            if check.outcome == Ran::Passed {
                answer.passed = true;
            } else {
                answer.failed.get_or_insert(run);
            }
        }
    }
    let mut both: Vec<(String, &Counted)> = answers
        .into_iter()
        .filter(|(_, a)| a.passed)
        .filter_map(|((check, _), a)| Some((check, a.failed?)))
        .collect();
    // Each check's newest failure first: the one to open.
    both.sort_by(|(_, a), (_, b)| b.at.total_cmp(&a.at));
    let mut flips: Vec<Flip> = Vec::new();
    for (check, failed) in both {
        if let Some(flip) = flips.iter_mut().find(|f| f.check == check) {
            flip.times += 1;
        } else {
            flips.push(Flip {
                check,
                times: 1,
                last: failed.at,
                path: failed.path.clone(),
            });
        }
    }
    // Stable, so the newest stays first among equals.
    flips.sort_by_key(|f| std::cmp::Reverse(f.times));
    flips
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
    /// The CI job it was.
    pub job: CiJob,
    /// When each of its checks started, by id, in seconds since the epoch.
    pub started: BTreeMap<String, f64>,
}

/// The CI job a run was.
#[derive(Clone, Debug)]
pub struct CiJob {
    /// Its workflow run and attempt, the same for every job of one attempt.
    pub attempt: String,
    /// Its lane: the leg it ran, or its id in the workflow.
    pub name: String,
    /// Whether it is the gate of a split proof.
    pub gate: bool,
    /// Every leg its attempt's plan made, for a split proof: an attempt missing one (a rerun
    /// of only the failed legs, or one the window of runs cut) is timed from the wrong opening,
    /// so it is left out of how a run spends its time.
    pub planned: Vec<String>,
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

/// The median of `times`, the upper one of an even count; none is 0.
fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times.get(times.len() / 2).copied().unwrap_or_default()
}

/// What one lane gathers over the attempts: its openings and ends, and each check's starts,
/// times and failures.
#[derive(Default)]
struct Gathered {
    gate: bool,
    opens: Vec<f64>,
    ends: Vec<f64>,
    checks: BTreeMap<String, (Vec<f64>, Vec<f64>, u32)>,
}

impl Spend {
    /// How the runs `runs`, gates among them, spend their time.
    fn of(runs: &[Counted]) -> Spend {
        let mut attempts: BTreeMap<&str, Vec<&Counted>> = BTreeMap::new();
        for run in runs {
            attempts.entry(&run.job.attempt).or_default().push(run);
        }
        let mut lanes: BTreeMap<&str, Gathered> = BTreeMap::new();
        let mut took = Vec::new();
        // Only an attempt that holds every leg its plan made shows how a run spends its time.
        attempts.retain(|_, jobs| {
            jobs.iter()
                .flat_map(|r| &r.job.planned)
                .all(|leg| jobs.iter().any(|r| r.job.name == *leg))
        });
        for jobs in attempts.values() {
            let origin = jobs.iter().map(|r| r.at).fold(f64::INFINITY, f64::min);
            took.push(
                jobs.iter()
                    .map(|r| r.at + r.took - origin)
                    .fold(0.0, f64::max),
            );
            for run in jobs {
                let lane = lanes.entry(&run.job.name).or_default();
                lane.gate |= run.job.gate;
                lane.opens.push(run.at - origin);
                lane.ends.push(run.at + run.took - origin);
                for check in run
                    .checks
                    .iter()
                    .filter(|c| c.reused.is_none() && c.outcome != Ran::NotRun)
                {
                    let Some(started) = run.started.get(&check.id) else {
                        continue;
                    };
                    let (from, seconds, failed) = lane.checks.entry(check.name()).or_default();
                    from.push(started - origin);
                    seconds.push(check.seconds);
                    *failed += u32::from(check.outcome == Ran::Failed);
                }
            }
        }
        let mut lanes: Vec<Lane> = lanes
            .into_iter()
            .map(|(name, g)| {
                let mut checks: Vec<LaneCheck> = g
                    .checks
                    .into_iter()
                    .map(|(check, (from, seconds, failed))| LaneCheck {
                        check,
                        ran: small(from.len()),
                        from: median(from),
                        seconds: median(seconds),
                        failed,
                    })
                    .collect();
                checks.sort_by(|a, b| {
                    a.from
                        .total_cmp(&b.from)
                        .then_with(|| a.check.cmp(&b.check))
                });
                Lane {
                    name: name.to_owned(),
                    gate: g.gate,
                    opens: median(g.opens),
                    ends: median(g.ends),
                    checks,
                }
            })
            .collect();
        lanes.sort_by(|a, b| {
            a.gate
                .cmp(&b.gate)
                .then_with(|| a.opens.total_cmp(&b.opens))
                .then_with(|| a.name.cmp(&b.name))
        });
        Spend {
            attempts: small(attempts.len()),
            took: median(took),
            lanes,
        }
    }
}

/// A count as the model keeps it.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Health {
    /// The health of `runs`, newest first. A gate, which combines a split proof's legs, only
    /// shows in how a run spends its time.
    #[must_use]
    pub fn of(all: &[Counted]) -> Health {
        let runs: Vec<&Counted> = all.iter().filter(|r| !r.job.gate).collect();
        let mut checks: Tally<'_> = BTreeMap::new();
        let mut flaky: Tests<'_> = BTreeMap::new();
        let mut failing: Tests<'_> = BTreeMap::new();
        for run in &runs {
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
            flips: flips(&runs),
            runs: small(runs.len()),
            history: runs.iter().copied().map(RunHealth::of).collect(),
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
            time: Spend::of(all),
        }
    }
}
