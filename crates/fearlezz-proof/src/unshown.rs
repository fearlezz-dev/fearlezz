//! What a proof does not show, though it can still pass: the one list a person who did not
//! watch reads to know what a green proof leaves open. Everything here is a warning; what keeps
//! a commit from being proven is a blocker ([`Proof::blockers`]) and is never said here too.
//! Derived from the proof, never stored.

use serde::{Deserialize, Serialize};

use crate::{DID_NOT_RUN_FIX, Item, Proof, Ran, Verdict, test_names};

/// What a change says it does, by its title or commits, when a test should show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Claim {
    /// It fixes a bug (`fix:`).
    Fix,
    /// It adds behavior (`feat:`).
    Feature,
}

/// One thing a proof does not show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Unshown {
    /// The change's tests do not show what it claims: none of them fails without it.
    Claim {
        /// What it claims.
        claim: Claim,
        /// Each check whose tests it changed, and why they show nothing.
        weak: Vec<Weak>,
    },
    /// A check did not run, so nothing says whether it holds.
    NotRun {
        /// The check.
        check: String,
        /// Why it did not run.
        why: String,
    },
}

/// A check whose changed tests do not show the change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Weak {
    /// The check.
    pub check: String,
    /// Why they do not.
    pub because: Because,
}

/// Why a check's changed tests do not show the change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Because {
    /// They pass on the base commit too: these, for a check that names them.
    Pass(Vec<String>),
    /// They do not build on the base commit, where the bug they should show is.
    Unbuilt,
    /// They could not run on the base commit, for this reason.
    DidNotRun(String),
}

impl Proof {
    /// What the proof does not show: a claim no test bears out, then the checks that did not
    /// run. Empty when it leaves nothing open that Fearlezz knows of, and for one leg of a
    /// split run, which knows only its own checks: the gate's proof says it over every leg.
    pub fn unshown(&self) -> Vec<Unshown> {
        if self.leg.is_some() {
            return Vec::new();
        }
        let not_run = self.checks.iter().filter_map(|c| {
            Some(Unshown::NotRun {
                check: c.name(),
                why: c.not_run.clone()?,
            })
        });
        let weak = self.weak();
        let claim = self
            .claim
            .filter(|_| !weak.is_empty())
            .map(|claim| Unshown::Claim { claim, weak });
        claim.into_iter().chain(not_run).collect()
    }

    /// The checks whose changed tests should show what the change claims and do not. None when
    /// red before green blocks already, and none whenever something may still show it, since a
    /// warning that is wrong teaches people to skip the right ones: a test that fails on the
    /// base commit, a check that failed here, one with no base to compare with (new, or
    /// failing there already), or a feature's test that does not build without it.
    pub(crate) fn weak(&self) -> Vec<Weak> {
        let Some(claim) = self.claim else {
            return Vec::new();
        };
        if self.checks.iter().any(|c| c.outcome == Ran::Failed) {
            return Vec::new();
        }
        let mut weak = Vec::new();
        for check in &self.checks {
            let Some(red) = &check.red else { continue };
            let because = match (red.verdict, claim) {
                _ if red.blocks => return Vec::new(),
                (Verdict::Red | Verdict::New | Verdict::BaseFails, _)
                | (Verdict::Unbuilt, Claim::Feature) => return Vec::new(),
                (Verdict::Unbuilt, Claim::Fix) => Because::Unbuilt,
                (Verdict::NotRed, _) => Because::Pass(red.tests.clone()),
                (Verdict::DidNotRun, _) => Because::DidNotRun(red.why.clone().unwrap_or_default()),
            };
            weak.push(Weak {
                check: check.name(),
                because,
            });
        }
        weak
    }
}

impl Weak {
    /// Why its tests show nothing, as part of a sentence.
    fn said(&self) -> String {
        let tests = format!("the changed tests of `{}`", self.check);
        match &self.because {
            Because::Pass(names) if names.is_empty() => {
                format!("{tests} pass on the base commit too")
            }
            Because::Pass(names) => format!(
                "{tests} pass on the base commit too: {}",
                test_names(names, "`")
            ),
            Because::Unbuilt => format!(
                "{tests} do not build on the base commit, so nothing says they would fail there"
            ),
            Because::DidNotRun(why) => {
                format!("{tests} did not run on the base commit ({why})")
            }
        }
    }
}

impl Unshown {
    /// The head over a list of these, wherever one is shown.
    pub const HEAD: &str = "What this proof does not show";

    /// What is not shown, why, and what would show it.
    pub fn item(&self) -> Item {
        match self {
            Unshown::Claim { claim, weak } => Item {
                what: match claim {
                    Claim::Fix => "no test shows the fix",
                    Claim::Feature => "no test shows the new behavior",
                }
                .into(),
                why: weak.iter().map(Weak::said).collect::<Vec<_>>().join("; "),
                fix: if weak
                    .iter()
                    .all(|w| matches!(w.because, Because::DidNotRun(_)))
                {
                    DID_NOT_RUN_FIX
                } else {
                    "add a test that runs on the base commit and fails there"
                }
                .into(),
            },
            Unshown::NotRun { check, why } => Item {
                what: format!("`{check}` did not run"),
                why: format!("it records an app's window, and {why}"),
                fix: "run it on a developer's machine".into(),
            },
        }
    }
}
