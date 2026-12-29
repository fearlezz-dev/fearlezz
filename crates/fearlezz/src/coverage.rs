//! Coverage: which lines the change touched ran in no test, read from the report a test
//! runner writes while it tests. Each run of such lines is a finding of the rule `uncovered`,
//! so old untested code never counts and new untested code is always shown. A test check
//! declares it with `coverage`; it never makes a failed test run pass.
//!
//! How strict it is follows the project's coverage, against a target (80% unless the check
//! says otherwise): more tests add little above it, and tests written only to reach a number
//! prove nothing. At or above the target untested lines are hints. Under it, a change that
//! tests the target's share of its lines gets flags; one that does not is blocked. A level in
//! `[lints.coverage]` replaces this. Test files are never measured, nor files any check
//! generates: the check that writes them proves them.
//!
//! Three report formats cover every language piece: lcov (Rust through cargo-llvm-cov,
//! Vitest, Bun, Flutter, coverage.py), JaCoCo XML (Kotlin through Kover) and Go's
//! coverprofile.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};

use crate::config::Globs;
use crate::findings::{Changed, Finding, Level};
use crate::lints::{Lints, Tool};
use crate::read::{Glob, Place, Run, Source, Xml};

/// The share of lines, in percent, past which more tests add little.
const TARGET: u8 = 80;

/// A check's coverage: where its report is, its target, the `[lints.coverage]` table, and
/// the files any check of the config generates.
#[derive(Debug)]
pub(crate) struct Coverage {
    pub read: Reader,
    pub target: u8,
    pub levels: Lints,
    /// What each check's `generates` names, from the root, one list per check. A generated
    /// file is proven by the check that writes it, not by tests, so coverage never counts it.
    pub generated: Vec<Globs>,
}

/// Lines a test could run, and how many of them ran: of the project, and of the lines the
/// change added or modified. Test files count in neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Measured {
    pub lines: u64,
    pub covered: u64,
    pub changed_lines: u64,
    pub changed_covered: u64,
    /// Not all of it: part of a report could not be read, so it gives no share.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
}

impl Measured {
    /// The project's share, rounded down, so it is never shown above what it is.
    pub(crate) fn percent(self) -> u64 {
        (self.covered * 100).checked_div(self.lines).unwrap_or(100)
    }

    /// `coverage 62%, 9 of 12 changed lines`, as a run's line shows it.
    pub(crate) fn summary(self) -> String {
        format!(
            "coverage {}%, {} of {} changed lines",
            self.percent(),
            self.changed_covered,
            self.changed_lines
        )
    }

    /// The level of an untested changed line, and why.
    fn level(self, target: u8) -> (Level, String) {
        let target = u64::from(target);
        let meets = |covered: u64, lines: u64| covered * 100 >= target * lines;
        let project = self.percent();
        let (covered, lines) = (self.changed_covered, self.changed_lines);
        if meets(self.covered, self.lines) {
            (
                Level::Hint,
                format!(
                    "the project is at {project}%; at or above {target}% more tests add little, \
                     so test this only when it matters"
                ),
            )
        } else if meets(covered, lines) {
            (
                Level::Flag,
                format!(
                    "the project is at {project}% and this change tests {covered} of its {lines} \
                     lines; it meets {target}%, which the project does not yet"
                ),
            )
        } else {
            (
                Level::Gate,
                format!(
                    "the project is at {project}% and this change tests {covered} of its {lines} \
                     lines; under {target}%, a change must test {target}% of its lines"
                ),
            )
        }
    }
}

impl Coverage {
    /// From the check's `coverage`, if any: a reader (`"lcov"`, `{ lcov = "<glob>" }`), or
    /// a table with `read` or a reader's glob and a `target`. `false` turns off what a piece
    /// measures.
    pub(crate) fn parse(raw: Option<&toml::Value>, lints: &Lints) -> Result<Option<Coverage>> {
        let (read, target) = match raw {
            None | Some(toml::Value::Boolean(false)) => return Ok(None),
            Some(toml::Value::Table(t)) => {
                let mut t = t.clone();
                let target = match t.remove("target") {
                    None => TARGET,
                    Some(toml::Value::Integer(n)) => u8::try_from(n)
                        .ok()
                        .filter(|n| *n <= 100)
                        .with_context(|| format!("coverage target = {n}: a share from 0 to 100"))?,
                    Some(v) => bail!("coverage target = {v}: a share from 0 to 100"),
                };
                let read = match t.remove("read") {
                    Some(read) if t.is_empty() => read,
                    Some(_) => {
                        let keys: Vec<&str> = t.keys().map(String::as_str).collect();
                        bail!(
                            "coverage: {} beside read; it takes read (or a reader's glob, such \
                             as lcov = \"<glob>\") and target",
                            keys.join(", ")
                        )
                    }
                    // A project that sets only the target of a piece's reader replaces it.
                    None if t.is_empty() => bail!(
                        "coverage = {raw}: names no reader; write read = \"lcov\" (or jacoco, \
                         go) beside the target",
                        raw = toml::Value::Table(t)
                    ),
                    None => toml::Value::Table(t),
                };
                (read, target)
            }
            Some(raw) => (raw.clone(), TARGET),
        };
        Ok(Some(Coverage {
            read: Reader::parse(&read)?,
            target,
            levels: lints.only(&[Tool::Coverage]),
            generated: Vec::new(),
        }))
    }

    /// Whether a check generates `file`, so its lines do not count.
    pub(crate) fn leaves_out(&self, file: &str) -> bool {
        self.generated.iter().any(|g| g.is_match(file))
    }

    /// The changed lines no test ran, at the level the project's coverage gives them (or
    /// `[lints.coverage]` does), what was measured, and lines for the check's log about what
    /// the report names but no file of the code is. `code` is the project's code, the only
    /// files that count: not tests, not generated or ignored files. A report nobody can read to
    /// its end gives no findings, since what is missing may be the lines that ran.
    pub(crate) fn findings(
        &self,
        run: &Run<'_>,
        changed: &Changed,
        code: &BTreeSet<String>,
    ) -> Result<Measuring, String> {
        let Seen {
            mut hits,
            unplaced,
            unread,
        } = self.read.hits(run, code)?;
        hits.retain(|file, _| code.contains(file) && !self.leaves_out(file));
        let measured = Measured {
            partial: !unread.is_empty(),
            ..measure(&hits, changed)
        };
        let (level, why) = measured.level(self.target);
        let mut found = if unread.is_empty() {
            findings(&hits, changed)
        } else {
            Vec::new()
        };
        for f in &mut found {
            f.level = level;
            f.why = Some(why.clone());
        }
        let log = unplaced
            .iter()
            .map(|name| {
                format!(
                    "coverage: the {} report names {name}, which is no single file of the \
                     repository's code, so it counts toward nothing",
                    self.read.name()
                )
            })
            .collect();
        Ok(Measuring {
            found: self.levels.apply(&[Tool::Coverage], found),
            measured,
            log,
            unread,
        })
    }
}

/// The endings of files no lcov report is expected to name: data, prose, markup, and the scripts,
/// schemas and build files beside the code.
const NO_CODE: &[&str] = &[
    "md",
    "mdx",
    "rst",
    "adoc",
    "txt",
    "json",
    "jsonc",
    "json5",
    "jsonl",
    "yaml",
    "yml",
    "toml",
    "lock",
    "ini",
    "cfg",
    "conf",
    "properties",
    "env",
    "example",
    "sample",
    "tmpl",
    "template",
    "j2",
    "pem",
    "strings",
    "xcstrings",
    "csv",
    "tsv",
    "xml",
    "plist",
    "pdf",
    "html",
    "htm",
    "css",
    "scss",
    "sass",
    "less",
    "svg",
    "png",
    "jpg",
    "jpeg",
    "gif",
    "webp",
    "ico",
    "icns",
    "bmp",
    "avif",
    "mp3",
    "mp4",
    "webm",
    "ttf",
    "otf",
    "woff",
    "woff2",
    "eot",
    "map",
    "wasm",
    "bin",
    "jar",
    "zip",
    "gz",
    "lockb",
    "snap",
    "golden",
    "patch",
    "diff",
    "nix",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "bat",
    "cmd",
    "sql",
    "proto",
    "graphql",
    "prisma",
    "mod",
    "sum",
    "tf",
    "gradle",
    "podspec",
    "kts",
    "pbxproj",
    "xcconfig",
    "xcscheme",
    "xcworkspacedata",
    "storyboard",
    "xib",
    "entitlements",
    "arb",
    "webmanifest",
    "cmake",
];

/// What a coverage report gave a run.
pub(crate) struct Measuring {
    pub found: Vec<Finding>,
    pub measured: Measured,
    /// Lines for the check's log.
    pub log: Vec<String>,
    /// Why the check fails: what of its reports nobody could read, so `measured` is not all.
    pub unread: Vec<String>,
}

/// The rule every coverage finding has, as `[lints.coverage]` names it.
pub(crate) const RULE: &str = "uncovered";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Lcov,
    Jacoco,
    Go,
}

const FORMATS: [(&str, Format, &str); 3] = [
    ("lcov", Format::Lcov, "$FEARLEZZ_OUT/lcov.info"),
    ("jacoco", Format::Jacoco, "$FEARLEZZ_OUT/jacoco.xml"),
    ("go", Format::Go, "$FEARLEZZ_OUT/cover.out"),
];

/// Where a check's test runner wrote its coverage, and in which format.
#[derive(Clone)]
pub(crate) struct Reader {
    format: Format,
    glob: Glob,
}

/// Only what was written, since this is part of a check's key.
impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Coverage")
            .field(&self.format)
            .field(&self.glob)
            .finish()
    }
}

/// Covered lines per repository path: how often each measured line ran.
type Hits = BTreeMap<String, BTreeMap<u32, u64>>;

/// What a check's reports say.
struct Seen {
    hits: Hits,
    /// The files they name that are no single file of the code.
    unplaced: Vec<String>,
    /// What of them nobody could read.
    unread: Vec<String>,
}

/// How one report was read.
#[derive(Default)]
struct Parsed {
    /// How many files it named.
    named: usize,
    /// It is a report of the format, one that measured nothing included.
    ours: bool,
    /// What of it nobody can read, the first one.
    broken: Option<String>,
}

impl Parsed {
    fn line(&mut self, line: &str) {
        self.broken.get_or_insert_with(|| {
            let start: String = line.chars().take(80).collect();
            format!("has a line nobody can read: `{start}`")
        });
    }
}

impl Reader {
    /// From `coverage = "lcov"` (the report in `$FEARLEZZ_OUT`) or
    /// `coverage = { lcov = "<glob>" }`, and the same for `jacoco` and `go`.
    pub(crate) fn parse(raw: &toml::Value) -> Result<Reader> {
        let one = raw
            .as_table()
            .filter(|t| t.len() == 1)
            .and_then(|t| t.iter().next());
        let (name, glob) = match (raw.as_str(), one) {
            (Some(name), _) => (name, None),
            (_, Some((name, toml::Value::String(glob)))) => (name.as_str(), Some(glob.as_str())),
            _ => ("", None),
        };
        let Some(&(_, format, default)) = FORMATS.iter().find(|(n, ..)| *n == name) else {
            bail!(
                "coverage = {raw}: no such reader; use \"lcov\", \"jacoco\" or \"go\", \
                 {{ lcov = \"<glob>\" }} for a report the runner writes elsewhere, or false"
            );
        };
        Ok(Reader {
            format,
            glob: Glob::parse(glob.unwrap_or(default), &format!("coverage {name}"))?,
        })
    }

    /// Whether a report of its format may name `file`, by its ending.
    pub(crate) fn may_name(&self, file: &str) -> bool {
        // TypeScript's declarations hold no code that runs.
        if [".d.ts", ".d.mts", ".d.cts"]
            .iter()
            .any(|e| file.ends_with(e))
        {
            return false;
        }
        let Some(ending) = Path::new(file).extension().and_then(|e| e.to_str()) else {
            return false;
        };
        match self.format {
            Format::Go => ending == "go",
            Format::Jacoco => matches!(ending, "kt" | "java" | "scala" | "groovy"),
            Format::Lcov => !NO_CODE.contains(&ending.to_ascii_lowercase().as_str()),
        }
    }

    /// The glob its report is found by.
    pub(crate) fn report(&self) -> &str {
        self.glob.written()
    }

    /// As written in `coverage`.
    pub(crate) fn name(&self) -> &'static str {
        FORMATS
            .iter()
            .find(|(_, f, _)| *f == self.format)
            .map_or("", |(n, ..)| n)
    }

    /// How often each measured line ran, or why there is no coverage. A check in a project
    /// folder looks there, so a sibling's report is never read. A glob may match files of
    /// another kind beside the reports, but not only those. JaCoCo's files are looked up among
    /// `code`, the project's code.
    fn hits(&self, run: &Run<'_>, code: &BTreeSet<String>) -> Result<Seen, String> {
        let reports = Source::Glob(&self.glob).read(run, &format!("{} report", self.name()))?;
        let mut hits = Hits::new();
        let mut unplaced = Vec::new();
        let mut unread = Vec::new();
        let (mut named, mut ours) = (0, false);
        for report in &reports {
            let parsed = match self.format {
                Format::Lcov => lcov(&report.text, run, &mut hits),
                Format::Go => go(&report.text, run, &mut hits),
                Format::Jacoco => jacoco(
                    &report.text,
                    &report.path,
                    run.root,
                    code,
                    &mut hits,
                    &mut unplaced,
                ),
            };
            if !parsed.ours {
                continue;
            }
            ours = true;
            named += parsed.named;
            let broken = report.garbled.map(String::from).or(parsed.broken);
            unread.extend(broken.map(|how| {
                let path = run.shown(&report.path);
                format!("the {} report {path} {how}", self.name())
            }));
        }
        if !ours {
            unread.push(format!(
                "no {} report among the files matching {}",
                self.name(),
                self.glob.written()
            ));
        }
        // A report whose every path misses the repository would hide all untested code.
        if unread.is_empty() && named > 0 && hits.is_empty() {
            return Err(format!(
                "the {} report names no file of the repository; the runner names files from \
                 another folder",
                self.name()
            ));
        }
        unplaced.sort();
        unplaced.dedup();
        Ok(Seen {
            hits,
            unplaced,
            unread,
        })
    }
}

/// The repository path of a file a report names; `None` for a file outside the repository
/// (a dependency) or one that is not there.
fn resolve(run: &Run<'_>, file: &str) -> Option<String> {
    match run.place(file) {
        Place::Repo(path) => Some(path),
        Place::Outside(_) | Place::Lost(_) => None,
    }
}

fn mark(hits: &mut Hits, file: String, line: u32, count: u64) {
    let seen = hits.entry(file).or_default().entry(line).or_insert(0);
    *seen = (*seen).max(count);
}

/// lcov's `SF:` and `DA:<line>,<count>` records, each closed by `end_of_record`.
fn lcov(text: &str, run: &Run<'_>, hits: &mut Hits) -> Parsed {
    let mut parsed = Parsed {
        ours: text.trim().is_empty(),
        ..Parsed::default()
    };
    // The record's file as named, and as a repository path when it is one.
    let mut open: Option<(&str, Option<String>)> = None;
    let unclosed = |name: &str| format!("breaks off in {name}, before its `end_of_record`");
    for line in text.lines().map(str::trim_end) {
        if let Some(name) = line.strip_prefix("SF:") {
            parsed.ours = true;
            parsed.named += 1;
            if let Some((before, _)) = open.replace((name, resolve(run, name))) {
                parsed.broken.get_or_insert_with(|| unclosed(before));
            }
        } else if line == "end_of_record" {
            parsed.ours = true;
            open = None;
        } else if line.starts_with("TN:") {
            parsed.ours = true;
        } else if let Some(da) = line.strip_prefix("DA:") {
            let Some((_, file)) = &open else {
                parsed.line(line);
                continue;
            };
            let mut parts = da.split(',');
            let (Some(Ok(n)), Some(Ok(count))) = (
                parts.next().map(str::parse::<u32>),
                parts.next().map(|c| c.trim().parse::<f64>()),
            ) else {
                parsed.line(line);
                continue;
            };
            let Some(f) = file else { continue };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "some tools write counts as floats; a count only says whether it ran"
            )]
            mark(hits, f.clone(), n, count.max(0.0) as u64);
        }
    }
    if let Some((name, _)) = open {
        parsed.broken.get_or_insert_with(|| unclosed(name));
    }
    // Every line but the last word of a record has a colon.
    if let Some(last) = text.lines().last().filter(|_| !text.ends_with('\n'))
        && !last.contains(':')
        && last != "end_of_record"
        && !last.trim().is_empty()
    {
        parsed.line(last);
    }
    parsed
}

/// Go's coverprofile: `<import path>/<file>:<line>.<col>,<line>.<col> <statements> <count>`.
/// Files are named by import path, from the module the nearest `go.mod` names. A line is
/// covered when any block on it ran; blank and comment lines inside a block are not code.
fn go(text: &str, run: &Run<'_>, hits: &mut Hits) -> Parsed {
    let modules: Vec<(String, String)> = run
        .folder
        .into_iter()
        .chain([""])
        .filter_map(|dir| {
            let manifest = run.root.join(dir).join("go.mod");
            let text = std::fs::read_to_string(manifest).ok()?;
            let module = text
                .lines()
                .find_map(|l| l.trim().strip_prefix("module "))?
                .trim()
                .trim_matches('"')
                .to_string();
            Some((module, dir.to_string()))
        })
        .collect();
    let mut parsed = Parsed {
        ours: text.trim().is_empty(),
        ..Parsed::default()
    };
    let mut sources: BTreeMap<String, Vec<bool>> = BTreeMap::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        if line.starts_with("mode:") {
            parsed.ours = true;
            continue;
        }
        let Some((file, start, end, count)) = block(line) else {
            parsed.line(line);
            continue;
        };
        parsed.ours = true;
        parsed.named += 1;
        let local = modules.iter().find_map(|(module, dir)| {
            let rest = file.strip_prefix(module.as_str())?.strip_prefix('/')?;
            Some(if dir.is_empty() {
                rest.to_string()
            } else {
                format!("{dir}/{rest}")
            })
        });
        let Some(path) = resolve(run, local.as_deref().unwrap_or(file)) else {
            continue;
        };
        let code = sources.entry(path.clone()).or_insert_with(|| {
            let text = std::fs::read_to_string(run.root.join(&path)).unwrap_or_default();
            text.lines()
                .map(|l| {
                    let l = l.trim();
                    !l.is_empty() && !l.starts_with("//")
                })
                .collect()
        });
        // A block spans lines that are not code: blank lines and comments.
        for n in start..=end {
            let index = usize::try_from(n).unwrap_or(usize::MAX).saturating_sub(1);
            if code.get(index).copied().unwrap_or(true) {
                mark(hits, path.clone(), n, count);
            }
        }
    }
    parsed
}

/// A coverprofile's line: the file, its block's first and last line and how often it ran.
fn block(line: &str) -> Option<(&str, u32, u32, u64)> {
    let (file, block) = line.rsplit_once(':')?;
    let mut fields = block.split_whitespace();
    let (start, end) = fields.next()?.split_once(',')?;
    let _statements = fields.next()?;
    let count = fields.next()?.parse().ok()?;
    let line_of = |p: &str| p.split('.').next()?.parse::<u32>().ok();
    Some((file, line_of(start)?, line_of(end)?, count))
}

/// JaCoCo XML: `<sourcefile>` by name inside its `<package>`, with a `<line>` per line that
/// counts missed (`mi`) and covered (`ci`) instructions. A package names no source folder, so
/// the file is the changed one whose path ends in `<package>/<name>`; of several, the one in
/// the module the report sits in. A source file that is no single file of `code` goes into
/// `unplaced`.
fn jacoco(
    text: &str,
    report: &Path,
    root: &Path,
    code: &BTreeSet<String>,
    hits: &mut Hits,
    unplaced: &mut Vec<String>,
) -> Parsed {
    let mut by_name: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for path in code {
        let name = path.rsplit('/').next().unwrap_or(path);
        by_name.entry(name).or_default().push(path);
    }
    let mut xml = Xml::new(text, &["report", "package", "sourcefile", "line"]);
    let mut parsed = Parsed::default();
    let mut package = String::new();
    let mut file: Option<String> = None;
    while let Some(event) = xml.next() {
        let tag = match event {
            Event::Start(tag) | Event::Empty(tag) => tag,
            Event::End(tag) if tag.local_name().as_ref() == "sourcefile" => {
                file = None;
                continue;
            }
            _ => continue,
        };
        let attr = |name: &str| crate::counts::attr(&tag, name);
        match tag.local_name().as_ref() {
            "report" => parsed.ours = true,
            "package" => package = attr("name").unwrap_or_default(),
            "sourcefile" => {
                let name = attr("name").unwrap_or_default();
                let suffix = if package.is_empty() {
                    name
                } else {
                    format!("{package}/{name}")
                };
                parsed.named += 1;
                file = source(&suffix, &package, report, root, &by_name);
                if file.is_none() {
                    unplaced.push(suffix);
                }
            }
            "line" => {
                let number = |name: &str| attr(name)?.parse::<u64>().ok();
                let nr = attr("nr").and_then(|nr| nr.parse::<u32>().ok());
                let (Some(nr), Some(mi), Some(ci)) = (nr, number("mi"), number("ci")) else {
                    parsed.broken.get_or_insert_with(|| {
                        "has a <line> without its number or its missed and covered instructions"
                            .into()
                    });
                    continue;
                };
                let Some(f) = &file else { continue };
                if mi + ci > 0 {
                    mark(hits, f.clone(), nr, ci);
                }
            }
            _ => {}
        }
    }
    // Cut before its first element, it is still XML where a report should be.
    let cut = xml.breaks_off();
    parsed.ours |= !xml.seen && cut.is_some();
    parsed.broken = parsed.broken.or(cut);
    parsed
}

/// The file of the project's code a JaCoCo source file is, by its package path, or by its name
/// alone when one such file has it and declares that package (Kotlin may leave the common root
/// package out of its folders).
fn source(
    suffix: &str,
    package: &str,
    report: &Path,
    root: &Path,
    by_name: &BTreeMap<&str, Vec<&str>>,
) -> Option<String> {
    let ending = |end: &str| -> Vec<&str> {
        let name = end.rsplit('/').next().unwrap_or(end);
        by_name
            .get(name)
            .into_iter()
            .flatten()
            .copied()
            .filter(|p| *p == end || p.ends_with(&format!("/{end}")))
            .collect()
    };
    let mut matches = ending(suffix);
    if matches.is_empty() {
        let name = suffix.rsplit('/').next().unwrap_or(suffix);
        let declared = format!("package {}", package.replace('/', "."));
        matches = ending(name);
        matches.retain(|p| {
            std::fs::read_to_string(root.join(p)).is_ok_and(|text| {
                text.lines()
                    .any(|l| l.trim().trim_end_matches(';') == declared)
            })
        });
        if matches.len() > 1 {
            return None;
        }
    }
    if matches.len() <= 1 {
        return matches.first().map(|p| (*p).to_string());
    }
    // The deepest folder holding the report and one of the files is the report's module.
    let module = report.strip_prefix(root).ok().and_then(|rel| {
        rel.ancestors()
            .filter(|dir| !dir.as_os_str().is_empty())
            .find(|dir| matches.iter().any(|p| Path::new(p).starts_with(dir)))
    });
    module
        .and_then(|m| matches.iter().find(|p| Path::new(p).starts_with(m)))
        .or(matches.first())
        .map(|p| (*p).to_string())
}

/// What a report measured of the project and of the change.
fn measure(hits: &Hits, changed: &Changed) -> Measured {
    let mut m = Measured::default();
    for (file, lines) in hits {
        for (&n, &count) in lines {
            let ran = u64::from(count > 0);
            m.lines += 1;
            m.covered += ran;
            if changed.has_line(file, n) {
                m.changed_lines += 1;
                m.changed_covered += ran;
            }
        }
    }
    m
}

/// A finding per run of changed lines no test ran. Lines that are not code (blank, a
/// comment) neither break a run nor join one; a covered or unchanged line ends it.
fn findings(hits: &Hits, changed: &Changed) -> Vec<Finding> {
    let mut found = Vec::new();
    for (file, lines) in hits {
        let mut run: Option<(u32, u32)> = None;
        for (&n, &count) in lines {
            if count == 0 && changed.has_line(file, n) {
                run = Some(run.map_or((n, n), |(a, _)| (a, n)));
            } else if let Some((a, b)) = run.take() {
                found.push(uncovered(file, a, b));
            }
        }
        if let Some((a, b)) = run {
            found.push(uncovered(file, a, b));
        }
    }
    found
}

fn uncovered(file: &str, from: u32, to: u32) -> Finding {
    let message = if to > from {
        format!("changed lines {from} to {to} ran in no test")
    } else {
        "this changed line ran in no test".into()
    };
    Finding {
        end_line: (to > from).then_some(to),
        fix: Some(
            "add a test that reaches this code through what it should do, or delete the code"
                .into(),
        ),
        ..Finding::new(file, from, Level::Gate, RULE, message)
    }
}
