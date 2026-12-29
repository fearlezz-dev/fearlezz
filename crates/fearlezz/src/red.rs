//! Red before green: a check run on the base commit with the change's test files laid over
//! it. When it fails there and passes on the change, the change's tests show what the change
//! does; when it passes there too, they do not.
//!
//! Which files are tests comes from the check's `test_files`. The whole check runs, not only
//! the new tests, so it works for any runner. A check whose reader names the tests that passed
//! (JUnit reports, or a `passed` pattern) also names its tests: those that failed on the base
//! and pass on the change, or the change's tests that pass on both, where the report says which
//! file each is from (`cargo test` does not). A test that does not build on the base commit (it
//! calls new code) counts as failing there, as SWE-bench counts it. When the check fails on the
//! base without the change's test files too, failing there shows nothing.

use std::fs;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::base::{Base, Bases, Checkout};
use crate::config::{Check, Config};
use crate::counts::{Case, Reader};
use crate::env::EnvCtx;
use crate::git::Git;
use crate::proof::{RED_NEXT, Red, Verdict};
use crate::prove::{Reuse, Site, prove};
use crate::state::Worktree;
use crate::store::{Outcome, RunResult, Store};
use crate::title::{NoTitle, Title};
use fearlezz_proof::unshown::Claim;

/// The change's test files for `check`, by `test_files` alone: its inputs only decide reuse.
/// A check run in a folder (`each`, or `dir`) takes only those in that folder, the ones it
/// can run, and a copy of an `each` check leaves out the folders of its copies nested in its
/// own (the root's copy, every other project): a test elsewhere passes on the base commit
/// too, whatever the change does.
pub(crate) fn test_files(config: &Config, check: &Check, wt: &Worktree) -> Vec<String> {
    wt.changed
        .iter()
        .filter(|p| check.is_test(p) && runs_in(config, check, p))
        .cloned()
        .collect()
}

/// Whether `path` is in the folder `check` runs in, and in none of the folders of its copies
/// nested in its own.
pub(crate) fn runs_in(config: &Config, check: &Check, path: &str) -> bool {
    let within = |p: &str, dir: &str| {
        let dir = dir.trim_end_matches('/');
        dir == "."
            || p.strip_prefix(dir)
                .is_some_and(|rest| rest.starts_with('/'))
    };
    let own = check.command.dir.as_deref().unwrap_or(".");
    let nested = config.nested_copies(check);
    within(path, own) && !nested.iter().any(|dir| within(path, dir))
}

/// Runs `check` on the base commit with the change's test files laid over it, in a hidden
/// worktree named by their content, so the same test files reuse it and its result. Checks
/// read different test files, so each gets its own; one shared between checks would carry one
/// check's files into the next. When that fails, also runs it on the plain base commit (or
/// reuses that run) to tell a broken base apart. `head` is the check's passing run on the change. None when the change touches none
/// of its test files. It never blocks: whether it should depends on the change being a fix.
pub(crate) fn run(
    bases: &Bases,
    config: &Config,
    store: &Store,
    (check, head): (&Check, &RunResult),
    wt: &Worktree,
    stage: &str,
    env: &EnvCtx<'_>,
) -> Result<Option<Red>> {
    let shown = |files: Vec<String>, verdict, tests, log| Red {
        verdict,
        files,
        tests,
        why: None,
        blocks: false,
        log,
    };
    let files = test_files(config, check, wt);
    if files.is_empty() {
        return Ok(None);
    }
    let base = bases.at(&wt.git, &wt.base)?;
    // A check the change adds has no run on the base commit to compare with.
    let has_it = |c: &Config| c.checks.iter().any(|c| c.id == check.id);
    if !base.config.as_ref().is_some_and(has_it) {
        return Ok(Some(shown(files, Verdict::New, Vec::new(), None)));
    }
    let mut hash = Sha256::new();
    let mut overlay = Vec::new();
    for path in &files {
        let content = fs::read(wt.git.root.join(path)).ok();
        hash.update(path.as_bytes());
        hash.update([0]);
        match &content {
            Some(bytes) => hash.update(bytes),
            None => hash.update(b"\0(removed)"),
        }
        hash.update([0]);
        overlay.push((path, content));
    }
    let mut name = hex::encode(hash.finalize());
    name.truncate(10);
    let name = format!("-red-{name}");
    let mut over = base.overlay(&wt.git, config, &name, overlay)?;
    let result = on_base(store, check, (&base, &mut over), stage, env)?;
    let red = if passed_on_base(check, &result) {
        let tests = names(result.cases.iter().filter(|c| {
            (!c.failed || c.flaky) && files.iter().any(|f| crate::counts::is_from(c, f))
        }));
        shown(files, Verdict::NotRed, tests, None)
    } else {
        let mut tests: Vec<String> = names(
            result
                .cases
                .iter()
                .filter(|c| c.failed && !c.flaky && passes(head, &c.name)),
        );
        let plain = on_base(store, check, (&base, &mut *base.plain(config)?), stage, env)?;
        let unbuilt = tests.is_empty() && never_ran(check, head, &result);
        // A name several tests share is named only when each of them fails there, since nothing
        // else says which one it is.
        let alone = |mut tests: Vec<String>| {
            tests.retain(|t| !passes_once(&result, t));
            tests
        };
        if plain.outcome == Outcome::Failed && !plain.only_unread(check) {
            tests.retain(|t| !fails(&plain, t));
            if tests.is_empty() {
                shown(files, Verdict::BaseFails, Vec::new(), Some(plain.log))
            } else {
                shown(files, Verdict::Red, alone(tests), Some(result.log.clone()))
            }
        } else if unbuilt {
            shown(
                files,
                Verdict::Unbuilt,
                Vec::new(),
                Some(result.log.clone()),
            )
        } else {
            shown(files, Verdict::Red, alone(tests), Some(result.log.clone()))
        }
    };
    Ok(Some(red))
}

/// The check's run on `base`, reused when its inputs ran there before.
fn on_base(
    store: &Store,
    check: &Check,
    (base, site): (&Base, &mut Checkout),
    stage: &str,
    env: &EnvCtx<'_>,
) -> Result<RunResult> {
    let inputs = site.wt.inputs(check)?;
    let site = Site::base(base, site, stage);
    Ok(prove(store, env, check, &inputs, site, &Reuse::Ran)?.0)
}

/// The names of `cases`, each once, in report order.
fn names<'a>(cases: impl Iterator<Item = &'a Case>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for case in cases {
        if !out.contains(&case.name) {
            out.push(case.name.clone());
        }
    }
    out
}

/// Whether the test `name` ran in `run` and passed every time.
fn passes(run: &RunResult, name: &str) -> bool {
    let mut same = run.cases.iter().filter(|c| c.name == name).peekable();
    same.peek().is_some() && same.all(|c| !c.failed)
}

/// Whether a test called `name` passed in `run`, maybe beside another of that name that failed.
fn passes_once(run: &RunResult, name: &str) -> bool {
    run.cases
        .iter()
        .any(|c| c.name == name && (!c.failed || c.flaky))
}

/// Whether `base`, the check's failed run on the base commit in which no test of the change
/// failed by name, shows that the change's tests did not build there. A JUnit report names every
/// test that ran. Patterns read what was printed, where a test that crashes its process or
/// outlives the check's budget is not named either: only a run that names no test at all, ended
/// by itself, by patterns that name both kinds and named some on the change, did not build.
fn never_ran(check: &Check, head: &RunResult, base: &RunResult) -> bool {
    match &check.tests {
        Some(Reader::Junit(_)) => true,
        Some(Reader::Count {
            failed: Some(_),
            passed: Some(_),
            ..
        }) => !head.cases.is_empty() && base.cases.is_empty() && base.exit_code.is_some(),
        Some(Reader::Count { .. }) | None => false,
    }
}

/// Whether the test `name` failed in `run`, not only before a rerun.
fn fails(run: &RunResult, name: &str) -> bool {
    run.cases
        .iter()
        .any(|c| c.name == name && c.failed && !c.flaky)
}

/// Whether the check passed on the base commit for red before green: it passed, its runner
/// exited 0 and it failed only for tests that passed on a rerun, or only what it left could not
/// be read. The change's tests pass there too then, so they do not show the change.
fn passed_on_base(check: &Check, run: &RunResult) -> bool {
    let mut failed = run.cases.iter().filter(|c| c.failed).peekable();
    run.outcome == Outcome::Passed
        || run.only_unread(check)
        || (run.exit_code == Some(0)
            && run.tests.is_some_and(|n| n > 0)
            && failed.peek().is_some()
            && failed.all(|c| c.flaky))
}

/// What red before green found for a check's passing run against one base commit, kept with
/// its look (see [`crate::store::AgainstBase`]) so the run, `fearlezz` and the hooks all read
/// one verdict.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Mark {
    /// Why the change's tests do not show what it does, when they do not.
    pub unshown: Option<Unshown>,
    /// They fail on the base commit and pass on the change, which shows a fix whatever the
    /// other checks show. None in a mark kept before marks said it, which is compared again.
    #[serde(default)]
    pub shows: Option<bool>,
    /// All it found, which a part of what was asked is shown by. None in a mark kept before
    /// marks held it.
    #[serde(default)]
    pub red: Option<Red>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Unshown {
    /// They pass on the base commit too.
    PassesOnBase,
    /// The check could not run on the base commit, for this reason.
    DidNotRun(String),
}

impl Mark {
    /// What `red` found, as a run keeps it.
    pub(crate) fn of(red: &Red) -> Mark {
        let unshown = match red.verdict {
            Verdict::NotRed => Some(Unshown::PassesOnBase),
            Verdict::DidNotRun => Some(Unshown::DidNotRun(red.why.clone().unwrap_or_default())),
            Verdict::Red | Verdict::Unbuilt | Verdict::BaseFails | Verdict::New => None,
        };
        Mark {
            unshown,
            shows: Some(red.verdict.shows_fix()),
            red: Some(red.clone()),
        }
    }

    /// What to do when a fix is held by it, or None when it holds nothing.
    pub(crate) fn next(&self, check: &str) -> Option<String> {
        Some(match self.unshown.as_ref()? {
            Unshown::PassesOnBase => format!("{RED_NEXT}, then fearlezz run"),
            // A next line is one line; the run printed the whole reason.
            Unshown::DidNotRun(why) => format!(
                "red before green {check} did not run ({}); make the check run on the base \
                 commit, then fearlezz run",
                why.lines().next().unwrap_or_default().trim_end_matches(':')
            ),
        })
    }
}

/// What the change says it does, and what says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fix {
    pub claim: Option<Claim>,
    /// What decided whether it is a fix: the pull request title, the first `fix:` commit, or
    /// none of them.
    pub by: By,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum By {
    /// The pull request title, in CI or from `gh` locally.
    Title(String),
    /// No title, for this reason, and a commit since the base whose subject is a `fix:`
    /// commit: its short id and subject.
    Commit(NoTitle, String, String),
    /// No title, for this reason, and no commit since the base is a `fix:` commit.
    NoFixCommit(NoTitle),
}

impl Fix {
    /// Whether it says it fixes a bug.
    pub(crate) fn is(&self) -> bool {
        self.claim == Some(Claim::Fix)
    }

    /// The line saying whether red before green is needed, and what says so.
    pub(crate) fn line(&self) -> String {
        let lead = if self.is() {
            "red before green"
        } else {
            "red before green not needed"
        };
        match &self.by {
            By::Title(title) => format!("{lead}: the pull request title is \"{title}\""),
            By::Commit(why, id, subject) => {
                format!("{lead}: commit {id} is {subject} (no pull request title: {why})")
            }
            By::NoFixCommit(why) => {
                format!("{lead}: no commit since the base is fix: (no pull request title: {why})")
            }
        }
    }
}

/// Whether the change says it fixes a bug. The change's title decides when there is one (the
/// pull request's, in CI or from `gh`; see [`crate::title`]), since with a squash merge it is
/// the commit: a `feat:` title with an interim `fix:` commit is no fix. Without a title, any
/// commit since `base`, the base commit, whose subject is a conventional `fix:` commit makes
/// it one, so a later format or merge commit does not hide an earlier fix; uncommitted work
/// with no commits of its own is not a fix yet.
pub(crate) fn is_fix_change(git: &Git, base: &str) -> Result<Fix> {
    let why = match crate::title::of(git) {
        Ok(Title(title)) => {
            return Ok(Fix {
                claim: claim(&title),
                by: By::Title(title),
            });
        }
        Err(why) => why,
    };
    let commits = git.commits_since(base)?;
    let feature = commits
        .iter()
        .find_map(|(_, subject)| claim(subject).filter(|c| *c == Claim::Feature));
    let fix = commits
        .into_iter()
        .find(|(_, subject)| claim(subject) == Some(Claim::Fix));
    Ok(match fix {
        Some((id, subject)) => Fix {
            claim: Some(Claim::Fix),
            by: By::Commit(why, id, subject),
        },
        None => Fix {
            claim: feature,
            by: By::NoFixCommit(why),
        },
    })
}

/// What a commit subject or title claims, when it is a conventional `fix:` or `feat:` commit.
fn claim(subject: &str) -> Option<Claim> {
    let (kind, _) = subject.split_once(':')?;
    let kind = kind.strip_suffix('!').unwrap_or(kind);
    let kind = kind.split_once('(').map_or(kind, |(k, _)| k);
    match kind.trim() {
        "fix" => Some(Claim::Fix),
        "feat" => Some(Claim::Feature),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Claim, claim};

    #[test]
    fn a_claim_is_a_conventional_fix_or_feat_commit() {
        assert_eq!(claim("fix: a"), Some(Claim::Fix));
        assert_eq!(claim("fix(core): a"), Some(Claim::Fix));
        assert_eq!(claim("fix!: a"), Some(Claim::Fix));
        assert_eq!(claim("feat(core)!: a"), Some(Claim::Feature));
        assert_eq!(claim("fixes the thing"), None);
        assert_eq!(claim("prefix: a"), None);
    }
}
