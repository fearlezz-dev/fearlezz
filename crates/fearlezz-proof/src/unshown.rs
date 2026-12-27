//! What a proof does not show, though it can still pass: the one list a person who did not
//! watch reads to know what a green proof leaves open. Everything here is a warning; what keeps
//! a commit from being proven is a blocker ([`Proof::blockers`]) and is never said here too.
//! Derived from the proof, never stored.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::events::{Run, RunState, Source};
use crate::look::{Change, Item as Picture};
use crate::suppressions::Suppression;
use crate::{DID_NOT_RUN_FIX, Item, Proof, Ran, Verdict, plural, test_names};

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

impl Claim {
    /// What is missing when no test shows it.
    fn untold(self) -> &'static str {
        match self {
            Claim::Fix => "no test shows the fix",
            Claim::Feature => "no test shows the new behavior",
        }
    }
}

const ADD_A_TEST: &str = "add a test that runs on the base commit and fails there";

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
    /// The change touches no test, so nothing shows what it claims.
    Untested {
        /// What it claims.
        claim: Claim,
        /// The code it touches that a test would be expected for.
        files: Vec<String>,
    },
    /// Tests of a check that passed on the base commit no longer run.
    Gone {
        /// The check.
        check: String,
        /// The base branch.
        base: String,
        /// Those that are nowhere in the run.
        lost: Vec<String>,
        /// Those its runner skips now.
        skipped: Vec<String>,
    },
    /// Pictures of a check have nothing on them, so they do not show the screen.
    Blank(Blank),
    /// The change tells a linter to say nothing of a rule that blocks, or of any rule.
    Silenced {
        /// Each place it does.
        suppressions: Vec<Suppression>,
    },
    /// A check did not run, so nothing says whether it holds.
    NotRun {
        /// The check.
        check: String,
        /// Why it did not run.
        why: String,
    },
}

/// The new or changed pictures of a check with nothing on them ([`Picture::blank`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Blank {
    /// The check.
    pub check: String,
    /// Each picture, by name.
    pub names: BTreeSet<String>,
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
    /// What the proof does not show: a claim no test bears out, then the pictures with nothing on
    /// them, then the tests that no longer run, then what a linter was told not to say, then the
    /// checks that did not run. Empty when it leaves nothing open that Fearlezz knows of, and for
    /// one leg of a split run, which knows only its own checks: the gate's proof says it over
    /// every leg.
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
        let gone = self.checks.iter().filter_map(|c| {
            let gone = c.gone.as_ref()?;
            let any = !gone.lost.is_empty() || !gone.skipped.is_empty();
            any.then(|| Unshown::Gone {
                check: c.name(),
                base: self.base.clone(),
                lost: gone.lost.clone(),
                skipped: gone.skipped.clone(),
            })
        });
        let weak = self.weak();
        let claim = self.claim.and_then(|claim| {
            if !weak.is_empty() {
                Some(Unshown::Claim { claim, weak })
            } else if !self.untested.is_empty()
                && self.may_say_claim()
                // What did not run records a window, whose pictures may show it.
                && self.checks.iter().all(|c| c.not_run.is_none())
            {
                Some(Unshown::Untested {
                    claim,
                    files: self.untested.clone(),
                })
            } else {
                None
            }
        });
        let silenced: Vec<Suppression> = self
            .suppressions
            .iter()
            .filter(|s| s.warns())
            .cloned()
            .collect();
        let silenced = (!silenced.is_empty()).then_some(Unshown::Silenced {
            suppressions: silenced,
        });
        claim
            .into_iter()
            .chain(self.blanks().into_iter().map(Unshown::Blank))
            .chain(gone)
            .chain(silenced)
            .chain(not_run)
            .collect()
    }

    /// Whether nothing but a test could show the claim: no check failed that may hold one, and
    /// no picture or text of the change may, which a person judges.
    fn may_say_claim(&self) -> bool {
        let failed = self.checks.iter().any(|c| c.outcome == Ran::Failed);
        !failed && !self.seen()
    }

    /// Whether a picture or text of the change may show what it claims.
    fn seen(&self) -> bool {
        self.seen == Some(true) || self.looks.iter().flat_map(|l| &l.items).any(may_show)
    }

    /// The pictures with nothing on them, per check: one list for a check on two platforms, whose
    /// looks name no platform.
    fn blanks(&self) -> Vec<Blank> {
        let mut all = self.blank.clone();
        for look in &self.looks {
            for item in look
                .items
                .iter()
                .filter(|i| i.blank == Some(true) && !i.flaky)
            {
                let at = all.iter().position(|b| b.check == look.check);
                let at = at.unwrap_or_else(|| {
                    all.push(Blank {
                        check: look.check.clone(),
                        names: BTreeSet::new(),
                    });
                    all.len() - 1
                });
                if let Some(blank) = all.get_mut(at) {
                    blank.names.insert(item.name.clone());
                }
            }
        }
        all
    }

    /// Leaves the looks out, as the gate of a split run does for the proof host, where they
    /// stay on the runs of the legs that took them, but not what this list says by them: whether
    /// one may show the claim, and which are blank.
    pub fn leave_looks(&mut self) {
        self.seen = Some(self.seen());
        self.blank = self.blanks();
        self.looks.clear();
    }

    /// Takes back a gate's word that no picture may show the claim ([`Proof::leave_looks`]) when
    /// one of its legs has one that may. The gate said so by evidence that a film varies by
    /// itself, and a reader that leaves some of it out ([`Look::keep_evidence`]) asks a person to
    /// look at that film, who may see the change there. `older` are the runs that opened before
    /// the gate's, newest first, with only the evidence the reader believes: of each leg of
    /// `head` the newest that was not cancelled counts, as in its review.
    ///
    /// [`Look::keep_evidence`]: crate::look::Look::keep_evidence
    pub fn hear_legs<'a>(&mut self, head: &str, older: impl IntoIterator<Item = &'a Run>) {
        if self.seen != Some(false) {
            return;
        }
        let mut heard = BTreeSet::new();
        let shows = older
            .into_iter()
            .filter(|run| run.head == head && run.state != RunState::Cancelled)
            .filter(|run| match &run.source {
                Source::Ci { leg: Some(leg), .. } => heard.insert(leg),
                Source::Ci { .. } | Source::Local { .. } => false,
            })
            .flat_map(|run| &run.checks)
            .filter_map(|check| check.look.as_ref())
            .flat_map(|look| &look.items)
            .any(may_show);
        self.seen = Some(shows);
    }

    /// The checks whose changed tests should show what the change claims and do not. None when
    /// red before green blocks already, and none whenever something may still show it, since a
    /// warning that is wrong teaches people to skip the right ones: a test that fails on the
    /// base commit, a check that failed here, one with no base to compare with (new, or
    /// failing there already), a feature's test that does not build without it, or a picture
    /// that changed.
    pub(crate) fn weak(&self) -> Vec<Weak> {
        let Some(claim) = self.claim else {
            return Vec::new();
        };
        if !self.may_say_claim() {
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

/// Whether a picture or text may show what the change claims: one that is new or other than
/// before, but no new one with nothing on it, nor a film that varies by itself. One that went
/// blank may: what left the screen can be the change.
fn may_show(item: &Picture) -> bool {
    let new = item.change == Change::New;
    !item.flaky
        && !item.varies_by_itself()
        && (new && item.blank != Some(true) || item.change == Change::Changed)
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

/// That `names`, `n` tests, passed on `base`.
fn passed(n: usize, base: &str, names: &[String]) -> String {
    let they = if n == 1 { "it" } else { "they" };
    format!("{they} passed on `{base}`: {}", test_names(names, "`"))
}

impl Unshown {
    /// Whether it says that nothing shows the claim, which a picture that changed may do.
    pub fn is_claim(&self) -> bool {
        matches!(self, Unshown::Claim { .. } | Unshown::Untested { .. })
    }

    /// The head over a list of these, wherever one is shown.
    pub const HEAD: &str = "What this proof does not show";

    /// What is not shown, why, and what would show it.
    pub fn item(&self) -> Item {
        match self {
            Unshown::Claim { claim, weak } => Item {
                what: claim.untold().into(),
                why: weak.iter().map(Weak::said).collect::<Vec<_>>().join("; "),
                fix: if weak
                    .iter()
                    .all(|w| matches!(w.because, Because::DidNotRun(_)))
                {
                    DID_NOT_RUN_FIX
                } else {
                    ADD_A_TEST
                }
                .into(),
            },
            Unshown::Untested { claim, files } => Item {
                what: claim.untold().into(),
                why: format!(
                    "the change touches no test, and changes {}",
                    test_names(files, "`")
                ),
                fix: "add a test that fails without this change".into(),
            },
            Unshown::Blank(Blank { check, names }) => {
                let is = if names.len() == 1 { "is" } else { "are" };
                let names: Vec<String> = names.iter().cloned().collect();
                Item {
                    what: format!("{} of `{check}` {is} blank", plural(names.len(), "picture")),
                    why: format!(
                        "one colour from edge to edge, where the base has no picture or one with \
                         something on it: {}",
                        test_names(&names, "`")
                    ),
                    fix: "take it once the screen has drawn, or say in the pull request why \
                          nothing is on it"
                        .into(),
                }
            }
            Unshown::Gone {
                check,
                base,
                lost,
                skipped,
            } => {
                let runs = if lost.len() == 1 { "runs" } else { "run" };
                let is = if skipped.len() == 1 { "is" } else { "are" };
                let (what, why) = match (lost.len(), skipped.len()) {
                    (0, n) => (
                        format!("{} of `{check}` {is} skipped now", plural(n, "test")),
                        passed(n, base, skipped),
                    ),
                    (n, 0) => (
                        format!("{} of `{check}` no longer {runs}", plural(n, "test")),
                        passed(n, base, lost),
                    ),
                    (n, m) => (
                        format!(
                            "{} of `{check}` no longer {runs} and {m} {is} skipped now",
                            plural(n, "test")
                        ),
                        format!(
                            "gone since `{base}`: {}; skipped: {}",
                            test_names(lost, "`"),
                            test_names(skipped, "`")
                        ),
                    ),
                };
                Item {
                    what,
                    why,
                    fix: "bring them back, or say in the pull request why they can go".into(),
                }
            }
            Unshown::Silenced { suppressions } => {
                let places: BTreeSet<_> = suppressions.iter().map(|s| (&s.file, s.line)).collect();
                let said: Vec<String> = suppressions.iter().map(Suppression::said).collect();
                Item {
                    what: format!(
                        "the change silences a lint rule that blocks, or every rule, in {}",
                        plural(places.len() as u64, "place")
                    ),
                    why: test_names(&said, ""),
                    fix: "fix what the rule finds there, or say in the pull request why it has to \
                          stay silent"
                        .into(),
                }
            }
            Unshown::NotRun { check, why } => Item {
                what: format!("`{check}` did not run"),
                why: format!("it records an app's window, and {why}"),
                fix: "run it on a developer's machine".into(),
            },
        }
    }
}
