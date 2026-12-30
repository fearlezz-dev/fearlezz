//! The proof bundle of Fearlezz: what one proving run showed, as `proof.json` holds it.
//! `fearlezz run --ci --proof` writes it and the proof host reads it, both through these types,
//! so the CLI, the host's pages and its review read one model. It builds for wasm32 with serde
//! alone.
//!
//! Each check carries its command, output, tests and findings, beside what the change weakens
//! about the proof, red before green, and every picture. What blocks and what to read are
//! derived, never stored.

pub mod asked;
pub mod early;
pub mod events;
pub mod findings;
pub mod floor;
pub mod gone;
pub mod health;
pub mod look;
pub mod media;
pub mod notes;
pub mod review;
pub mod said;
pub mod starts;
pub mod suppressions;
pub mod unshown;
pub mod version;
pub mod why;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::findings::Finding;
use crate::floor::Weakening;
use crate::look::Look;
use crate::review::Accept;
use crate::suppressions::Suppression;
use crate::unshown::{Blank, Claim};

/// The version of `proof.json`; a reader refuses one it does not know.
pub const SCHEMA: u32 = 1;

/// At most this many test names on one line; the rest are counted.
const NAMES_SHOWN: usize = 5;

/// Everything one proving run showed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proof {
    /// The version of `proof.json` it was written as.
    pub schema: u32,
    /// `owner/name` on GitHub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// The pull request the run proves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<Pull>,
    /// The commit as people read it, with the merge it proved.
    pub commit: String,
    /// The full commit people know: the pull request's head, or HEAD. An admin's accept on the
    /// proof host binds to it.
    pub head: String,
    /// The base branch.
    pub base: String,
    /// What the change says it does, once red before green compared its tests or found it
    /// touches none; none for a
    /// change that claims nothing a test should show, and for a run of only some checks (a
    /// leg, or checks named by hand), which cannot tell whether a test shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<Claim>,
    /// The code a fix or a feature touches when it touches no test at all, only where a test
    /// would be expected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untested: Vec<String>,
    /// What the change newly tells a linter not to say, by file and line; none for one leg of a
    /// split run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suppressions: Vec<Suppression>,
    /// The CI run's page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_url: Option<String>,
    /// The leg of a run split over several jobs that wrote it (`linux`, `macos/ui`); none for
    /// a run in one job and for the gate's proof, which combines every leg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leg: Option<String>,
    /// Every check the run took up, in the order it ran them.
    pub checks: Vec<Check>,
    /// What the change weakens about the proof, against the base branch's config.
    pub weakened: Vec<Weakening>,
    /// An admin's accept of exactly these weakenings of the head, as the proof host answered
    /// it before the run judged them; then they do not keep the commit from being proven.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted: Option<Accept>,
    /// Every comparison of pictures with the base commit, unchanged ones too.
    pub looks: Vec<Look>,
    /// Whether a new or changed picture or text may show what the change claims, said by a gate
    /// that left `looks` to its legs' runs on the proof host ([`Proof::leave_looks`]); none for
    /// any other proof, whose looks say it, and from a gate older than this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<bool>,
    /// The pictures with nothing on them, said by the same gate; empty for any other proof,
    /// whose looks say it, and from a gate older than this.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blank: Vec<Blank>,
    /// Where the preview deploy of the proven tree lives, when a check needed one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// The pull request a run proves: enough to know which one a page belongs to.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Pull {
    /// Its number.
    pub number: u64,
    /// Its title, so a person knows which pull request a page belongs to.
    pub title: String,
    /// Its page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// How a check came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Ran {
    /// It passed.
    Passed,
    /// It failed.
    Failed,
    /// It could not run here, such as a recording without a display.
    NotRun,
}

impl Ran {
    /// The outcome as people read it.
    pub fn word(self) -> &'static str {
        match self {
            Ran::Passed => "passed",
            Ran::Failed => "failed",
            Ran::NotRun => "not run",
        }
    }
}

/// A run of a check that a push to the default branch started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct OnMain {
    /// When it started, as RFC 3339 writes it.
    pub at: String,
    /// The machine its platform asked for: the runner's label, the OS and the matrix values.
    pub machine: String,
}

/// One check the run took up.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Check {
    /// Its id.
    pub id: String,
    /// The platform it ran on, in a project that names platforms; the same check can run on
    /// several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// The hash of what it read, so CI on a later commit can tell a pass still holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Where its pass was seen, when it did not run here: the base branch's CI, or for a push to
    /// the default branch that of an earlier push, which ran it on the same inputs (that run's
    /// page, or the commit without one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reused: Option<String>,
    /// When and on what it really ran, when a push to the default branch ran it and it passed;
    /// a pass that stands in for it later keeps this. Only such a pass can stand in for a run
    /// of a later push.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_main: Option<OnMain>,
    /// How many proofs it left, such as pictures and texts, when its findings report and every
    /// line of its `proof.jsonl` could be read; the files themselves may still not be. An older
    /// Fearlezz passed a check with one it could not read and did not say so, so a pass of a
    /// check that takes pictures or reports findings stands in for a run only with this; none
    /// left (0) says so too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proofs_read: Option<usize>,
    /// Whether its tool left a findings report, where that was noted. An older Fearlezz passed a
    /// tool that left none though it always writes one, so a pass of such a check stands in for a
    /// run only when this says it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_left: Option<bool>,
    /// Whether the last of the commands its step joins ran and gave the exit, for a pass of a
    /// check with findings that ended badly: its findings explain that exit only then. An older
    /// Fearlezz passed one whose last command never ran and did not say so, so such a pass stands
    /// in for a run only with this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joined_judged: Option<bool>,
    /// Whether its recording got what the check asks for, for a pass of a check that records and
    /// has findings, whose exit those explain. An older Fearlezz let them explain a recording that
    /// failed and did not say so, so such a pass stands in for a run only with this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording_judged: Option<bool>,
    /// Which reading of JUnit and coverage reports judged it, counted up when a report that
    /// passed before fails. An older Fearlezz passed one that breaks off and did not say so, so
    /// a pass of a check that reads such a report stands in for a run only with this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readers: Option<u32>,
    /// The whole command.
    pub run: String,
    /// The stage it belongs to.
    pub stage: String,
    /// How it came out.
    pub outcome: Ran,
    /// How long it ran.
    pub seconds: f64,
    /// Its command's exit code, when it ended with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// How many tests ran, for a check that counts them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<u64>,
    /// Each test case, for a check whose reader names them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<Case>,
    /// The name of each test its runner skipped, for a check whose reader names them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
    /// What became of the tests that passed on the base commit and do not run now, when a pass
    /// of the base commit's inputs was there to compare with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<gone::Gone>,
    /// The findings on lines the change touched, worst first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<Finding>,
    /// How many findings are on lines it did not touch.
    #[serde(default)]
    pub findings_elsewhere: usize,
    /// Everything it printed: a file in the bundle, relative to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Why it failed and what to do, for a failed check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Item>,
    /// Why it did not run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_run: Option<String>,
    /// The same inputs gave both outcomes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unstable: bool,
    /// It failed before it could say anything about its inputs, such as without its secret.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_answer: bool,
    /// It runs on a schedule and not for each change, as it relies on real infrastructure.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scheduled: bool,
    /// What red before green showed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub red: Option<Red>,
    /// The output on this machine, until the bundle copies it.
    #[serde(skip)]
    pub log: Option<PathBuf>,
}

impl Check {
    /// The check as people read it: its id, with the platform it ran on when it names one.
    pub fn name(&self) -> String {
        match &self.platform {
            Some(platform) => format!("{} on {platform}", self.id),
            None => self.id.clone(),
        }
    }

    /// How it came out as people read it: `reused` for a pass the base commit's CI saw.
    pub fn word(&self) -> &'static str {
        if self.reused.is_some() {
            "reused"
        } else {
            self.outcome.word()
        }
    }
}

/// One test case a test report says ran.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Case {
    /// `classname::name`, or the name alone when there is no class.
    pub name: String,
    /// The `file` attribute, which some runners write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// It failed: a failure, or a pass only on a rerun that the check's `flaky_tests` does not
    /// name.
    pub failed: bool,
    /// It failed, then passed when the runner ran it again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flaky: bool,
    /// What a failed test printed, from its runner's output, cut short: why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

impl Case {
    /// What its check prints about it: why it failed, or that it passed only on a rerun. A
    /// plain pass says nothing.
    #[must_use]
    pub fn line(&self) -> Option<String> {
        match (self.failed, self.flaky) {
            (true, false) => Some(format!("failed: {}", self.name)),
            (true, true) => Some(format!(
                "flaky: {} (failed, then passed on a rerun)",
                self.name
            )),
            (false, true) => Some(format!(
                "flaky: {} (failed, then passed on a rerun; listed in flaky_tests)",
                self.name
            )),
            (false, false) => None,
        }
    }
}

/// One thing that keeps a commit from being proven: what, why, and what to do about it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Item {
    /// What is wrong.
    pub what: String,
    /// Why.
    pub why: String,
    /// What to do about it.
    pub fix: String,
}

/// What running the check on the base commit with the change's test files showed.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Red {
    /// What it comes to.
    pub verdict: Verdict,
    /// The change's test files the check reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The tests that failed on the base and pass here (red), or that pass on both (not red).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<String>,
    /// Why it did not run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The change is a fix this does not prove.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blocks: bool,
    /// The check's output on the base commit, on this machine.
    #[serde(skip)]
    pub log: Option<PathBuf>,
}

/// What red before green comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Verdict {
    /// The tests fail on the base and pass here.
    Red,
    /// The tests do not build on the base, which counts as failing.
    Unbuilt,
    /// The base fails without the change's tests too, so failing there shows nothing.
    BaseFails,
    /// The tests pass on the base too.
    NotRed,
    /// The change adds the check, so the base has nothing to compare.
    New,
    /// The check could not run on the base.
    DidNotRun,
}

impl Verdict {
    /// The change's tests fail on the base commit and pass on the change: they show a fix.
    pub fn shows_fix(self) -> bool {
        matches!(self, Verdict::Red | Verdict::Unbuilt)
    }

    /// For a fix no check shows, what this check leaves unproven: its tests pass on the base
    /// commit too, or it could not run there. A base that already fails and a check the change
    /// adds decide nothing either way.
    pub fn leaves_fix_unshown(self) -> bool {
        matches!(self, Verdict::NotRed | Verdict::DidNotRun)
    }
}

/// What a fix whose tests pass on the base commit does next.
pub const RED_NEXT: &str = "change a test so it fails without the fix; when the change fixes \
                            no bug, its pull request title does not start with fix: (nor, \
                            before there is one, any of its commits)";

/// What to do when red before green cannot run.
pub const DID_NOT_RUN_FIX: &str = "make the check run on the base commit";

impl Proof {
    /// The proof of `head` (people read it as `commit`) against the base branch `base`, before
    /// any check ran.
    pub fn new(commit: String, head: String, base: String) -> Proof {
        Proof {
            schema: SCHEMA,
            repository: None,
            pull: None,
            commit,
            head,
            base,
            claim: None,
            untested: Vec::new(),
            suppressions: Vec::new(),
            run_url: None,
            leg: None,
            checks: Vec::new(),
            weakened: Vec::new(),
            accepted: None,
            looks: Vec::new(),
            seen: None,
            blank: Vec::new(),
            preview: None,
        }
    }

    /// The check `id`, to add what it showed.
    pub fn check_mut(&mut self, id: &str) -> Option<&mut Check> {
        self.checks.iter_mut().find(|c| c.id == id)
    }

    /// Judges red before green once over every check of the proof, whichever job ran it: a
    /// fix is shown when any check's tests fail on the base commit, since one test that fails
    /// without the fix proves it, whatever tests the other checks (or the other machines) run.
    /// Unless one does, each check whose tests pass there too or that could not run there
    /// blocks. A change that is no fix blocks on none.
    pub fn judge_red(&mut self, fix: bool) {
        let shown = self
            .checks
            .iter()
            .any(|c| c.red.as_ref().is_some_and(|r| r.verdict.shows_fix()));
        for red in self.checks.iter_mut().filter_map(|c| c.red.as_mut()) {
            red.blocks = fix && !shown && red.verdict.leaves_fix_unshown();
        }
    }

    /// The checks that ran here, passed or failed.
    pub fn ran_here(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(|c| c.outcome != Ran::NotRun)
    }

    /// What keeps the commit from being proven: failed checks, unstable ones, what the change
    /// weakens (unless an admin accepted exactly that of its head), and fixes its tests do not
    /// prove, in that order.
    pub fn blockers(&self) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .checks
            .iter()
            .filter_map(|c| c.failure.clone())
            .collect();
        items.extend(self.checks.iter().filter(|c| c.unstable).map(|c| Item {
            what: format!("check `{}` is unstable", c.id),
            why: "the same inputs gave passed and failed".into(),
            fix: "make it give one answer: a flaky test, or an input it does not declare".into(),
        }));
        items.extend(self.blocking_weakenings().map(|w| Item {
            what: w.what(),
            why: w.why(),
            fix: Weakening::block_fix(&self.base),
        }));
        items.extend(
            self.checks
                .iter()
                .filter_map(|c| Some((c, c.red.as_ref().filter(|r| r.blocks)?)))
                .map(|(c, r)| r.blocker(&c.id)),
        );
        items
    }

    /// What the change weakens, unless an admin accepted exactly that of its head.
    fn blocking_weakenings(&self) -> impl Iterator<Item = &Weakening> {
        let accepted = self
            .accepted
            .as_ref()
            .is_some_and(|a| a.covers(&self.head, &self.weakened));
        self.weakened.iter().filter(move |_| !accepted)
    }

    /// How many blockers the change itself has to fix: all but what it weakens, which only a
    /// person settles (an admin's accept on the proof page, or a merge past the required check).
    pub fn to_fix(&self) -> usize {
        self.blockers().len() - self.blocking_weakenings().count()
    }

    /// What red before green showed, in a sentence per check, but for the checks
    /// [`Proof::unshown`] already names.
    pub fn notes(&self) -> Vec<String> {
        let weak = self.weak();
        self.checks
            .iter()
            .filter(|c| weak.iter().all(|w| w.check != c.name()))
            .filter_map(|c| c.red.as_ref().map(|r| r.note(&c.id)))
            .collect()
    }
}

impl Red {
    /// `tests/a.sh` or `2 test files`, with the verbs agreeing.
    fn subject(&self) -> (String, &'static str, &'static str) {
        match self.files.as_slice() {
            [one] => (one.clone(), "fails", "passes"),
            many => (format!("{} test files", many.len()), "fail", "pass"),
        }
    }

    /// `does not build` or `do not build`, agreeing with the files.
    fn build(&self) -> &'static str {
        if self.files.len() == 1 {
            "does not build"
        } else {
            "do not build"
        }
    }

    /// What it showed for check `id`, in a sentence for a reader of the proof.
    pub fn note(&self, id: &str) -> String {
        let (what, _, passes) = self.subject();
        let names = |text: &mut String, lead: &str| {
            if !self.tests.is_empty() {
                text.push_str(lead);
                text.push_str(&test_names(&self.tests, "`"));
                text.push('.');
            }
        };
        match self.verdict {
            Verdict::Red => {
                let mut text = format!(
                    "Red before green: `{id}` fails on the base commit with the change's test \
                     files ({what}) and passes on this one."
                );
                names(&mut text, " Failed on the base, passed here: ");
                text
            }
            Verdict::Unbuilt => format!(
                "Red before green: the change's test files of `{id}` ({what}) {} on the base \
                 commit, which counts as failing, and {passes} on this one.",
                self.build()
            ),
            Verdict::BaseFails => format!(
                "Red before green shows nothing for `{id}`: it already fails on the base \
                 commit without the change's test files."
            ),
            Verdict::New => format!(
                "Red before green has nothing to compare for `{id}`: the check is new in this \
                 change."
            ),
            Verdict::NotRed => {
                let mut text = format!(
                    "Not red before green: `{id}` passes on the base commit with the change's \
                     test files ({what})."
                );
                names(&mut text, " Passed on both: ");
                text
            }
            Verdict::DidNotRun => format!(
                "Red before green did not run for `{id}`: {}.",
                self.why.as_deref().unwrap_or_default()
            ),
        }
    }

    /// What it showed for check `id`, as the lines a run prints: the verdict, the tests it
    /// names, where the base run's output is, and what to do when it blocks.
    pub fn lines(&self, id: &str) -> Vec<String> {
        let (what, fails, passes) = self.subject();
        let mut lines = vec![match self.verdict {
            Verdict::Red => {
                format!(
                    "red before green {id}: {what} {fails} on the base commit and {passes} here"
                )
            }
            Verdict::Unbuilt => format!(
                "red before green {id}: {what} {} on the base commit, which counts as failing, \
                 and {passes} here",
                self.build()
            ),
            Verdict::BaseFails => format!(
                "red before green {id}: the base already fails without the change's test \
                 files, so failing there shows nothing"
            ),
            Verdict::New => format!(
                "red before green {id}: the check is new in this change, so the base commit \
                 has nothing to compare"
            ),
            Verdict::NotRed => {
                let it = if self.files.len() == 1 {
                    "it does"
                } else {
                    "they do"
                };
                format!(
                    "not red before green {id}: {what} {passes} on the base commit too, so {it} \
                     not show the fix"
                )
            }
            Verdict::DidNotRun => format!(
                "red before green {id} did not run: {}",
                self.why.as_deref().unwrap_or_default()
            ),
        }];
        if !self.tests.is_empty() {
            let lead = if self.verdict == Verdict::Red {
                "failed on the base, passed here"
            } else {
                "passed on both"
            };
            lines.push(format!("  {lead}: {}", test_names(&self.tests, "")));
        }
        if let Some(log) = &self.log {
            lines.push(format!("  log on the base: {}", log.display()));
        }
        if self.blocks {
            lines.push(format!("  fix: {}", self.fix()));
        }
        lines
    }

    /// What to do when it blocks.
    fn fix(&self) -> String {
        if self.verdict == Verdict::DidNotRun {
            format!("{DID_NOT_RUN_FIX}; a fix is not proven until its tests fail there")
        } else {
            RED_NEXT.into()
        }
    }

    fn blocker(&self, id: &str) -> Item {
        if self.verdict == Verdict::DidNotRun {
            return Item {
                what: format!("red before green did not run for `{id}`"),
                why: self.why.clone().unwrap_or_default(),
                fix: self.fix(),
            };
        }
        let (what, _, passes) = self.subject();
        Item {
            what: format!("the tests of `{id}` do not show the fix"),
            why: format!("{what} {passes} on the base commit too"),
            fix: self.fix(),
        }
    }
}

/// `a, b, c and 3 more`, each name wrapped in `quote`.
pub fn test_names(names: &[String], quote: &str) -> String {
    let shown: Vec<String> = names
        .iter()
        .take(NAMES_SHOWN)
        .map(|n| format!("{quote}{n}{quote}"))
        .collect();
    let text = shown.join(", ");
    match names.len().checked_sub(NAMES_SHOWN) {
        Some(more) if more > 0 => format!("{text} and {more} more"),
        _ => text,
    }
}

/// A count with its word, `1 note` or `3 notes`.
pub fn plural<N>(n: N, word: &str) -> String
where
    N: std::fmt::Display + PartialEq + From<u8> + Copy,
{
    let s = if n == N::from(1) { "" } else { "s" };
    format!("{n} {word}{s}")
}

/// The first seven characters of a commit, as people read it.
pub fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}
