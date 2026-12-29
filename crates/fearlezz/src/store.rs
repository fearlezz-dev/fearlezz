//! The result store: every check run, kept by the hash of what went into it, shared by all
//! worktrees. Journals point at results here; nothing about a result is stored twice.

mod looks;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, ensure};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use fearlezz_proof::why::{Generated, NoPreview, Why};

use crate::config::Check;
use crate::files::{sha256_hex, write_atomic};
use crate::lease::{Lease, Mode};
use crate::title::Whose;

/// What a run left of the findings report its check reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Report {
    Left,
    /// None, though its tool always leaves one, and that alone failed the run.
    Missing,
}

/// What alone failed a run whose exit does not say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Cause {
    /// Its recording did not get what the check asks for.
    Recording,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Passed,
    Failed,
}

/// What went into a check: its command, declared env values and input files.
pub(crate) struct Inputs {
    pub key: String,
    /// Input path to content hash; env vars appear as `$NAME`.
    pub parts: BTreeMap<String, String>,
}

/// One run of one check. Written once by the run that made it, then only read.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct RunResult {
    pub id: String,
    pub check: String,
    pub key: String,
    pub parts: BTreeMap<String, String>,
    pub tree: String,
    /// The journal that ran it, so a result's origin is always visible.
    pub journal: String,
    /// Whose work it was when it ran; none when that was not known, as for results stored before
    /// this was kept.
    #[serde(default)]
    pub whose: Option<Whose>,
    pub stage: String,
    pub outcome: Outcome,
    pub exit_code: Option<i32>,
    pub started_at: Timestamp,
    pub duration_ms: u64,
    pub proofs: Vec<serde_json::Value>,
    /// For a check that reports findings: the ones in scope, worst first.
    #[serde(default)]
    pub findings: Vec<crate::findings::Finding>,
    /// Findings outside the scope (on lines this change did not touch).
    #[serde(default)]
    pub findings_elsewhere: usize,
    /// For a check with a tests reader: how many tests ran; zero when there is no count.
    #[serde(default)]
    pub tests: Option<u64>,
    /// For a check that measures coverage: what its report measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<crate::coverage::Measured>,
    /// For a check whose reader names tests: each test case that ran, and whether it failed
    /// (from patterns, those the `failed` and `passed` ones it has name).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cases: Vec<crate::counts::Case>,
    /// The tests its runner skipped, for a check whose reader names them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
    /// It was judged by a Fearlezz that fails a check whose findings report nobody could read.
    /// False in results stored before that, whose pass may stand on such a report.
    #[serde(default)]
    pub reports_read: bool,
    /// Whether its tool left a findings report, where that was noted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    /// It was judged by a Fearlezz that knows whether the last of joined commands ran. False in
    /// results stored before that, whose findings may have explained that it never did.
    #[serde(default)]
    pub joined_judged: bool,
    /// It was judged by a Fearlezz that lets no finding explain a recording that failed. False in
    /// results stored before that.
    #[serde(default)]
    pub recording_judged: bool,
    /// The [`crate::read::READERS`] that judged its test and coverage reports, its cargo build, its
    /// joined commands and its SARIF results; 0 in results stored before a report that breaks off
    /// failed its check.
    #[serde(default)]
    pub readers: u32,
    /// Why it failed, known where it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// What alone failed it, where `why` holds only its exit: an older Fearlezz skips a result
    /// with a reason it does not know, and may reuse a pass before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// What a result stored before `why` said instead, read only to derive it.
    #[serde(flatten, skip_serializing)]
    pub(crate) before_why: BeforeWhy,
    pub dir: PathBuf,
    pub log: PathBuf,
}

impl RunResult {
    /// Why this failed run failed.
    pub(crate) fn failure(&self) -> Why {
        match self.cause {
            Some(Cause::Recording) => Why::Unrecorded,
            None => self.why.clone().unwrap_or(Why::Exit(self.exit_code)),
        }
    }

    /// It never got to say anything about its inputs, so it proves nothing either way.
    pub(crate) fn proves_nothing(&self) -> bool {
        self.why.as_ref().is_some_and(Why::proves_nothing)
    }

    /// A pass of `check` that does not say its findings, JUnit or coverage reports could be read
    /// to their end, or that a findings report was there though its tool always leaves one, or
    /// whose findings may hide a joined command that never ran, a recording that failed or a build
    /// script of cargo's that did, or that left out or dropped a SARIF result which may name no file: the
    /// check runs once more, and until then this says nothing about its inputs. It is no failure
    /// either, so the run that replaces it makes nothing unstable. The key stays, since what a
    /// person said of a check's pictures holds while it does. So does a failure for a missing report
    /// alone say nothing once the tool may leave none.
    pub(crate) fn may_be_unread(&self, check: &Check) -> bool {
        let findings = !self.reports_read && self.parts.contains_key(FINDINGS_PART);
        let missing = check.always_reports() && self.report != Some(Report::Left);
        let tests = self.readers
            < check.needs_reader(self.exit_code, self.findings_elsewhere, &self.findings);
        let joined = !self.joined_judged && crate::joined::may_hide(check, self.exit_code);
        let recording = !self.recording_judged && crate::record::may_hide(check, self.exit_code);
        match self.outcome {
            Outcome::Passed => findings || missing || tests || joined || recording,
            Outcome::Failed => !check.always_reports() && self.report == Some(Report::Missing),
        }
    }

    /// Whether `check` ended well here and failed only for findings or a proof line nobody could
    /// read, or for the findings report its tool did not leave. On the base commit such a run
    /// still shows which tests pass there and the pictures it could list. A coverage report it did
    /// not leave, or two pictures of one name, is more than that.
    pub(crate) fn only_unread(&self, check: &Check) -> bool {
        self.exit_code == Some(0)
            && matches!(self.why, Some(Why::Unread(_)))
            && !self.cases.iter().any(|c| c.failed)
            && (check.coverage.is_none() || self.coverage.is_some())
            && crate::look::shared_name(&self.proofs).is_none()
    }
}

/// Which passes of a check the final stage of a piece of work counts: only ones the work made
/// itself, so nothing another branch or a fork's code left in the store stands in for it.
#[derive(Clone, Copy)]
pub(crate) struct AtFinal<'a> {
    journal: &'a str,
    stage: &'a str,
    check: &'a Check,
    git: &'a crate::git::Git,
}

impl<'a> AtFinal<'a> {
    /// For `check` at the final stage `stage` of `journal`, in `git`'s worktree.
    pub(crate) fn of(
        journal: &'a str,
        stage: &'a str,
        check: &'a Check,
        git: &'a crate::git::Git,
    ) -> AtFinal<'a> {
        AtFinal {
            journal,
            stage,
            check,
            git,
        }
    }

    /// The journal alone does not say whose a pass is, since one can go on over branches. A pass
    /// of the project's own counts unless the work here turns out to be a fork's; one made before
    /// the final stage not for a check that needs services or the preview, since it may have used
    /// data the work left behind. A fork's counts only when made at the final stage, and only for
    /// that same pull request. Of one made while it was not known whose it was, only the final
    /// stage's own counts, or work `gh` cannot be asked about would never be done.
    pub(crate) fn counts(&self, run: &RunResult) -> bool {
        if run.journal != self.journal {
            return false;
        }
        let at_final = run.stage == self.stage;
        let needs = &self.check.needs;
        let here = || crate::title::whose(self.git);
        match run.whose {
            Some(Whose::Own) => {
                (at_final || !needs.services && !needs.preview)
                    && !matches!(here(), Some(Whose::Fork(_)))
            }
            Some(Whose::Fork(_)) => at_final && here() == run.whose,
            None => at_final,
        }
    }
}

/// The fields a result stored before it kept its `why`, so results already on a machine still
/// read as they did.
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct BeforeWhy {
    #[serde(default)]
    proof_errors: Vec<String>,
    #[serde(default)]
    missing_secret: Option<String>,
    #[serde(default)]
    no_preview: Option<NoPreview>,
    #[serde(default)]
    generated: Option<Generated>,
}

impl RunResult {
    /// A result as it reads now: a pass stored before a proof line nobody can read failed its
    /// check is a failure, and a failed one stored before it kept its `why` has it, as it was
    /// read then. A pass whose findings may not have been read is told apart by
    /// [`RunResult::may_be_unread`].
    fn reread(mut self) -> RunResult {
        if self.outcome == Outcome::Passed {
            let (_, unread) = crate::run::read_proofs(&self.dir.join("proof.jsonl"));
            if let Some(why) = unread.into_iter().next() {
                self.outcome = Outcome::Failed;
                self.why = Some(Why::Unread(why));
            }
            return self;
        }
        if self.why.is_some() {
            return self;
        }
        let old = std::mem::take(&mut self.before_why);
        let tool = (self.exit_code == Some(crate::run::NOT_FOUND))
            .then(|| crate::run::missing_command(&self.log))
            .flatten();
        self.why = Some(match (old.missing_secret, old.no_preview, tool) {
            (Some(name), _, _) => Why::Secret(name),
            (_, Some(why), _) => Why::Preview(why),
            (_, _, Some(tool)) => Why::MissingTool(tool),
            _ => crate::run::shown(
                &self.findings,
                old.generated,
                self.tests,
                self.exit_code,
                old.proof_errors,
            ),
        });
        self
    }
}

/// What a passing run showed against one base commit: how its pictures compare and what red
/// before green found. A run compared with another base says nothing about this one, so the
/// record is kept in the run's folder under the base commit and read for the base the work
/// stands on now; none means the comparison is still to make.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct AgainstBase {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Looked>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub red: Option<crate::red::Mark>,
}

/// How a run's pictures were compared with the base.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Looked {
    /// There was nothing to compare: no pictures on either side, or the same inputs.
    Nothing,
    /// The folder of the look.
    At(PathBuf),
}

impl AgainstBase {
    fn path(run: &RunResult, base: &str) -> PathBuf {
        run.dir.join("against").join(format!("{base}.json"))
    }

    /// What `run` showed against `base`, if it was compared with it.
    pub(crate) fn of(run: &RunResult, base: &str) -> Option<AgainstBase> {
        let bytes = fs::read(Self::path(run, base)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Records another part of what `run` showed against `base`.
    pub(crate) fn update(
        run: &RunResult,
        base: &str,
        change: impl FnOnce(&mut AgainstBase),
    ) -> Result<()> {
        // A red verdict and a look may arrive from different worktrees.
        let _hold = Lease::take(&run.dir.join("against.lock"), Mode::Only)?;
        let mut record = Self::of(run, base).unwrap_or_default();
        change(&mut record);
        let path = Self::path(run, base);
        write_atomic(&path, serde_json::to_vec_pretty(&record)?)
    }
}

/// Results unused this long, that no journal active in that time points at, are deleted.
pub(crate) const KEEP_DAYS: i64 = 30;

pub(crate) struct Store {
    root: PathBuf,
}

/// Hashes file contents once per command, however many checks read the same file.
#[derive(Default)]
pub(crate) struct Hasher {
    files: HashMap<String, String>,
}

impl Hasher {
    /// `changed_lines` is the digest of the lines a findings check is judged on, if any;
    /// `env` is what of the `[env]` the checkout at `root` runs its commands in shapes results.
    pub(crate) fn inputs(
        &mut self,
        root: &Path,
        check: &Check,
        env: &crate::config::EnvKey,
        files: &[String],
        changed_lines: Option<&str>,
    ) -> Result<Inputs> {
        let mut parts = BTreeMap::new();
        if let Some(digest) = changed_lines {
            parts.insert("(changed lines)".into(), digest.to_string());
        }
        for name in &check.command.env {
            let value = std::env::var(name).unwrap_or_default();
            parts.insert(format!("${name}"), sha256_hex(value.as_bytes()));
        }
        // Only the names: even a digest of a secret's value is not kept on disk.
        if !check.command.secrets.is_empty() {
            let mut names = check.command.secrets.clone();
            names.sort();
            parts.insert("(secrets)".into(), sha256_hex(names.join("\n").as_bytes()));
        }
        if let Some(builtin) = &check.builtin {
            parts.insert("(shipped)".into(), crate::config::SHIPPED.into());
            parts.insert(
                "(builtin)".into(),
                sha256_hex(builtin.fingerprint().as_bytes()),
            );
            // Rewording a commit keeps its tree, so the messages are inputs of their own.
            if let crate::config::Builtin::Commits(commits) = builtin {
                let messages = commits.messages_text(root)?;
                parts.insert("(messages)".into(), sha256_hex(messages.as_bytes()));
            }
            for path in builtin.files() {
                let hash = match fs::read(root.join(&path)) {
                    Ok(bytes) => sha256_hex(&bytes),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => "(absent)".into(),
                    Err(e) => return Err(e).with_context(|| format!("reading {path}")),
                };
                parts.insert(path, hash);
            }
        }
        if let Some(spec) = check.findings.as_ref().filter(|s| !s.tools.is_empty()) {
            let levels = spec.levels.fingerprint(&spec.tools);
            parts.insert("(lints)".into(), sha256_hex(levels.as_bytes()));
        }
        if let Some(spec) = &check.findings {
            parts.insert(FINDINGS_PART.into(), definition(&spec.judged()));
        }
        if let Some(reader) = &check.tests {
            parts.insert("(tests)".into(), definition(reader));
            // Which tests may pass only on a rerun decides whether a run passed.
            if !check.flaky_tests.patterns().is_empty() {
                parts.insert(
                    "(flaky tests)".into(),
                    definition(&check.flaky_tests.patterns()),
                );
            }
        }
        if let Some(coverage) = &check.coverage {
            parts.insert("(coverage)".into(), definition(coverage));
            // Coverage never counts a test file, so which files are tests changes its verdict.
            parts.insert("(test files)".into(), definition(&check.test_files));
        }
        if let Some(pictures) = check.pictures.taken() {
            parts.insert("(pictures)".into(), definition(&pictures));
        }
        if !check.generates.patterns().is_empty() {
            parts.insert("(generates)".into(), definition(&check.generates));
        }
        if let Some(shell) = env.shell.as_ref().filter(|_| check.builtin.is_none()) {
            parts.insert("(shell)".into(), sha256_hex(shell.as_bytes()));
        }
        // Each folder's copy of a check runs the same command on other files.
        if let Some(dir) = &check.command.dir {
            parts.insert("(dir)".into(), sha256_hex(dir.as_bytes()));
        }
        // The simulator's device type or the display's size shape what the check sees.
        if check.needs.screen.owned() {
            parts.insert("(screen)".into(), definition(&check.needs.screen));
        }
        if let Some(services) = env.services.as_ref().filter(|_| check.needs.services) {
            parts.insert("(services)".into(), sha256_hex(services.as_bytes()));
        }
        if let Some(preview) = env.preview.as_ref().filter(|_| check.needs.preview) {
            parts.insert("(preview)".into(), sha256_hex(preview.as_bytes()));
        }
        for path in files.iter().filter(|p| check.reads(p)) {
            let hash = if let Some(h) = self.files.get(path) {
                h.clone()
            } else {
                let bytes = fs::read(root.join(path)).with_context(|| format!("reading {path}"))?;
                let h = sha256_hex(&bytes);
                self.files.insert(path.clone(), h.clone());
                h
            };
            parts.insert(path.clone(), hash);
        }
        let mut key = Sha256::new();
        key.update(RESULT_FORMAT.as_bytes());
        key.update(b"\0");
        // Steps apart, so they never key like one script of the same lines.
        key.update(check.run().as_bytes());
        if check.command.steps.len() > 1 {
            key.update(format!("\0{} steps", check.command.steps.len()).as_bytes());
        }
        for (name, hash) in &parts {
            key.update(b"\0");
            key.update(name.as_bytes());
            key.update(b"\0");
            key.update(hash.as_bytes());
        }
        Ok(Inputs {
            key: hex::encode(key.finalize()),
            parts,
        })
    }
}

/// The format of a stored result, part of every key. Bump it when what a result holds or
/// means changes, so results stored before run again (2: JUnit results keep each case;
/// 3: and the name of each skipped one).
const RESULT_FORMAT: &str = "fearlezz/3";

/// The part of the key that says how a check's findings are read, there only with findings.
const FINDINGS_PART: &str = "(findings)";

/// A part of the key from a definition as Fearlezz parsed it, so a field added to it joins
/// the key without anyone writing it down.
fn definition(parsed: &impl std::fmt::Debug) -> String {
    sha256_hex(format!("{parsed:?}").as_bytes())
}

impl Store {
    pub(crate) fn open(common: &Path) -> Store {
        Store {
            root: common.join("fearlezz").join("results"),
        }
    }

    /// Every worktree holds this from selecting results through publishing their proof.
    pub(crate) fn using_results(&self) -> Result<Lease> {
        Lease::take(&self.root.join(".lock"), Mode::Shared)
    }

    /// A fresh folder for a run's proof files.
    pub(crate) fn new_run_dir(&self, key: &str, id: &str) -> Result<PathBuf> {
        let dir = self.root.join(key).join(id);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    pub(crate) fn save(&self, result: &RunResult) -> Result<()> {
        let path = self
            .root
            .join(&result.key)
            .join(format!("{}.json", result.id));
        fs::write(path, serde_json::to_vec_pretty(result)?)?;
        Ok(())
    }

    /// Every result that says something about these inputs of `check`, oldest first.
    pub(crate) fn for_key(&self, check: &Check, key: &str) -> Vec<RunResult> {
        let mut results = self.stored(key);
        results.retain(|r| !r.may_be_unread(check));
        results
    }

    /// Every result on these inputs, oldest first, a pass that may hide an unread report too.
    pub(crate) fn stored(&self, key: &str) -> Vec<RunResult> {
        let Ok(entries) = fs::read_dir(self.root.join(key)) else {
            return Vec::new();
        };
        let mut results: Vec<RunResult> = entries
            .filter_map(std::result::Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| fs::read(e.path()).ok())
            .filter_map(|b| serde_json::from_slice(&b).ok())
            .map(RunResult::reread)
            .collect();
        results.sort_by(|a, b| a.id.cmp(&b.id));
        results
    }

    pub(crate) fn get(&self, key: &str, id: &str) -> Option<RunResult> {
        let bytes = fs::read(self.root.join(key).join(format!("{id}.json"))).ok()?;
        serde_json::from_slice(&bytes).ok().map(RunResult::reread)
    }

    /// Deletes the results nothing reads again. For each set of inputs it keeps the latest
    /// result (reuse and the look's before), the latest pass and the latest fail (so an
    /// unstable check stays known), and every result in `named` (what journals point at).
    /// Inputs whose newest result is older than [`KEEP_DAYS`] and that `named` does not
    /// mention go entirely; they cost one rerun if that code returns. Runs at most once a
    /// day; returns how many results it deleted.
    pub(crate) fn prune(
        &self,
        named: impl FnOnce() -> Result<BTreeSet<(String, String)>>,
        now: Timestamp,
    ) -> Result<usize> {
        // Never wait behind a running check. The last run out can do the cleanup.
        let Some(_hold) = Lease::try_take(&self.root.join(".lock"), Mode::Only)? else {
            return Ok(0);
        };
        let marker = self.root.join(".pruned");
        let day = 24 * 3600;
        if let Ok(text) = fs::read_to_string(&marker)
            && let Ok(last) = text.trim().parse::<Timestamp>()
            && now.as_second() - last.as_second() < day
        {
            return Ok(0);
        }
        let named = named()?;
        let mut deleted = 0;
        let mut retained = looks::Retained::default();
        let mut incomplete = None;
        ensure!(
            self.root.symlink_metadata()?.is_dir(),
            "expected a results folder"
        );
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            ensure!(!entry.file_type()?.is_symlink(), "linked result key");
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let key = name.to_str().context("invalid result key")?.to_owned();
            let results = match inventory(&entry.path(), &key, &mut retained) {
                Ok(results) => results,
                Err(error) => {
                    // One unreadable key keeps its own results and all looks. Other
                    // keys still get their usual daily cleanup.
                    incomplete = Some(error);
                    continue;
                }
            };
            let Some(newest) = results.last() else {
                continue;
            };
            let mentioned = results
                .iter()
                .any(|r| named.contains(&(key.clone(), r.id.clone())));
            let old = now.as_second() - newest.started_at.as_second() > KEEP_DAYS * day;
            let keep: BTreeSet<&str> = if old && !mentioned {
                BTreeSet::new()
            } else {
                let last_of = |o: Outcome| results.iter().rfind(|r| r.outcome == o);
                [
                    Some(newest),
                    last_of(Outcome::Passed),
                    last_of(Outcome::Failed),
                ]
                .into_iter()
                .flatten()
                .chain(
                    results
                        .iter()
                        .filter(|r| named.contains(&(key.clone(), r.id.clone()))),
                )
                .map(|r| r.id.as_str())
                .collect()
            };
            for r in &results {
                if keep.contains(r.id.as_str()) {
                    retained.media(r);
                    continue;
                }
                // The record first: a folder without one is a run still going, never touched.
                fs::remove_file(entry.path().join(format!("{}.json", r.id)))?;
                let dir = entry.path().join(&r.id);
                if dir.exists() {
                    fs::remove_dir_all(&dir)?;
                }
                deleted += 1;
            }
            if keep.is_empty() {
                // Only when empty: another command may be starting a run here.
                if let Err(e) = fs::remove_dir(entry.path())
                    && !matches!(
                        e.kind(),
                        std::io::ErrorKind::DirectoryNotEmpty | std::io::ErrorKind::NotFound
                    )
                {
                    return Err(e.into());
                }
            }
        }
        write_atomic(&marker, now.to_string())?;
        if let Some(error) = incomplete {
            return Err(error.context("skipping comparison cleanup"));
        }
        let since = now.checked_sub(jiff::SignedDuration::from_hours(KEEP_DAYS * 24))?;
        retained.prune(&self.root.with_file_name("looks"), since.into())?;
        Ok(deleted)
    }

    /// Same inputs gave both outcomes: a flaky check or an input nobody declared.
    pub(crate) fn unstable(&self, check: &Check, key: &str) -> bool {
        let results = self.for_key(check, key);
        // A run that never got going says nothing about the inputs.
        results.iter().any(|r| r.outcome == Outcome::Passed)
            && results
                .iter()
                .any(|r| r.outcome == Outcome::Failed && !r.proves_nothing())
    }
}

/// Unlike reuse, deletion needs a complete inventory. Never derive a path to
/// remove from an unchecked id, or overlook an unfinished run's references.
fn inventory(dir: &Path, key: &str, retained: &mut looks::Retained) -> Result<Vec<RunResult>> {
    let mut results = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        let path = file.path();
        ensure!(!file.file_type()?.is_symlink(), "linked result");
        if file.file_type()?.is_dir() {
            retained.references(&path)?;
        } else if path.extension().is_some_and(|ext| ext == "json") {
            ensure!(file.metadata()?.is_file(), "expected a result file");
            let result: RunResult = serde_json::from_slice(&fs::read(&path)?)
                .with_context(|| format!("reading {}", path.display()))?;
            ensure!(
                result.key == key
                    && path.file_stem() == Some(result.id.as_ref())
                    && path.with_extension("").file_name() == Some(result.id.as_ref())
                    && result.dir == path.with_extension(""),
                "misplaced result {}",
                path.display()
            );
            results.push(result);
        }
    }
    results.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::READERS;

    /// A failed result as Fearlezz stored it before results kept their `why`.
    const BEFORE_WHY: &str = r#"{
        "id": "1", "check": "deploy", "key": "k", "parts": {}, "tree": "t", "journal": "j",
        "stage": "working", "outcome": "failed", "exit_code": null,
        "started_at": "2026-11-01T00:00:00Z", "duration_ms": 1, "proofs": [],
        "proof_errors": [], "missing_secret": "API_TOKEN", "dir": "/r", "log": "/r/log"
    }"#;

    #[test]
    fn a_result_stored_before_why_reads_as_it_did() {
        let read: RunResult = serde_json::from_str(BEFORE_WHY).unwrap();
        let read = read.reread();
        assert_eq!(read.why, Some(Why::Secret("API_TOKEN".into())));
        assert!(read.proves_nothing());
        let written = serde_json::to_value(&read).unwrap();
        assert_eq!(written["why"], serde_json::json!({ "secret": "API_TOKEN" }));
        assert!(written.get("missing_secret").is_none(), "{written}");
        assert!(written.get("proof_errors").is_none(), "{written}");
    }

    /// What a person said of a check's pictures holds while its key does, so a Fearlezz that
    /// judges a report more strictly tells old passes apart by `reports_read`, not by the key.
    #[test]
    fn a_findings_check_is_keyed_as_before_an_unread_report_failed_it() {
        let spec = crate::config::FindingsSpec {
            read: crate::findings::Reader::Sarif,
            on: crate::findings::Scope::Changed,
            tools: Vec::new(),
            levels: crate::lints::Lints::default(),
            level: None,
            fix: None,
            in_tests: BTreeSet::new(),
            exits: BTreeSet::from([1]),
            silent: false,
        };
        let before = (
            &spec.read,
            spec.on,
            spec.level,
            &spec.fix,
            &spec.in_tests,
            &spec.exits,
        );
        assert_eq!(definition(&spec.judged()), definition(&before));
    }

    /// Findings used to explain the exit of a command whose recording failed, so a pass from then
    /// that may be one says nothing, here or in a proof of CI. Any other still stands.
    #[test]
    fn a_pass_that_may_hide_a_failed_recording_says_nothing_until_it_ran_once_more() {
        let project = tempfile::tempdir().unwrap();
        let init = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(project.path())
            .status();
        assert!(init.unwrap().success());
        let check = |lines: &str| {
            let config = format!("[check.app]\nrun = \"app\"\nstage = \"look\"\n{lines}\n");
            fs::write(project.path().join("fearlezz.toml"), config).unwrap();
            let config = crate::config::Config::load(project.path(), project.path()).unwrap();
            config.checks.into_iter().find(|c| c.id == "app").unwrap()
        };
        let record = "record = { still = \"home\" }";
        let both = format!("{record}\nfindings = \"jsonl\"");
        for (lines, exit, hides) in [
            (both.as_str(), Some(1), true),
            // Its recording worked, or no finding would have passed it.
            (&both, Some(0), false),
            (&both, Some(2), false),
            (&both, None, false),
            (record, Some(1), false),
            ("findings = \"jsonl\"", Some(1), false),
        ] {
            let check = check(lines);
            for judged in [false, true] {
                let mut pass = serde_json::json!({
                    "id": "1", "check": "app", "key": "k", "parts": {}, "tree": "t",
                    "journal": "j", "stage": "look", "outcome": "passed", "exit_code": exit,
                    "started_at": "2026-12-28T00:00:00Z", "duration_ms": 1, "proofs": [],
                    "reports_read": true, "joined_judged": true, "readers": READERS,
                    "dir": "/r", "log": "/r/log"
                });
                if judged {
                    pass["recording_judged"] = true.into();
                }
                let pass: RunResult = serde_json::from_value(pass).unwrap();
                let says_nothing = hides && !judged;
                assert_eq!(pass.may_be_unread(&check), says_nothing, "{lines} {exit:?}");
                let shown = crate::proof::ran(&check, "look", &pass, None);
                let stands = crate::proof::exit_judged(&check, &shown);
                assert_eq!(stands, !says_nothing, "{lines} {exit:?}");
                let shown = serde_json::to_value(&shown).unwrap();
                let said = shown.get("recording_judged").is_some();
                assert_eq!(said, hides && judged, "{shown}");
            }
        }
    }
}
