//! Findings: problems a check reports at a file and line, like a linter's warnings. A check
//! that declares `findings` passes when no gate finding is in scope. By default only findings
//! on lines the change added or modified count, so old code never blocks new work; a finding
//! marked `anywhere` (a compile error) counts wherever it is, because changing one line can
//! break another.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use crate::read::{Place, Run, Source};

pub(crate) use fearlezz_proof::findings::{Finding, Level};

/// Where a check's findings come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Reader {
    /// `cargo ... --message-format=json` on stdout.
    Cargo,
    /// SARIF 2.1 in `$FEARLEZZ_OUT/findings.sarif`, or on stdout.
    Sarif,
    /// One finding per line in `$FEARLEZZ_OUT/findings.jsonl`, in this module's shape.
    Jsonl,
    /// `dart analyze --format=machine` on stdout.
    Dart,
    /// `eslint --format json` on stdout.
    Eslint,
    /// `svelte-check --output machine-verbose` on stdout.
    Svelte,
    /// `terraform validate -json` (or OpenTofu's `tofu validate -json`) on stdout.
    Terraform,
    /// `yamllint -f parsable` on stdout.
    Yamllint,
}

/// Which findings count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Scope {
    /// Findings on lines the change added or modified.
    #[default]
    Changed,
    Everywhere,
}

/// How a format's words for severity map to levels: each word it names, and `*` for any
/// other word. A word the table gives no level is skipped.
type Levels = &'static [(&'static str, Level)];

/// The level `levels` gives the severity word `word`.
fn level(levels: Levels, word: &str) -> Option<Level> {
    let named = |w: &str| levels.iter().find(|(n, _)| *n == w).map(|&(_, l)| l);
    named(word).or_else(|| named("*"))
}

/// A findings format: its name in `findings`, where its tool writes, its severity words, how
/// its text is read into findings and what could not be read, and the exit codes its tools end
/// with when they reported problems.
struct Format {
    name: &'static str,
    source: Source<'static>,
    levels: Levels,
    parse: Parse,
    exits: &'static [u8],
}

/// The findings a format read, and what it could not read.
type Read = (Vec<Finding>, Vec<String>);

/// Rules, as the tool reports them, that test code may break (`FindingsSpec::in_tests`).
type InTests = BTreeSet<String>;

/// How a format's text is read into findings.
type Parse = fn(&str, Levels, &InTests) -> Read;

impl Reader {
    /// The format table: one row per reader.
    fn format(self) -> Format {
        use Level::{Flag, Gate, Hint};
        let stdout = Source::Stdout;
        let (name, source, levels, parse): (_, _, Levels, Parse) = match self {
            Reader::Cargo => (
                "cargo",
                stdout,
                &[("error", Gate), ("warning", Flag)],
                cargo,
            ),
            Reader::Sarif => (
                "sarif",
                Source::Out {
                    file: "findings.sarif",
                    else_stdout: true,
                },
                &[("error", Gate), ("warning", Flag), ("*", Hint)],
                sarif,
            ),
            Reader::Jsonl => (
                "jsonl",
                Source::Out {
                    file: "findings.jsonl",
                    else_stdout: false,
                },
                &[],
                jsonl,
            ),
            Reader::Dart => (
                "dart",
                stdout,
                &[("ERROR", Gate), ("WARNING", Gate), ("INFO", Gate)],
                dart,
            ),
            Reader::Eslint => ("eslint", stdout, &[("2", Gate), ("*", Flag)], eslint),
            Reader::Svelte => ("svelte", stdout, &[("ERROR", Gate), ("*", Flag)], svelte),
            Reader::Terraform => (
                "terraform",
                stdout,
                &[("warning", Flag), ("*", Gate)],
                terraform,
            ),
            Reader::Yamllint => (
                "yamllint",
                stdout,
                &[("error", Gate), ("*", Flag)],
                yamllint,
            ),
        };
        let exits: &[u8] = match self {
            Reader::Cargo => &[101],
            // Infos, warnings, errors.
            Reader::Dart => &[1, 2, 3],
            // Errors, and with `--strict` warnings alone.
            Reader::Yamllint => &[1, 2],
            Reader::Sarif | Reader::Jsonl | Reader::Eslint | Reader::Svelte | Reader::Terraform => {
                &[1]
            }
        };
        Format {
            name,
            source,
            levels,
            parse,
            exits,
        }
    }

    /// As written in `findings`.
    pub(crate) fn name(self) -> &'static str {
        self.format().name
    }

    /// The exit codes its tools end with when they reported problems, unless the check says.
    pub(crate) fn exits(self) -> &'static [u8] {
        self.format().exits
    }

    /// Whether each problem its tools report blocks, before a check or a lint table says
    /// otherwise. For cargo only those of a build that failed count, and such a build always
    /// leaves one that blocks.
    pub(crate) fn blocks(self) -> bool {
        let levels = self.format().levels;
        self == Reader::Cargo
            || !levels.is_empty() && levels.iter().all(|(_, level)| *level == Level::Gate)
    }

    /// Whether the check's stdout holds the findings, so it is kept apart from the log.
    pub(crate) fn reads_stdout(self) -> bool {
        self.format().source.reads_stdout()
    }

    /// Reads the findings a run of `steps` left, placed in the repository, and what could not be
    /// read.
    pub(crate) fn read(self, run: &Run<'_>, steps: &[String], in_tests: &InTests) -> Read {
        let format = self.format();
        let text = match self.text(run) {
            Ok(text) => text,
            Err(why) => return (Vec::new(), vec![why]),
        };
        if !text.trim_start().starts_with('{') && self.wrote_no_file(run, steps) {
            return (Vec::new(), Vec::new());
        }
        let (mut found, errors) = if self == Reader::Sarif {
            sarif_placed(&text, format.levels, &|file| run.place(file))
        } else {
            (format.parse)(&text, format.levels, in_tests)
        };
        // One that alone failed the build is told by the build that says nothing of why.
        if self == Reader::Cargo && !found.iter().any(|f| f.message == UNSAID) {
            let log = std::fs::read(run.out.join(crate::read::LOG)).unwrap_or_default();
            found.extend(failed_scripts(&text, &String::from_utf8_lossy(&log)));
        }
        // The checkout's own folder is lost as the path "", which a SARIF result without a file has.
        let (unlocated, named): (Vec<_>, Vec<_>) = found
            .into_iter()
            .partition(|f| self == Reader::Sarif && f.file.is_empty());
        let mut found = place(named, run);
        found.extend(unlocated);
        (found, errors)
    }

    fn text(self, run: &Run<'_>) -> Result<String, String> {
        let format = self.format();
        let reports = format.source.read(run, format.name)?;
        Ok(reports.into_iter().map(|r| r.text).collect())
    }

    /// Whether a step names the file its tool writes the findings into and none is there, so
    /// what stands on stdout instead may be the tool's words for people, no report.
    fn wrote_no_file(self, run: &Run<'_>, steps: &[String]) -> bool {
        let Source::Out { file, .. } = self.format().source else {
            return false;
        };
        steps.iter().any(|step| step.contains(file)) && !run.out.join(file).exists()
    }

    /// Whether its tools may leave no report when they found nothing, unless the check says. Any
    /// tool may write SARIF or jsonl, and some of those stay silent.
    pub(crate) fn silent(self) -> bool {
        match self {
            Reader::Sarif | Reader::Jsonl | Reader::Dart | Reader::Yamllint => true,
            Reader::Cargo | Reader::Eslint | Reader::Svelte | Reader::Terraform => false,
        }
    }

    /// Whether its tool prints only findings, so silence is all it says when there are none.
    pub(crate) fn prints_only_findings(self) -> bool {
        matches!(self, Reader::Dart | Reader::Yamllint)
    }

    /// Whether a run of `steps` left the report its tool writes, also when it finds nothing: a
    /// document, a file, or the message or line its tool ends with.
    pub(crate) fn left(self, run: &Run<'_>, steps: &[String]) -> bool {
        // One that is there but cannot be opened is told by reading it.
        let text = self.text(run).unwrap_or_default();
        match self {
            Reader::Cargo => text
                .lines()
                .any(|line| line.starts_with("{\"reason\":\"build-finished\"")),
            Reader::Svelte => text
                .lines()
                .filter_map(svelte_record)
                .any(|record| record.starts_with("COMPLETED ")),
            Reader::Jsonl => self.report(run.out).is_some(),
            Reader::Sarif => {
                let text = text.trim_start();
                !text.is_empty() && (text.starts_with('{') || !self.wrote_no_file(run, steps))
            }
            Reader::Eslint | Reader::Terraform | Reader::Dart | Reader::Yamllint => {
                !text.trim().is_empty()
            }
        }
    }

    /// What [`Reader::left`] looked for and where.
    pub(crate) fn looked_for(self) -> &'static str {
        match self {
            Reader::Cargo => "no build-finished message on stdout",
            Reader::Sarif => "no $FEARLEZZ_OUT/findings.sarif and no SARIF on stdout",
            Reader::Jsonl => "no $FEARLEZZ_OUT/findings.jsonl",
            Reader::Eslint => "no ESLint JSON on stdout",
            Reader::Svelte => "no COMPLETED line on stdout",
            Reader::Terraform => "no validate -json document on stdout",
            Reader::Dart | Reader::Yamllint => "nothing on stdout",
        }
    }

    /// The file in `out` its tool writes the findings into, and when and how long it is; None
    /// where there is none, as when they are on stdout.
    pub(crate) fn report(self, out: &Path) -> Option<(std::time::SystemTime, u64)> {
        let Source::Out { file, .. } = self.format().source else {
            return None;
        };
        let written = out.join(file).metadata().ok()?;
        Some((written.modified().ok()?, written.len()))
    }

    /// The files in `out` its tool may leave the findings in, the first that is there holding
    /// them.
    pub(crate) fn places(self, out: &Path) -> Vec<PathBuf> {
        let source = self.format().source;
        let file = match source {
            Source::Out { file, .. } => Some(file),
            Source::Stdout | Source::Output | Source::Glob(_) => None,
        };
        let stdout = source.reads_stdout().then_some(crate::read::STDOUT);
        file.into_iter()
            .chain(stdout)
            .map(|name| out.join(name))
            .collect()
    }

    /// Whether `text` holds what this reads: a finding, or a report it cannot read whole.
    pub(crate) fn reads(self, text: &str, in_tests: &InTests) -> bool {
        let format = self.format();
        let (found, errors) = (format.parse)(text, format.levels, in_tests);
        !found.is_empty() || !errors.is_empty()
    }

    /// Whether the tool's own words allow that it failed for what it found: cargo says how its
    /// build ended, and one that succeeded, or never ended, failed for something else, such as
    /// a test after it.
    pub(crate) fn bears_out(self, run: &Run<'_>) -> bool {
        self != Reader::Cargo
            || self
                .text(run)
                .unwrap_or_default()
                .lines()
                .filter(|line| line.starts_with("{\"reason\":\"build-finished\""))
                .filter_map(|line| serde_json::from_str::<Value>(line).ok())
                .next_back()
                .is_some_and(|v| v.get("success") == Some(&Value::Bool(false)))
    }
}

/// Findings with each file a repository path. A path that names no file here was written from
/// another folder (a tool run in a subfolder): judging it would hide it as "elsewhere", so its
/// findings become one blocking finding instead.
pub(crate) fn place(mut found: Vec<Finding>, run: &Run<'_>) -> Vec<Finding> {
    let mut lost = BTreeSet::new();
    for f in found.iter_mut().filter(|f| !f.file.is_empty()) {
        f.file = match run.place(&f.file) {
            Place::Repo(p) | Place::Outside(p) => p,
            Place::Lost(p) => {
                lost.insert(p.clone());
                p
            }
        };
    }
    if !lost.is_empty() {
        found.retain(|f| !lost.contains(&f.file));
        let names: Vec<&str> = lost.iter().take(3).map(String::as_str).collect();
        found.push(Finding {
            fix: Some(
                "run the tool so it names paths from the repository root, or from an absolute \
                 path"
                    .into(),
            ),
            ..unplaced(&format!(
                "findings name {}{}, which are not files from the repository root",
                names.join(", "),
                if lost.len() > 3 { " and more" } else { "" }
            ))
        });
    }
    found
}

/// Lines the change added or modified, per file.
#[derive(Default)]
pub(crate) struct Changed {
    files: BTreeMap<String, Lines>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Lines {
    /// A file the base does not have.
    All,
    Ranges(Vec<(u32, u32)>),
}

impl Changed {
    /// From `git diff -U0` against the base, the files the base does not have, and every
    /// changed path. A changed path the diff text did not yield (an unusual name git quotes)
    /// counts as changed everywhere, so it can never hide a finding.
    pub(crate) fn from_diff(diff: &str, new_files: &[String], all: &BTreeSet<String>) -> Changed {
        let mut files: BTreeMap<String, Lines> = BTreeMap::new();
        let mut current: Option<String> = None;
        let mut old: Option<String> = None;
        // The old and new lines left in the hunk being read: an added `++ x` reads `+++ x`,
        // never a header. A context line (git merges near hunks by `diff.interHunkContext`)
        // is on both sides.
        let (mut old_left, mut new_left) = (0, 0);
        for line in diff.lines() {
            let side = match line.as_bytes().first() {
                Some(b'-') if old_left > 0 => Some((1, 0)),
                Some(b'+') if new_left > 0 => Some((0, 1)),
                Some(b' ') if old_left > 0 && new_left > 0 => Some((1, 1)),
                _ => None,
            };
            if let Some((o, n)) = side {
                old_left -= o;
                new_left -= n;
                continue;
            }
            // Git ends a header path that holds a space with a tab.
            if let Some(path) = line.strip_prefix("--- ") {
                old = path
                    .trim_end_matches('\t')
                    .strip_prefix("a/")
                    .map(String::from);
            } else if let Some(path) = line.strip_prefix("+++ ") {
                current = path
                    .trim_end_matches('\t')
                    .strip_prefix("b/")
                    .map(String::from);
                // A deleted file has no lines left, but the change still touched it.
                if let Some(p) = current.as_ref().or(old.as_ref()) {
                    files.entry(p.clone()).or_insert(Lines::Ranges(Vec::new()));
                }
            } else if let Some(hunk) = line.strip_prefix("@@ ") {
                let Some((removed, (start, count))) = ranges(hunk) else {
                    continue;
                };
                (old_left, new_left) = (removed, count);
                if let (Some(path), true) = (&current, count > 0)
                    && let Some(Lines::Ranges(r)) = files.get_mut(path)
                {
                    r.push((start, start + count - 1));
                }
            }
        }
        for f in new_files {
            files.insert(f.clone(), Lines::All);
        }
        for f in all {
            files.entry(f.clone()).or_insert(Lines::All);
        }
        Changed { files }
    }

    /// Every path the change touched: added, modified or deleted.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// Whether the change added or modified line `line` of `path`.
    pub(crate) fn has_line(&self, path: &str, line: u32) -> bool {
        match self.files.get(path) {
            None => false,
            Some(Lines::All) => true,
            Some(Lines::Ranges(r)) => r.iter().any(|&(a, b)| a <= line && line <= b),
        }
    }

    fn touches(&self, f: &Finding) -> bool {
        let end = f.end_line.unwrap_or(f.line).max(f.line);
        match self.files.get(&f.file) {
            None => false,
            Some(Lines::All) => true,
            // A finding that names no line (a vulnerable dependency in a lockfile) belongs to
            // its whole file, so it counts when the change touched the file at all.
            Some(Lines::Ranges(_)) if f.line == 0 => true,
            Some(Lines::Ranges(r)) => r.iter().any(|&(a, b)| f.line <= b && a <= end),
        }
    }

    /// A digest of the changed lines in the files `reads` accepts, so a result is reused only
    /// when it was judged against the same lines.
    pub(crate) fn digest(&self, reads: impl Fn(&str) -> bool) -> String {
        let mut h = Sha256::new();
        for (path, lines) in self.files.iter().filter(|(p, _)| reads(p)) {
            h.update(path.as_bytes());
            h.update(format!("{lines:?}\0").as_bytes());
        }
        hex::encode(h.finalize())
    }
}

/// `-a,b +c,d @@` gives how many lines it removes, `b`, and the added range `(c, d)`; a
/// missing count means one line.
fn ranges(hunk: &str) -> Option<(u32, (u32, u32))> {
    let range = |sign: char| -> Option<(u32, u32)> {
        let part = hunk.split_whitespace().find_map(|p| p.strip_prefix(sign))?;
        let mut parts = part.splitn(2, ',');
        let start = parts.next()?.parse().ok()?;
        let count = match parts.next() {
            Some(c) => c.parse().ok()?,
            None => 1,
        };
        Some((start, count))
    };
    Some((range('-')?.1, range('+')?))
}

/// What a run's findings mean for the check.
pub(crate) struct Verdict {
    pub passed: bool,
    /// The findings in scope, worst first.
    pub counted: Vec<Finding>,
    /// Findings outside the scope, not shown.
    pub elsewhere: usize,
}

/// Judges a run's findings: it fails on a gate finding in scope. Whether its exit is one the
/// findings explain is [`crate::config::FindingsSpec::explains`].
pub(crate) fn judge(found: Vec<Finding>, scope: Scope, changed: &Changed) -> Verdict {
    // A tool may report one problem once per build target.
    let mut unique: Vec<Finding> = Vec::with_capacity(found.len());
    for f in found {
        if !unique.contains(&f) {
            unique.push(f);
        }
    }
    let (mut counted, other): (Vec<Finding>, Vec<Finding>) = unique
        .into_iter()
        .partition(|f| scope == Scope::Everywhere || f.anywhere || changed.touches(f));
    counted.sort_by(|a, b| (b.level, &a.file, a.line).cmp(&(a.level, &b.file, b.line)));
    let gated = counted.iter().any(|f| f.level == Level::Gate);
    Verdict {
        passed: !gated,
        counted,
        elsewhere: other.len(),
    }
}

/// Whether `f` is one of Fearlezz's own of what it could not place ([`unplaced`]), told by its shape
/// at whatever level its check gives it. No result of SARIF had it before [`crate::read::SARIF_READER`].
pub(crate) fn is_unplaced(f: &Finding) -> bool {
    f.anywhere && f.file.is_empty() && f.rule.is_empty() && f.line == 0
}

/// A gate finding with no file, counted wherever the change is.
fn unplaced(message: &str) -> Finding {
    Finding {
        anywhere: true,
        ..Finding::new("", 0, Level::Gate, "", message)
    }
}

/// A line number a tool wrote as JSON.
fn line_of(v: &Value) -> Option<u32> {
    u32::try_from(v.as_u64()?).ok()
}

/// The report `tool` wrote as one JSON document, none when it said nothing at all.
fn document(tool: &str, text: &str) -> Result<Option<Value>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    serde_json::from_str(text)
        .map(Some)
        .map_err(|e| format!("{tool}: {e}"))
}

/// The objects of `list`, the `what` of a report `tool` wrote. A part of another shape than the
/// tool writes cannot be read, which goes to `errors`.
fn objects<'v>(
    (tool, what): (&str, &str),
    list: Option<&'v Value>,
    errors: &mut Vec<String>,
) -> Vec<&'v Value> {
    let Some(list) = list.and_then(Value::as_array) else {
        errors.push(format!("{tool}: it has no list of {what}"));
        return Vec::new();
    };
    let (objects, others): (Vec<_>, Vec<_>) = list.iter().partition(|v| v.is_object());
    if !others.is_empty() {
        errors.push(format!("{tool}: its list of {what} holds something else"));
    }
    objects
}

/// Cargo names files from its workspace folder, which may be a subfolder of the repository:
/// the file is looked up from the crate's folder upwards, and made absolute when found.
fn cargo_path(file: &str, manifest: Option<&str>) -> String {
    if file.starts_with('/') {
        return file.to_string();
    }
    let Some(manifest) = manifest else {
        return file.to_string();
    };
    Path::new(manifest)
        .ancestors()
        .skip(1)
        .map(|dir| dir.join(file))
        .find(|p| p.is_file())
        .map_or_else(|| file.to_string(), |p| p.to_string_lossy().to_string())
}

/// Cargo's JSON messages, one per line among the lines it prints for people. Lints (a code
/// like `clippy::unwrap_used` or `unused_variables`) count on changed lines; hard errors
/// (`E0308`, or no code) count anywhere. A lint of `in_tests` in an integration test crate is
/// dropped: all of that crate is test code, not only what clippy sees inside `#[test]`.
#[expect(
    clippy::indexing_slicing,
    reason = "a serde_json Value indexed by a missing key or position is Null; it never panics"
)]
fn cargo(text: &str, levels: Levels, in_tests: &InTests) -> Read {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    let mut build_failed = false;
    for (n, line) in text.lines().enumerate() {
        // `cargo test` prints its tests' output among the messages; each message starts so.
        if !line.starts_with("{\"reason\":") {
            continue;
        }
        let v = match serde_json::from_str::<Value>(line) {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("cargo line {}: {e}", n + 1));
                continue;
            }
        };
        if v["reason"] == "build-finished" && v["success"] == false {
            build_failed = true;
        }
        if v["reason"] != "compiler-message" {
            continue;
        }
        let m = &v["message"];
        let Some(word) = m["level"].as_str() else {
            errors.push(format!("cargo line {}: its message has no level", n + 1));
            continue;
        };
        let Some(level) = level(levels, word) else {
            continue;
        };
        let message = m["message"].as_str().unwrap_or("");
        let Some(span) = m["spans"]
            .as_array()
            .and_then(|s| s.iter().find(|s| s["is_primary"] == true))
        else {
            // An error without a place (a linker or dependency failure) still counts, except
            // the summaries like "aborting due to 2 previous errors".
            if level == Level::Gate && !message.starts_with("aborting due to") {
                found.push(unplaced(message));
            }
            continue;
        };
        let code = m["code"]["code"].as_str().unwrap_or("");
        let test_crate = v["target"]["kind"]
            .as_array()
            .is_some_and(|kinds| kinds.iter().any(|k| k == "test"));
        if test_crate && in_tests.contains(code) {
            continue;
        }
        if code == "dead_code_pub_in_binary" && library(&v["target"]) {
            continue;
        }
        let hard = code.is_empty()
            || (code.len() == 5
                && code.starts_with('E')
                && code.bytes().skip(1).all(|b| b.is_ascii_digit()));
        // Clippy's help is either a suggestion or a link to the lint's page.
        let helps: Vec<&Value> = m["children"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["level"] == "help")
            .collect();
        let text = |c: &Value| c["message"].as_str().unwrap_or("").to_string();
        let link = |c: &Value| text(c).starts_with("for further information");
        let fix = helps.iter().find(|c| !link(c)).map(|c| {
            // A suggestion spread over several places reads wrong in one line; name it only.
            let parts: Vec<&str> = c["spans"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s["suggested_replacement"].as_str())
                .collect();
            match parts[..] {
                [r] if !r.is_empty() => format!("{}: `{r}`", text(c)),
                _ => text(c),
            }
        });
        let why = helps.iter().find(|c| link(c)).map(|c| {
            text(c)
                .trim_start_matches("for further information visit ")
                .to_string()
        });
        let Some(file) = span["file_name"].as_str() else {
            errors.push(format!("cargo line {}: its message names no file", n + 1));
            continue;
        };
        let file = cargo_path(file, v["manifest_path"].as_str());
        found.push(Finding {
            end_line: line_of(&span["line_end"]),
            fix,
            why,
            anywhere: level == Level::Gate && hard,
            ..Finding::new(
                file,
                line_of(&span["line_start"]).unwrap_or(0),
                level,
                code,
                message,
            )
        });
    }
    // A failed build script or a crash leaves no compiler message; it must not pass because
    // some unrelated warning exists.
    if build_failed && !found.iter().any(|f| f.level == Level::Gate) {
        found.push(unplaced(UNSAID));
    }
    (found, errors)
}

/// What a failed build is told by when cargo left no error in its messages.
const UNSAID: &str = "cargo reported a failed build without saying where; see the log";

/// The build scripts that failed in the last build of `messages`, cargo's JSON, which says nothing
/// of them: an old lint that fails the build too would hide them. Cargo says it in a line of its
/// own in `log`, and what a script or a tool quotes is no such line or names another crate, so the
/// messages have to bear it out: that build made the crate's script, and not each of them ran.
fn failed_scripts(messages: &str, log: &str) -> Vec<Finding> {
    let messages: Vec<Value> = messages
        .lines()
        .filter(|line| line.starts_with("{\"reason\":"))
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let reason = |v: &Value| v.get("reason").and_then(Value::as_str).map(String::from);
    let mut builds = messages.split_inclusive(|v| reason(v).as_deref() == Some("build-finished"));
    let failed = |build: &&[Value]| {
        let last = build.last().and_then(|v| v.get("success"));
        last == Some(&Value::Bool(false))
    };
    let Some(build) = builds.next_back().filter(failed) else {
        return Vec::new();
    };
    // Scripts made and not run, by the id of their crate.
    let mut left: BTreeMap<&str, i32> = BTreeMap::new();
    for v in build {
        let script = v
            .pointer("/target/kind")
            .and_then(Value::as_array)
            .is_some_and(|kinds| kinds.iter().any(|k| k == "custom-build"));
        let one = match reason(v).as_deref() {
            Some("compiler-artifact") if script => 1,
            Some("build-script-executed") => -1,
            _ => continue,
        };
        if let Some(id) = v.get("package_id").and_then(Value::as_str) {
            *left.entry(id).or_default() += one;
        }
    }
    log.lines()
        .filter_map(|line| {
            let line = said(line);
            let (name, version) = failed_script(line.strip_prefix("error: ")?)?;
            left.iter()
                .any(|(id, &left)| left > 0 && is_crate(id, name, version))
                .then(|| {
                    unplaced(&format!(
                        "the build script of {name} v{version} failed; see the log"
                    ))
                })
        })
        .collect()
}

/// Whether cargo's package id `id` is of the crate `name` at `version`: `<url>#<name>@<version>`,
/// `<url>/<name>#<version>`, or before Cargo 1.77 `<name> <version> (<url>)`.
fn is_crate(id: &str, name: &str, version: &str) -> bool {
    if id.starts_with(&format!("{name} {version} (")) {
        return true;
    }
    id.rsplit_once('#').is_some_and(|(url, of)| {
        let path = url.split('?').next().unwrap_or(url);
        of == format!("{name}@{version}") || of == version && path.rsplit('/').next() == Some(name)
    })
}

/// The crate and version whose build script cargo's `error` is about: it exited badly, logged an
/// error itself (`cargo::error`), or printed what cargo does not take, at all or for the oldest Rust
/// the crate builds with.
fn failed_script(error: &str) -> Option<(&str, &str)> {
    let quoted = error
        .strip_prefix("failed to run custom build command for `")
        .or_else(|| Some(error.split_once(" build script of `")?.1))
        .or_else(|| Some(error.split_once(" minimum supported Rust version of `")?.1));
    let Some(named) = quoted else {
        return error.split_once(": ")?.0.split_once('@');
    };
    let (name, rest) = named.split_once(" v")?;
    Some((name, rest.split([' ', '`']).next()?))
}

/// What a terminal shows of `line` in the end: what came after its last progress bar, without
/// colours and other escapes (`ESC [`, numbers, a letter).
fn said(line: &str) -> String {
    let last = line.trim_end().rsplit('\r').next().unwrap_or_default();
    let mut parts = last.split("\u{1b}[");
    let mut shown = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part.find(|c: char| c.is_ascii_alphabetic());
        shown.push_str(end.and_then(|at| part.get(at + 1..)).unwrap_or_default());
    }
    shown
}

/// Whether cargo's target is a library. A library's own build never reports
/// `dead_code_pub_in_binary`; its unit tests build as a binary, where every public item only
/// other crates use looks unused, and cargo names that build by the library's target.
fn library(target: &Value) -> bool {
    const LIBRARY: [&str; 6] = ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"];
    target["kind"].as_array().is_some_and(|kinds| {
        kinds
            .iter()
            .any(|k| k.as_str().is_some_and(|k| LIBRARY.contains(&k)))
    })
}

/// `SEVERITY|TYPE|CODE|FILE|LINE|COLUMN|LENGTH|MESSAGE` lines among the analyzer's other
/// output. Every issue blocks, as `flutter analyze` fails on any; compile errors count
/// anywhere.
fn dart(text: &str, levels: Levels, _: &InTests) -> Read {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.splitn(8, '|').collect();
        let [severity, kind, code, file, number, _, _, message] = fields[..] else {
            if let [severity, _, ..] = fields[..]
                && level(levels, severity).is_some()
            {
                errors.push(format!("dart line {}: it breaks off", n + 1));
            }
            continue;
        };
        // A table another tool printed: the analyzer's severities are words in capitals.
        if severity.is_empty() || !severity.bytes().all(|b| b.is_ascii_uppercase()) {
            continue;
        }
        match (level(levels, severity), number.parse()) {
            (Some(level), Ok(number)) => found.push(Finding {
                anywhere: matches!(kind, "COMPILE_TIME_ERROR" | "SYNTACTIC_ERROR"),
                ..Finding::new(file, number, level, code.to_lowercase(), message)
            }),
            (None, _) => errors.push(format!(
                "dart line {}: no such severity as {severity}",
                n + 1
            )),
            (_, Err(e)) => errors.push(format!("dart line {}: line {number}: {e}", n + 1)),
        }
    }
    (found, errors)
}

/// ESLint's JSON: one entry per file with its messages. Severity 2 blocks; a message without
/// a rule is a parse error, which counts anywhere.
fn eslint(text: &str, levels: Levels, _: &InTests) -> Read {
    let files = match document("ESLint JSON", text) {
        Ok(Some(json)) => json,
        Ok(None) => return (Vec::new(), Vec::new()),
        Err(why) => return (Vec::new(), vec![why]),
    };
    let (mut found, mut errors) = (Vec::new(), Vec::new());
    for file in objects(("ESLint JSON", "files"), Some(&files), &mut errors) {
        if !file["filePath"].is_string() {
            errors.push("ESLint JSON: a file has no filePath".into());
        }
        for m in objects(
            ("ESLint JSON", "messages in a file"),
            file.get("messages"),
            &mut errors,
        ) {
            let Some(level) = level(levels, &m["severity"].to_string()) else {
                continue;
            };
            let rule = m["ruleId"].as_str().unwrap_or("");
            found.push(Finding {
                end_line: line_of(&m["endLine"]),
                anywhere: rule.is_empty(),
                ..Finding::new(
                    file["filePath"].as_str().unwrap_or(""),
                    line_of(&m["line"]).unwrap_or(0),
                    level,
                    rule,
                    m["message"].as_str().unwrap_or(""),
                )
            });
        }
    }
    (found, errors)
}

/// What a line of svelte-check says after the time in milliseconds each begins with; None for one
/// another tool printed among them, such as the `svelte-kit sync` before it.
fn svelte_record(line: &str) -> Option<&str> {
    let (time, record) = line.split_once(' ')?;
    (time.len() >= 13 && time.parse::<u64>().is_ok()).then_some(record)
}

/// svelte-check's machine-verbose lines: a timestamp, then one diagnostic as JSON, its lines
/// counted from 0. An error (types, compile) blocks wherever it is, as tsc fails on any; a
/// warning (a11y, state, css) is a flag.
#[expect(
    clippy::indexing_slicing,
    reason = "a serde_json Value indexed by a missing key or position is Null; it never panics"
)]
fn svelte(text: &str, levels: Levels, _: &InTests) -> Read {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for line in text.lines() {
        let Some(json) = svelte_record(line).filter(|record| record.starts_with('{')) else {
            continue;
        };
        let d: Value = match serde_json::from_str(json) {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("svelte-check line: {e}"));
                continue;
            }
        };
        let Some(word) = d["type"].as_str() else {
            errors.push("svelte-check line: it has no type".into());
            continue;
        };
        let Some(level) = level(levels, word) else {
            continue;
        };
        let from_zero = |at: &Value| line_of(&at["line"])?.checked_add(1);
        // A TypeScript error's code is a number, a Svelte warning's a name.
        let code = match &d["code"] {
            Value::String(s) => s.clone(),
            Value::Number(n) => format!("ts{n}"),
            Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => String::new(),
        };
        // The first line; Svelte adds a link to its docs on the next.
        let message = d["message"].as_str().and_then(|m| m.lines().next());
        found.push(Finding {
            end_line: from_zero(&d["end"]),
            anywhere: level == Level::Gate,
            ..Finding::new(
                d["filename"].as_str().unwrap_or(""),
                from_zero(&d["start"]).unwrap_or(0),
                level,
                code,
                message.unwrap_or(""),
            )
        });
    }
    (found, errors)
}

/// A result's file. Some tools (ktlint) name it relative to a base folder the run declares.
#[expect(
    clippy::indexing_slicing,
    reason = "a serde_json Value indexed by a missing key or position is Null; it never panics"
)]
fn sarif_file(run: &Value, location: &Value) -> String {
    let uri = location["uri"].as_str().unwrap_or("");
    let Some(base) = location["uriBaseId"]
        .as_str()
        .and_then(|id| run["originalUriBaseIds"][id]["uri"].as_str())
    else {
        return uri.to_string();
    };
    let base = base.strip_prefix("file://").unwrap_or(base);
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for part in uri.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    format!("/{}", parts.join("/"))
}

/// The file a result of `run` is about, with the location that names it, or no file with its first
/// location. A location names a file itself or by its index in the run's list of files, and many a
/// result names only a function or module before a file. What the first location says itself always
/// decides, there or not, and so does a base folder in the checkout it names alone, which blocks as
/// any path that is no file; any other name counts only where `placed` finds a file.
#[expect(
    clippy::indexing_slicing,
    reason = "a serde_json Value indexed by a missing key or position is Null; it never panics"
)]
fn sarif_place<'v>(
    run: &'v Value,
    result: &'v Value,
    placed: &dyn Fn(&str) -> Place,
) -> (String, &'v Value) {
    let there = |file: &String| !matches!(placed(file), Place::Lost(_));
    let own = |location: &Value| {
        let named = location["uri"].as_str().is_some_and(|uri| !uri.is_empty());
        named.then(|| sarif_file(run, location))
    };
    let listed = |location: &Value| {
        let index = usize::try_from(location["index"].as_u64()?).ok()?;
        own(&run["artifacts"][index]["location"]).filter(there)
    };
    let first = &result["locations"][0]["physicalLocation"];
    let at = &first["artifactLocation"];
    if let Some(file) = own(at) {
        return (file, first);
    }
    let base = sarif_file(run, at);
    if !base.is_empty() && !matches!(placed(&base), Place::Outside(_)) {
        return (base, first);
    }
    let locations = result["locations"].as_array().into_iter().flatten();
    locations
        .map(|location| &location["physicalLocation"])
        .find_map(|place| {
            let at = &place["artifactLocation"];
            let file = own(at).filter(there).or_else(|| listed(at))?;
            Some((file, place))
        })
        .unwrap_or((String::new(), first))
}

/// SARIF 2.1, each result where [`sarif_place`] finds it, taking every file a report names for one
/// of the repository.
fn sarif(text: &str, levels: Levels, _: &InTests) -> Read {
    sarif_placed(text, levels, &|file| Place::Repo(file.to_string()))
}

/// SARIF 2.1: each run's results at the first file they name, as `placed` finds it. A result
/// without a level is a warning, as the standard says, and a run without results (or null, as Go
/// writes an empty list) found none.
#[expect(
    clippy::indexing_slicing,
    reason = "a serde_json Value indexed by a missing key or position is Null; it never panics"
)]
fn sarif_placed(text: &str, levels: Levels, placed: &dyn Fn(&str) -> Place) -> Read {
    let doc = match document("SARIF", text) {
        Ok(Some(json)) => json,
        Ok(None) => return (Vec::new(), Vec::new()),
        Err(why) => return (Vec::new(), vec![why]),
    };
    let (mut found, mut errors) = (Vec::new(), Vec::new());
    for run in objects(("SARIF", "runs"), doc.get("runs"), &mut errors) {
        let results = run.get("results").filter(|r| !r.is_null());
        if results.is_none() {
            continue;
        }
        for r in objects(("SARIF", "results in a run"), results, &mut errors) {
            let Some(level) = level(levels, r["level"].as_str().unwrap_or("warning")) else {
                continue;
            };
            if !r["message"].is_object() {
                errors.push("SARIF: a result has no message".into());
            }
            let (file, place) = sarif_place(run, r, placed);
            found.push(Finding {
                end_line: line_of(&place["region"]["endLine"]),
                fix: r["fixes"][0]["description"]["text"]
                    .as_str()
                    .map(String::from),
                ..Finding::new(
                    file,
                    line_of(&place["region"]["startLine"]).unwrap_or(0),
                    level,
                    r["ruleId"].as_str().unwrap_or(""),
                    r["message"]["text"].as_str().unwrap_or(""),
                )
            });
        }
    }
    (found, errors)
}

/// `validate -json` diagnostics. An error means the configuration does not hold together, so
/// it counts wherever it is, as a compile error does; a warning counts on changed lines.
fn terraform(text: &str, levels: Levels, _: &InTests) -> Read {
    let doc = match document("validate -json", text) {
        Ok(Some(json)) => json,
        Ok(None) => return (Vec::new(), Vec::new()),
        Err(why) => return (Vec::new(), vec![why]),
    };
    let mut errors = Vec::new();
    let listed = doc.get("diagnostics");
    let found = objects(("validate -json", "diagnostics"), listed, &mut errors)
        .into_iter()
        .filter_map(|d| {
            let text = |key: &str| d.get(key).and_then(Value::as_str);
            let level = level(levels, text("severity").unwrap_or(""))?;
            let range = d.get("range");
            let at = |end: &str| line_of(range?.get(end)?.get("line")?);
            let detail = text("detail").filter(|s| !s.is_empty());
            let file = range
                .and_then(|r| r.get("filename"))
                .and_then(Value::as_str);
            Some(Finding {
                end_line: at("end"),
                why: detail.map(String::from),
                anywhere: level == Level::Gate,
                ..Finding::new(
                    file.unwrap_or(""),
                    at("start").unwrap_or(0),
                    level,
                    "validate",
                    text("summary").unwrap_or(""),
                )
            })
        })
        .collect();
    (found, errors)
}

/// `file:line:column: [level] message (rule)`: an error is a gate, a warning a flag, as the
/// project's yamllint config sets each rule's level.
fn yamllint(text: &str, levels: Levels, _: &InTests) -> Read {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for (n, l) in text.lines().enumerate() {
        let Some((place, rest)) = l.split_once(": [") else {
            continue;
        };
        // Another tool's line: yamllint's name a file, a line and a column.
        let mut parts = place.rsplitn(3, ':');
        let column = parts.next().is_some_and(|c| c.parse::<u32>().is_ok());
        if !column || parts.nth(1).is_none_or(str::is_empty) {
            continue;
        }
        let read = || -> Option<Finding> {
            let mut parts = place.rsplitn(3, ':');
            let _column = parts.next()?;
            let line = parts.next()?.parse().ok()?;
            let file = parts.next()?;
            let (word, rest) = rest.split_once("] ")?;
            let (message, rule) = match rest.rsplit_once(" (") {
                Some((m, r)) if r.ends_with(')') => (m, r.trim_end_matches(')')),
                _ => (rest, ""),
            };
            Some(Finding::new(
                file,
                line,
                level(levels, word)?,
                rule,
                message,
            ))
        };
        match read() {
            Some(f) => found.push(f),
            None => errors.push(format!(
                "yamllint line {}: not file:line:column: [level]",
                n + 1
            )),
        }
    }
    (found, errors)
}

/// One finding per line in this module's shape.
fn jsonl(text: &str, _: Levels, _: &InTests) -> Read {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for (n, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        match serde_json::from_str(line) {
            Ok(f) => found.push(f),
            Err(e) => errors.push(format!("findings.jsonl line {}: {e}", n + 1)),
        }
    }
    (found, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `reader` reads from `text`, its paths as the tool wrote them.
    fn parse(reader: Reader, text: &str) -> (Vec<Finding>, Vec<String>) {
        let format = reader.format();
        (format.parse)(text, format.levels, &BTreeSet::new())
    }

    fn cargo(text: &str) -> Vec<Finding> {
        parse(Reader::Cargo, text).0
    }

    /// A path a tool wrote, from the checkout at `root`, whether or not a file is there.
    fn relative(file: &str, root: &Path) -> String {
        let run = Run {
            out: root,
            root,
            folder: None,
            since: std::time::SystemTime::UNIX_EPOCH,
        };
        match run.place(file) {
            Place::Repo(p) | Place::Outside(p) | Place::Lost(p) => p,
        }
    }

    #[test]
    fn every_reader_has_its_own_name() {
        let all = [
            Reader::Cargo,
            Reader::Sarif,
            Reader::Jsonl,
            Reader::Dart,
            Reader::Eslint,
            Reader::Svelte,
            Reader::Terraform,
            Reader::Yamllint,
        ];
        let names: BTreeSet<&str> = all.iter().map(|r| r.name()).collect();
        assert_eq!(names.len(), all.len());
        for r in all {
            let named: Reader = serde_json::from_value(Value::from(r.name())).unwrap();
            assert_eq!(named, r);
            assert_eq!(r.reads_stdout(), r != Reader::Jsonl);
        }
    }

    #[test]
    fn cargo_paths_are_found_from_the_crate_folder_upwards() {
        let dir = std::env::temp_dir().join(format!("fz-cargo-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("backend/app/src")).unwrap();
        std::fs::write(dir.join("backend/app/src/lib.rs"), "").unwrap();
        let manifest = dir.join("backend/app/Cargo.toml");
        let manifest = manifest.to_str();
        // From the workspace folder above the crate, and from the crate folder itself.
        let found = cargo_path("app/src/lib.rs", manifest);
        assert_eq!(found, dir.join("backend/app/src/lib.rs").to_string_lossy());
        assert_eq!(cargo_path("src/lib.rs", manifest), found);
        assert_eq!(cargo_path("missing.rs", manifest), "missing.rs");
        assert_eq!(cargo_path("/rustc/x.rs", manifest), "/rustc/x.rs");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn finding(file: &str, line: u32, level: Level) -> Finding {
        Finding::new(file, line, level, "r", "m")
    }

    const DIFF: &str = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -3,0 +4,2 @@ fn x\n+one\n+two\n@@ -9 +11 @@\n-old\n+new\n@@ -20,3 +22,0 @@\n-gone\n";

    #[test]
    fn only_added_and_modified_lines_count() {
        let changed = Changed::from_diff(DIFF, &["src/new.rs".into()], &BTreeSet::new());
        let touched = |file: &str, line| changed.touches(&finding(file, line, Level::Gate));
        assert!(touched("src/a.rs", 4) && touched("src/a.rs", 5) && touched("src/a.rs", 11));
        assert!(!touched("src/a.rs", 6) && !touched("src/a.rs", 22));
        assert!(!touched("src/other.rs", 4));
        assert!(touched("src/new.rs", 900));
    }

    #[test]
    fn a_gate_on_old_lines_does_not_fail_but_a_hard_error_does() {
        let changed = Changed::from_diff(DIFF, &[], &BTreeSet::new());
        let old = vec![finding("src/a.rs", 30, Level::Gate)];
        let v = judge(old.clone(), Scope::Changed, &changed);
        assert!(v.passed);
        assert_eq!((v.counted.len(), v.elsewhere), (0, 1));
        assert!(!judge(old, Scope::Everywhere, &changed).passed);

        let mut broken_caller = finding("src/a.rs", 30, Level::Gate);
        broken_caller.anywhere = true;
        assert!(!judge(vec![broken_caller], Scope::Changed, &changed).passed);
    }

    #[test]
    fn cargo_lints_count_on_changed_lines_and_errors_anywhere() {
        let lint = r#"{"reason":"compiler-message","message":{"level":"error","message":"used `unwrap()` on an `Option` value","code":{"code":"clippy::unwrap_used"},"spans":[{"file_name":"src/a.rs","line_start":4,"line_end":4,"is_primary":true}],"children":[{"level":"help","message":"for further information visit https://lints/unwrap"},{"level":"help","message":"consider using `expect()`"}]}}"#;
        let hard = r#"{"reason":"compiler-message","message":{"level":"error","message":"mismatched types","code":{"code":"E0308"},"spans":[{"file_name":"src/b.rs","line_start":9,"line_end":9,"is_primary":true}],"children":[]}}"#;
        let summary = r#"{"reason":"compiler-message","message":{"level":"error","message":"aborting due to 2 previous errors","code":null,"spans":[],"children":[]}}"#;
        let found = cargo(&format!("{lint}\nCompiling x\n{hard}\n{summary}\n"));
        assert_eq!(found.len(), 2);
        let twice = judge(
            cargo(&format!("{lint}\n{lint}\n")),
            Scope::Everywhere,
            &Changed::default(),
        );
        assert_eq!(twice.counted.len(), 1);
        assert_eq!(
            (found[0].rule.as_str(), found[0].anywhere),
            ("clippy::unwrap_used", false)
        );
        assert_eq!(found[0].fix.as_deref(), Some("consider using `expect()`"));
        assert_eq!(found[0].why.as_deref(), Some("https://lints/unwrap"));
        assert!(found[1].anywhere);
    }

    #[test]
    fn a_failed_cargo_build_without_a_placed_error_still_fails() {
        let old_warning = r#"{"reason":"compiler-message","message":{"level":"warning","message":"unused","code":{"code":"unused_variables"},"spans":[{"file_name":"src/a.rs","line_start":30,"line_end":30,"is_primary":true}],"children":[]}}"#;
        let linker = r#"{"reason":"compiler-message","message":{"level":"error","message":"linking with `cc` failed","code":null,"spans":[],"children":[]}}"#;
        let failed = r#"{"reason":"build-finished","success":false}"#;
        let changed = Changed::from_diff(DIFF, &[], &BTreeSet::new());
        let script = cargo(&format!("{old_warning}\n{failed}\n"));
        assert!(!judge(script, Scope::Changed, &changed).passed);
        let link = cargo(&format!("{old_warning}\n{linker}\n{failed}\n"));
        assert_eq!(link.iter().filter(|f| f.level == Level::Gate).count(), 1);
        assert!(!judge(link, Scope::Changed, &changed).passed);
    }

    #[test]
    fn an_added_line_that_looks_like_a_header_keeps_the_hunks_after_it() {
        // An added `++ x` shows as `+++ x` in the diff, a removed `-- x` as `--- x`.
        let diff = "diff --git a/q.sql b/q.sql\n--- a/q.sql\n+++ b/q.sql\n@@ -1 +1,2 @@\n-old\n+++ added\n+--- also added\n@@ -9,0 +10 @@\n+later\n";
        let changed = Changed::from_diff(diff, &[], &BTreeSet::new());
        let touched = |line| changed.touches(&finding("q.sql", line, Level::Gate));
        assert!(
            touched(1) && touched(2) && touched(10),
            "{:?}",
            changed.files
        );
        assert!(!touched(5));
        assert_eq!(changed.paths().collect::<Vec<_>>(), ["q.sql"]);
    }

    #[test]
    fn context_lines_in_a_hunk_never_hide_the_next_file() {
        // `diff.interHunkContext` merges near hunks with context lines between them.
        let diff = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -1,3 +1,3 @@\n-x\n+y\n same\n-z\n+w\ndiff --git a/b.rs b/b.rs\n--- a/b.rs\n+++ b/b.rs\n@@ -5 +5 @@\n-old\n+new\n";
        let changed = Changed::from_diff(diff, &[], &BTreeSet::new());
        assert!(
            changed.touches(&finding("b.rs", 5, Level::Gate)),
            "{:?}",
            changed.files
        );
        assert!(changed.touches(&finding("a.rs", 3, Level::Gate)));
    }

    #[test]
    fn a_changed_path_the_diff_text_misses_counts_everywhere() {
        let all: BTreeSet<String> = ["odd \"name\".rs".to_string()].into();
        let changed = Changed::from_diff("", &[], &all);
        assert!(changed.touches(&finding("odd \"name\".rs", 7, Level::Gate)));
        let spaced = "--- a/my file.rs\t\n+++ b/my file.rs\t\n@@ -1 +1 @@\n-a\n+b\n";
        let changed = Changed::from_diff(spaced, &[], &BTreeSet::new());
        assert!(changed.touches(&finding("my file.rs", 1, Level::Gate)));
    }

    #[test]
    fn dart_issues_block_and_compile_errors_count_anywhere() {
        let out = "ERROR|COMPILE_TIME_ERROR|INVALID_ASSIGNMENT|/r/lib/a.dart|3|11|3|A value of type 'String' can't be assigned.\nINFO|LINT|PREFER_DOUBLE_QUOTES|/r/lib/a.dart|2|20|3|Unnecessary use of single quotes.\nAnalyzing try...\n";
        let (found, _) = parse(Reader::Dart, out);
        assert_eq!(found.len(), 2);
        assert!(found[0].anywhere && !found[1].anywhere);
        assert_eq!(
            (found[1].rule.as_str(), found[1].line),
            ("prefer_double_quotes", 2)
        );
        assert_eq!(relative(&found[1].file, Path::new("/r")), "lib/a.dart");
    }

    #[test]
    fn lines_a_reader_cannot_read_are_said() {
        let (found, errors) = parse(
            Reader::Cargo,
            "{\"reason\":\"compiler-message\",\nCompiling x\n",
        );
        assert_eq!((found.len(), errors.len()), (0, 1), "{errors:?}");
        assert!(errors[0].starts_with("cargo line 1: "), "{errors:?}");

        let (found, errors) = parse(
            Reader::Dart,
            "ERROR|COMPILE_TIME_ERROR|X|/r/a.dart|three|1|1|bad\nAnalyzing try...\n",
        );
        assert_eq!((found.len(), errors.len()), (0, 1), "{errors:?}");
        assert!(errors[0].starts_with("dart line 1: "), "{errors:?}");

        let (found, errors) = parse(Reader::Yamllint, "x.yaml:two:1: [error] bad (colons)\n");
        assert_eq!((found.len(), errors.len()), (0, 1), "{errors:?}");
        assert!(errors[0].starts_with("yamllint line 1: "), "{errors:?}");
    }

    #[test]
    fn sarif_results_become_findings() {
        let doc = r#"{"runs":[{"results":[{"ruleId":"no-eval","level":"error","message":{"text":"eval is evil"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"file:///repo/web/a.js"},"region":{"startLine":7}}}]}]}]}"#;
        let (found, errors) = parse(Reader::Sarif, doc);
        assert!(errors.is_empty(), "{errors:?}");
        let f = &found[0];
        assert_eq!(relative(&f.file, Path::new("/repo")), "web/a.js");
        assert_eq!(
            (f.line, f.level, f.rule.as_str()),
            (7, Level::Gate, "no-eval")
        );
    }

    #[test]
    fn sarif_paths_resolve_against_the_base_the_run_declares() {
        // ktlint names files relative to the home folder.
        let doc = r#"{"runs":[{"originalUriBaseIds":{"%SRCROOT%":{"uri":"file:///Users/me/"}},"results":[{"ruleId":"standard:filename","level":"error","message":{"text":"x"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"code/app/../app/src/A.kt","uriBaseId":"%SRCROOT%"},"region":{"startLine":1}}}]}]}]}"#;
        let (found, _) = parse(Reader::Sarif, doc);
        assert_eq!(
            relative(&found[0].file, Path::new("/Users/me/code/app")),
            "src/A.kt"
        );
    }

    #[test]
    fn svelte_check_errors_block_anywhere_and_warnings_flag() {
        let out = r#"1794884543133 START "/repo"
1794884543135 {"type":"WARNING","filename":"src/App.svelte","start":{"line":5,"character":0},"end":{"line":5,"character":17},"message":"`<img>` element should have an alt attribute\nhttps://svelte.dev/e/a11y_missing_attribute","code":"a11y_missing_attribute","source":"svelte"}
1794884543135 {"type":"ERROR","filename":"src/b.ts","start":{"line":0,"character":13},"end":{"line":0,"character":14},"message":"Type 'string' is not assignable to type 'number'.","code":2322}
1794884543135 COMPLETED 105 FILES 1 ERRORS 1 WARNINGS 2 FILES_WITH_PROBLEMS"#;
        let (found, errors) = parse(Reader::Svelte, out);
        assert!(errors.is_empty(), "{errors:?}");
        let got: Vec<_> = found
            .iter()
            .map(|f| {
                (
                    f.file.as_str(),
                    f.rule.as_str(),
                    f.line,
                    f.level,
                    f.anywhere,
                )
            })
            .collect();
        assert_eq!(
            got,
            vec![
                (
                    "src/App.svelte",
                    "a11y_missing_attribute",
                    6,
                    Level::Flag,
                    false
                ),
                ("src/b.ts", "ts2322", 1, Level::Gate, true),
            ]
        );
        assert_eq!(
            found[0].message,
            "`<img>` element should have an alt attribute"
        );
    }

    #[test]
    fn terraform_errors_count_anywhere_and_warnings_on_changed_lines() {
        let text = r#"{"diagnostics":[{"severity":"error","summary":"Reference to undeclared input variable","detail":"No nope.","range":{"filename":"main.tf","start":{"line":6},"end":{"line":6}}},{"severity":"warning","summary":"Deprecated","detail":"","range":{"filename":"main.tf","start":{"line":2},"end":{"line":3}}}]}"#;
        let (found, errors) = parse(Reader::Terraform, text);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].file.as_str(), found[0].line), ("main.tf", 6));
        assert!(found[0].anywhere && found[0].level == Level::Gate);
        assert_eq!(found[0].why.as_deref(), Some("No nope."));
        assert!(!found[1].anywhere && found[1].level == Level::Flag);
        assert_eq!(
            (found[1].end_line, found[1].why.as_deref()),
            (Some(3), None)
        );
    }

    #[test]
    fn yamllint_lines_become_findings() {
        let (found, _) = parse(
            Reader::Yamllint,
            "a/x.yaml:2:5: [error] too many spaces after colon (colons)\nx.yaml:1:4: [warning] truthy value should be one of [false, true] (truthy)\n",
        );
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].file.as_str(), found[0].line), ("a/x.yaml", 2));
        assert_eq!(
            (found[0].level, found[0].rule.as_str()),
            (Level::Gate, "colons")
        );
        assert_eq!(
            found[1].message,
            "truthy value should be one of [false, true]"
        );
        assert_eq!(found[1].level, Level::Flag);
    }

    #[test]
    fn eslint_messages_become_findings() {
        let doc = r#"[{"filePath":"/repo/src/a.ts","messages":[
            {"ruleId":"eqeqeq","severity":2,"message":"use ===","line":3,"endLine":3},
            {"ruleId":"no-console","severity":1,"message":"console","line":5},
            {"ruleId":null,"severity":2,"message":"Parsing error","line":9}]}]"#;
        let (found, errors) = parse(Reader::Eslint, doc);
        assert!(errors.is_empty(), "{errors:?}");
        let got: Vec<_> = found
            .iter()
            .map(|f| (f.rule.as_str(), f.line, f.level, f.anywhere))
            .collect();
        assert_eq!(
            got,
            vec![
                ("eqeqeq", 3, Level::Gate, false),
                ("no-console", 5, Level::Flag, false),
                // A parse error has no rule and fails wherever it is.
                ("", 9, Level::Gate, true),
            ]
        );
        assert_eq!(relative(&found[0].file, Path::new("/repo")), "src/a.ts");
    }
}
