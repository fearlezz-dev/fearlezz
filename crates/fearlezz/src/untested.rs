//! The code a change touches without touching a test: what a fix or a feature leaves unshown
//! when no test came with it. It is only a warning, and one that is wrong teaches people to
//! skip the right ones, so it names a file only where a test would be expected: code with new
//! lines, in a language the tests of a check that reads it are written in.

use std::path::Path;

use anyhow::Result;

use crate::config::{Check, Config};
use crate::proof::Proof;
use crate::state::Worktree;

/// A language tests are written in.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Language {
    /// The extensions of its files.
    files: &'static [&'static str],
    /// What the rest of a line is a comment after.
    comment: &'static str,
    /// What opens and closes text that does not run, over lines: a comment or a docstring.
    blocks: &'static [(&'static str, &'static str)],
}

const fn slashes(files: &'static [&'static str]) -> Language {
    Language {
        files,
        comment: "//",
        blocks: &[("/*", "*/")],
    }
}

/// Every language known here: a file is expected to have a test only when tests of its own
/// language are there.
const LANGUAGES: &[Language] = &[
    slashes(&["rs"]),
    slashes(&[
        "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "svelte", "vue",
    ]),
    slashes(&["go"]),
    slashes(&["kt", "java"]),
    slashes(&["dart"]),
    slashes(&["swift"]),
    slashes(&["c", "h", "cc", "cpp", "hpp"]),
    Language {
        files: &["py"],
        comment: "#",
        blocks: &[("\"\"\"", "\"\"\""), ("'''", "'''")],
    },
    Language {
        files: &["rb"],
        comment: "#",
        blocks: &[("=begin", "=end")],
    },
    Language {
        files: &["lua"],
        comment: "--",
        blocks: &[("--[[", "]]")],
    },
    Language {
        files: &["sh", "bash"],
        comment: "#",
        blocks: &[],
    },
];

/// What opens a Rust test inside a source file.
const RUST_TESTS: &[&str] = &["#[cfg(test)]", "#[test]", "::test]", "::test("];

/// Files that configure a tool, by their whole name.
const CONFIGURES: &[&str] = &[
    "build.rs",
    "Package.swift",
    "setup.py",
    "noxfile.py",
    "gulpfile.js",
    "Gruntfile.js",
];

/// Folders of the data tests read or compare with.
const TEST_DATA: &[&str] = &[
    "fixtures",
    "testdata",
    "resources",
    "snapshots",
    "__snapshots__",
];

/// The folders and the file name of `path`.
fn split(path: &str) -> (impl Iterator<Item = &str>, &str) {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    (folders.split('/'), name)
}

fn extension(path: &str) -> Option<&str> {
    Path::new(path).extension()?.to_str()
}

/// The language of `path`; None for a file that is no code, only configures a tool or only
/// shows how to use the rest.
fn language(path: &str) -> Option<&'static Language> {
    let (mut folders, name) = split(path);
    if CONFIGURES.contains(&name)
        || name.starts_with('.')
        || [".config.", ".d.ts", ".stories."]
            .iter()
            .any(|n| name.contains(n))
        || folders.any(|f| matches!(f, "example" | "examples"))
    {
        return None;
    }
    let extension = extension(name)?;
    LANGUAGES.iter().find(|l| l.files.contains(&extension))
}

/// Whether `path` is a test, or what one compares with, by how those are usually named, for
/// the ones no check names in its `test_files`, such as browser tests that only take pictures.
fn named_as_test(path: &str) -> bool {
    let is_test = |word: &str| {
        matches!(word, "test" | "tests" | "spec" | "specs" | "e2e")
            || ["Test", "Tests", "Spec", "Specs"]
                .iter()
                .any(|t| word.ends_with(t))
    };
    let words = |name| str::split(name, ['.', '_', '-']).filter(|w| !w.is_empty());
    let (mut folders, name) = split(path);
    folders.any(|f| {
        matches!(f, "testdata" | "snapshots" | "__snapshots__")
            || words(f).next_back().is_some_and(is_test)
    }) || extension(name) == Some("snap")
        || words(name).next() == Some("test")
        || words(name).rev().skip(1).any(is_test)
}

impl Language {
    /// The lines of `text` that run, counted from 1. In a Svelte or Vue file those are its
    /// scripts: no unit test sees its styles and markup.
    fn running<'a>(&self, path: &str, text: &'a str) -> Vec<(u32, &'a str)> {
        let page = matches!(extension(path), Some("svelte" | "vue"));
        let mut script = !page;
        let mut closes: Option<&str> = None;
        let mut found = Vec::new();
        for (n, raw) in (1..).zip(text.lines()) {
            let line = raw.trim();
            if let Some(close) = closes {
                if line.contains(close) {
                    closes = None;
                }
                continue;
            }
            if page && (line.starts_with("<script") || line.starts_with("</script")) {
                script = line.starts_with("<script") && !line.contains("</script");
                continue;
            }
            let block = self.blocks.iter().find_map(|(open, close)| {
                let rest = line.strip_prefix(open)?;
                Some((!rest.contains(close)).then_some(*close))
            });
            if let Some(open) = block {
                closes = open;
                continue;
            }
            if script && !line.is_empty() && !line.starts_with(self.comment) {
                found.push((n, raw));
            }
        }
        found
    }
}

/// What the change did to one file of code.
#[derive(Default)]
struct Touched {
    /// It added or changed a line that runs.
    code: bool,
    /// It added or changed a line of the Rust tests inside it.
    test: bool,
    /// It holds Rust tests, touched or not.
    tests_inside: bool,
}

/// The text of `path` in the worktree; none for a file that is gone or is no text.
fn text(wt: &Worktree, path: &str) -> String {
    std::fs::read_to_string(wt.git.root.join(path)).unwrap_or_default()
}

fn holds_rust_tests(line: &str) -> bool {
    RUST_TESTS.iter().any(|t| line.contains(t))
}

fn touched(wt: &Worktree, path: &str, language: &Language) -> Touched {
    let rust = language.files == ["rs"];
    let mut found = Touched::default();
    // The indent of the test item being read: it ends at the first line there that closes it.
    let mut test: Option<usize> = None;
    for (n, line) in language.running(path, &text(wt, path)) {
        let indent = line.len() - line.trim_start().len();
        if rust && test.is_none() && holds_rust_tests(line) {
            test = Some(indent);
            found.tests_inside = true;
        }
        if wt.lines.has_line(path, n) {
            if test.is_some() {
                found.test = true;
            } else {
                found.code = true;
            }
        }
        let attribute = line.trim_start().starts_with('#');
        if test == Some(indent) && !attribute && line.trim_end().ends_with(['}', ';']) {
            test = None;
        }
    }
    found
}

/// Whether a test would be expected for code in `language` at `path`: a check that reads it
/// has tests in its language, in files of their own or, for Rust, inside the source.
fn expected(config: &Config, wt: &Worktree, checks: &[&Check], path: &str, of: &Language) -> bool {
    checks.iter().any(|check| {
        let own = |p: &str| crate::red::runs_in(config, check, p);
        let mut files = wt
            .files
            .iter()
            .filter(|p| own(p) && language(p) == Some(of));
        check.reads(path)
            && own(path)
            && files.any(|p| {
                let data = split(p).0.any(|f| TEST_DATA.contains(&f));
                (check.is_test(p) && !data)
                    || (of.files == ["rs"] && text(wt, p).lines().any(holds_rust_tests))
            })
    })
}

/// The code files the change touches, when it touches no test at all and a test would be
/// expected for them; else none.
fn untested(config: &Config, wt: &Worktree) -> Result<Vec<String>> {
    let checks: Vec<&Check> = config
        .checks
        .iter()
        .filter(|c| !c.test_files.patterns().is_empty())
        .collect();
    if wt
        .changed
        .iter()
        .any(|p| named_as_test(p) || checks.iter().any(|c| c.is_test(p)))
    {
        return Ok(Vec::new());
    }
    let same = wt.git.same_content(&wt.base)?;
    let mut found = Vec::new();
    for path in wt.changed.iter().filter(|p| !same.contains(*p)) {
        let Some(language) = language(path) else {
            continue;
        };
        let touched = touched(wt, path, language);
        if touched.test {
            return Ok(Vec::new());
        }
        let generated = config.checks.iter().any(|c| c.generated(path));
        if touched.code && !generated && expected(config, wt, &checks, path, language) {
            found.push(path.clone());
        }
    }
    Ok(found)
}

/// Notes in `proof` what the change claims and the code it leaves without a test, when it is a
/// fix or a feature and touches no test. Only for a run that leaves no check out.
pub(crate) fn note(config: &Config, wt: &Worktree, proof: &mut Proof) -> Result<()> {
    let untested = untested(config, wt)?;
    if untested.is_empty() {
        return Ok(());
    }
    proof.claim = crate::red::is_fix_change(&wt.git, &wt.base)?.claim;
    if proof.claim.is_some() {
        proof.untested = untested;
    }
    Ok(())
}
