//! The code a change touches without touching a test: what a fix or a feature leaves unshown
//! when no test came with it. It is only a warning, and one that is wrong teaches people to
//! skip the right ones, so it names a file only where a test would be expected: code with new
//! lines, in a language the tests of a check that reads it are written in.

use std::collections::BTreeSet;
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
    /// What a line that is only a comment starts with.
    comments: &'static [&'static str],
}

const SLASHES: &[&str] = &["//", "/*", "* ", "*/"];

/// Every language known here: a file is expected to have a test only when tests of its own
/// language are there.
const LANGUAGES: &[Language] = &[
    Language {
        files: &["rs"],
        comments: SLASHES,
    },
    Language {
        files: &[
            "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "svelte", "vue",
        ],
        comments: SLASHES,
    },
    Language {
        files: &["go"],
        comments: SLASHES,
    },
    Language {
        files: &["py"],
        comments: &["#"],
    },
    Language {
        files: &["kt", "java"],
        comments: SLASHES,
    },
    Language {
        files: &["dart"],
        comments: SLASHES,
    },
    Language {
        files: &["swift"],
        comments: SLASHES,
    },
    Language {
        files: &["c", "h", "cc", "cpp", "hpp"],
        comments: SLASHES,
    },
    Language {
        files: &["rb"],
        comments: &["#"],
    },
    Language {
        files: &["lua"],
        comments: &["--"],
    },
    Language {
        files: &["sh", "bash"],
        comments: &["#"],
    },
];

/// What opens a Rust test inside a source file; the lines after it are test code.
const RUST_TESTS: &[&str] = &["#[cfg(test)]", "#[test]", "::test]", "::test("];

/// The language of `path`; None for a file that is no code, or that only configures a tool.
fn language(path: &str) -> Option<&'static Language> {
    let name = Path::new(path).file_name()?.to_str()?;
    if name == "build.rs" || name.contains(".config.") || name.ends_with(".d.ts") {
        return None;
    }
    let extension = Path::new(name).extension()?.to_str()?;
    LANGUAGES.iter().find(|l| l.files.contains(&extension))
}

impl Language {
    /// Whether `line` says nothing to run: blank, or only a comment.
    fn silent(&self, line: &str) -> bool {
        let line = line.trim();
        line.is_empty() || line == "*" || self.comments.iter().any(|c| line.starts_with(c))
    }
}

/// Whether `path` is a test by how tests are usually named, for the ones no check names in its
/// `test_files`, such as browser tests that only take pictures.
fn named_as_test(path: &str) -> bool {
    let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = name.split('.').next().unwrap_or(name);
    folders.split('/').any(|f| {
        f == "e2e"
            || f == "__tests__"
            || ["test", "tests", "spec", "specs"].contains(&f.rsplit('_').next().unwrap_or(f))
    }) || name.contains(".test.")
        || name.contains(".spec.")
        || stem.starts_with("test_")
        || stem.ends_with("_test")
}

/// What the change did to one file of code.
struct Touched {
    /// It added or changed a line that runs.
    code: bool,
    /// It added or changed a line of the Rust tests inside it.
    test: bool,
    /// It holds Rust tests, touched or not.
    tests_inside: bool,
}

fn touched(wt: &Worktree, path: &str, language: &Language) -> Touched {
    // A file that is gone or is no text has no line a test could run.
    let text = std::fs::read_to_string(wt.git.root.join(path)).unwrap_or_default();
    let rust = language.files == ["rs"];
    let mut found = Touched {
        code: false,
        test: false,
        tests_inside: rust && matches!(Path::new(path).file_stem(), Some(s) if s == "tests"),
    };
    for (line, n) in text.lines().zip(1..) {
        found.tests_inside |= rust && RUST_TESTS.iter().any(|t| line.contains(t));
        if wt.lines.has_line(path, n) && !language.silent(line) {
            if found.tests_inside {
                found.test = true;
            } else {
                found.code = true;
            }
        }
    }
    found
}

/// The code files the change touches, when it touches no test at all and a test would be
/// expected for them; else none.
fn untested(config: &Config, wt: &Worktree) -> Vec<String> {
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
        return Vec::new();
    }
    let tests: Vec<(&Check, BTreeSet<&Language>)> = checks
        .into_iter()
        .map(|c| {
            let of = wt.files.iter().filter(|p| c.is_test(p));
            (c, of.filter_map(|p| language(p)).collect())
        })
        .collect();
    let mut found = Vec::new();
    for path in &wt.changed {
        let Some(language) = language(path) else {
            continue;
        };
        let touched = touched(wt, path, language);
        if touched.test {
            return Vec::new();
        }
        let expected = tests.iter().any(|(check, languages)| {
            (touched.tests_inside || languages.contains(language))
                && check.reads(path)
                && crate::red::runs_in(config, check, path)
        });
        let generated = config.checks.iter().any(|c| c.generated(path));
        if touched.code && expected && !generated {
            found.push(path.clone());
        }
    }
    found
}

/// Notes in `proof` what the change claims and the code it leaves without a test, when it is a
/// fix or a feature and touches no test. Only for a run that leaves no check out.
pub(crate) fn note(config: &Config, wt: &Worktree, proof: &mut Proof) -> Result<()> {
    let untested = untested(config, wt);
    if untested.is_empty() {
        return Ok(());
    }
    proof.claim = crate::red::is_fix_change(&wt.git, &wt.base)?.claim;
    if proof.claim.is_some() {
        proof.untested = untested;
    }
    Ok(())
}
