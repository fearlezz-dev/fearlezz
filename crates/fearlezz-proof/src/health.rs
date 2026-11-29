//! How a repository's proof holds up over its recent CI runs: each check's failures and time,
//! and the tests that passed only when run again. The host reads the runs; this only counts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Check, Ran};

/// The health of a repository's proof over `runs` recent CI runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Health {
    /// How many runs it counts.
    pub runs: u32,
    /// Each check that ran in them, slowest typical time first.
    pub checks: Vec<CheckHealth>,
    /// Each test that passed only when run again, most often first.
    pub flaky: Vec<FlakyTest>,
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

/// Each check's failures and times, by its id and platform.
type Tally<'a> = BTreeMap<(&'a str, Option<&'a str>), (u32, Vec<f64>)>;

impl Health {
    /// The health of `runs`, each when it opened (in seconds since the epoch) with its checks'
    /// entries, newest first.
    #[must_use]
    pub fn of(runs: &[(f64, Vec<Check>)]) -> Health {
        let mut checks: Tally<'_> = BTreeMap::new();
        let mut flaky: BTreeMap<(&str, &str), FlakyTest> = BTreeMap::new();
        for (opened, entries) in runs {
            for check in entries
                .iter()
                .filter(|c| c.reused.is_none() && c.outcome != Ran::NotRun)
            {
                let (failed, times) = checks
                    .entry((&check.id, check.platform.as_deref()))
                    .or_default();
                *failed += u32::from(check.outcome == Ran::Failed);
                times.push(check.seconds);
                for case in check.cases.iter().filter(|c| c.flaky) {
                    let test = flaky
                        .entry((&check.id, &case.name))
                        .or_insert_with(|| FlakyTest {
                            check: check.id.clone(),
                            name: case.name.clone(),
                            times: 0,
                            last: *opened,
                        });
                    test.times += 1;
                    test.last = test.last.max(*opened);
                }
            }
        }
        let mut checks: Vec<CheckHealth> = checks
            .into_iter()
            .map(|((id, platform), (failed, times))| {
                let newest = times.first().copied().unwrap_or_default();
                let mut sorted = times.clone();
                sorted.sort_by(f64::total_cmp);
                CheckHealth {
                    id: id.to_owned(),
                    platform: platform.map(str::to_owned),
                    ran: u32::try_from(times.len()).unwrap_or(u32::MAX),
                    failed,
                    median: sorted.get(sorted.len() / 2).copied().unwrap_or_default(),
                    slowest: sorted.last().copied().unwrap_or_default(),
                    newest,
                }
            })
            .collect();
        checks.sort_by(|a, b| {
            b.median
                .total_cmp(&a.median)
                .then_with(|| a.id.cmp(&b.id))
                .then_with(|| a.platform.cmp(&b.platform))
        });
        let mut flaky: Vec<FlakyTest> = flaky.into_values().collect();
        flaky.sort_by(|a, b| {
            b.times
                .cmp(&a.times)
                .then_with(|| b.last.total_cmp(&a.last))
        });
        Health {
            runs: u32::try_from(runs.len()).unwrap_or(u32::MAX),
            checks,
            flaky,
        }
    }
}
