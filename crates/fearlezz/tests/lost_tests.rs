//! Tests that ran on the base commit and no longer run: a proof that passes says which, and
//! never blocks on them. Compared only with a result of exactly the base commit's inputs that
//! is there already, so it costs no run.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;

/// A runner that says what `list.txt` says: `ok <name>` for a test that passed, `skip <name>`.
/// It fails while `.runs/broken` is there, which is no input of it.
const CHECKS: &str = r#"
[check.tests]
run = "cat list.txt; test ! -e .runs/broken"
stage = "working"
tests = { count = '(?m)^ok ', passed = '(?m)^ok (.+)$', skipped = '(?m)^skip (.+)$' }
"#;

const HEAD: &str = "What this proof does not show";

/// What the final stage of a change says that turns the tests `before` into `after`, with the
/// base commit proved first when `proved`.
fn change(before: &str, after: &str, proved: bool) -> (common::Output, serde_json::Value) {
    let repo = Repo::new(
        CHECKS,
        &[(".gitignore", ".runs/\nout/\n"), ("list.txt", before)],
    );
    if proved {
        let out = repo.fz(&["run", "--ci"]);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    }
    repo.branch("change");
    repo.write("list.txt", after);
    repo.commit("refactor: a");
    let bundle = repo.path("out");
    let ci = repo.fz(&["run", "--ci", "--proof", bundle.to_str().unwrap()]);
    assert!(ci.ok, "{}\n{}", ci.stdout, ci.stderr);
    let proof = serde_json::from_slice(&std::fs::read(bundle.join("proof.json")).unwrap()).unwrap();
    let out = repo.fz(&["run", "--stage", "merge", "--reason", "done"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(
        out.last_line(),
        "next: all proof is in: ready to merge",
        "{}",
        out.stdout
    );
    assert_eq!(out.stdout.contains(HEAD), ci.stdout.contains(HEAD));
    (out, proof)
}

#[test]
fn a_test_that_no_longer_runs_is_told_and_passes() {
    let (out, proof) = change(
        "ok adds\nok keeps the order\nok parses\n",
        "ok parses\n",
        true,
    );
    assert!(
        out.stdout.contains(
            "2 tests of `tests` no longer run: they passed on `main`: `adds`, `keeps the order`"
        ),
        "{}",
        out.stdout
    );
    assert_eq!(proof["checks"][0]["gone"]["lost"][0], "adds", "{proof}");
}

#[test]
fn a_test_that_is_skipped_now_is_told_as_skipped() {
    let (out, _) = change("ok adds\nok parses\n", "skip adds\nok parses\n", true);
    assert!(
        out.stdout
            .contains("1 test of `tests` is skipped now: it passed on `main`: `adds`"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("no longer run"), "{}", out.stdout);
    let (both, _) = change(
        "ok adds\nok parses\nok saves\n",
        "skip adds\nok parses\n",
        true,
    );
    assert!(
        both.stdout.contains(
            "1 test of `tests` no longer runs and 1 is skipped now: \
             gone since `main`: `saves`; skipped: `adds`"
        ),
        "{}",
        both.stdout
    );
}

#[test]
fn a_renamed_test_is_no_warning_and_is_written_down() {
    let (out, proof) = change(
        "ok piece::the_typescript_piece_names_its_test_files\nok parses\n",
        "ok piece::the_vitest_piece_names_its_test_files\nok parses\n",
        true,
    );
    assert!(!out.stdout.contains(HEAD), "{}", out.stdout);
    assert!(
        out.stdout
            .contains("tests: `piece::the_typescript_piece_names_its_test_files` counts as renamed to `piece::the_vitest_piece_names_its_test_files`"),
        "{}",
        out.stdout
    );
    let renamed = &proof["checks"][0]["gone"]["renamed"][0];
    assert_eq!(
        renamed["from"], "piece::the_typescript_piece_names_its_test_files",
        "{proof}"
    );
    assert_eq!(
        renamed["to"], "piece::the_vitest_piece_names_its_test_files",
        "{proof}"
    );
}

/// It shares words with the one that is gone, as tests of one feature do, but is another test.
#[test]
fn a_new_test_of_the_same_feature_hides_no_lost_one() {
    let (out, _) = change(
        "ok accepting_a_weakened_proof_needs_admin_rights\nok parses\n",
        "ok a_weakening_fails_the_proof_while_no_admin_accepted_it\nok parses\n",
        true,
    );
    assert!(
        out.stdout.contains("1 test of `tests` no longer runs"),
        "{}",
        out.stdout
    );
}

#[test]
fn one_new_test_stands_for_one_lost_test_only() {
    let (out, _) = change(
        "ok the_page_shows_one_item\nok the_page_shows_two_items\nok parses\n",
        "ok the_page_shows_any_item\nok parses\n",
        true,
    );
    assert!(
        out.stdout.contains("1 test of `tests` no longer runs"),
        "{}",
        out.stdout
    );
    assert_eq!(
        out.stdout.matches("counts as renamed to").count(),
        1,
        "{}",
        out.stdout
    );
}

#[test]
fn nothing_is_told_when_no_test_is_lost() {
    for (why, before, after, proved) in [
        ("only new tests", "ok adds\n", "ok adds\nok parses\n", true),
        (
            "moved to another file",
            "ok shop::adds\n",
            "ok cart::adds\n",
            true,
        ),
        // Such as a doc test, named by its line.
        (
            "a name that changes each run",
            "ok lib.rs (line 12)\nok temp 8f3c2a1b\nok parses\n",
            "ok lib.rs (line 40)\nok temp 01d9e77f\nok parses\n",
            true,
        ),
        (
            "skipped before too",
            "skip adds\nok parses\n",
            "ok parses\n",
            true,
        ),
        (
            "the base commit was never proved",
            "ok adds\nok parses\n",
            "ok parses\n",
            false,
        ),
    ] {
        let (out, _) = change(before, after, proved);
        assert!(!out.stdout.contains(HEAD), "{why}: {}", out.stdout);
    }
}

/// Only a pass says which tests the base commit runs, and only when it always passes.
#[test]
fn a_base_commit_that_failed_is_not_compared() {
    for runs in [&[true][..], &[true, false], &[false, true]] {
        let repo = Repo::new(
            CHECKS,
            &[
                (".gitignore", ".runs/\n"),
                ("list.txt", "ok adds\nok parses\n"),
            ],
        );
        let mark = repo.path(".runs/broken");
        for broken in runs {
            if *broken {
                std::fs::create_dir_all(&mark).unwrap();
            } else if mark.exists() {
                std::fs::remove_dir_all(&mark).unwrap();
            }
            // Both outcomes make it unstable, which fails the run too.
            assert!(!repo.fz(&["run", "--ci"]).ok || runs.len() > 1);
        }
        if mark.exists() {
            std::fs::remove_dir_all(&mark).unwrap();
        }
        repo.branch("change");
        repo.write("list.txt", "ok parses\n");
        repo.commit("refactor: a");
        let out = repo.fz(&["run", "--ci"]);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert!(!out.stdout.contains(HEAD), "{runs:?}: {}", out.stdout);
    }
}

/// Two tests of one name are two tests.
#[test]
fn losing_one_of_two_tests_of_one_name_is_told() {
    let (out, _) = change("ok adds\nok adds\n", "ok adds\n", true);
    assert!(
        out.stdout.contains("1 test of `tests` no longer runs"),
        "{}",
        out.stdout
    );
}

/// The rust piece's own reader of what cargo printed.
fn rust_reader() -> String {
    let piece = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("presets/rust.toml"),
    )
    .unwrap();
    let piece: toml::Value = toml::from_str(&piece).unwrap();
    piece["check"]["tests"]["tests"].to_string()
}

/// `libtest-mimic` pads every name to the longest, so a longer one moves all the others, as does
/// the first test it gives a kind.
#[test]
fn a_new_longest_name_renames_no_other_test() {
    let config = format!(
        "[check.tests]\nrun = \"cat list.txt\"\nstage = \"working\"\ntests = {}\n",
        rust_reader()
    );
    let before = "test adds   ... ok\ntest draws  ... ignored\ntest parses ... ok\n\
                  test result: ok. 2 passed; 0 failed\n";
    let after = "test      adds             ... ok\ntest      draws            ... ignored\n\
                 test      parses           ... ok\ntest [ui] keeps_everything ... ok\n\
                 test result: ok. 3 passed; 0 failed\n";
    let repo = Repo::new(&config, &[("list.txt", before)]);
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    repo.branch("change");
    repo.write("list.txt", after);
    repo.commit("refactor: a");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    for said in ["counts as renamed", "no longer run", "skipped now"] {
        assert!(!out.stdout.contains(said), "{}", out.stdout);
    }
}

/// What cargo prints of a test `#[ignore]` skips, and a JUnit report of a skipped one.
#[test]
fn cargo_and_junit_name_the_tests_they_skip() {
    let cargo = |lib: &str, passed: usize| -> (&'static str, String) {
        (
            "cat list.txt",
            format!("{lib}test result: ok. {passed} passed; 0 failed\n"),
        )
    };
    let junit = |inside: &str| -> (&'static str, String) {
        (
            "cp list.txt \"$FEARLEZZ_OUT/junit.xml\"",
            format!(
                "<testsuite><testcase name=\"adds\">{inside}</testcase>\
                 <testcase name=\"parses\"/></testsuite>"
            ),
        )
    };
    let rust = rust_reader();
    for (reader, (run, before), (_, after)) in [
        (
            rust.as_str(),
            cargo("test adds ... ok\ntest parses ... ok\n", 2),
            cargo(
                "test adds ... ignored, needs a device\ntest parses ... ok\n",
                1,
            ),
        ),
        ("\"junit\"", junit(""), junit("<skipped/>")),
    ] {
        let config = format!(
            "[check.tests]\nrun = {}\nstage = \"working\"\ntests = {reader}\n",
            toml::Value::from(run)
        );
        let repo = Repo::new(&config, &[("list.txt", &before)]);
        let out = repo.fz(&["run", "--ci"]);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        repo.branch("change");
        repo.write("list.txt", &after);
        repo.commit("refactor: a");
        let out = repo.fz(&["run", "--ci"]);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert!(
            out.stdout
                .contains("1 test of `tests` is skipped now: it passed on `main`: `adds`"),
            "{reader}: {}",
            out.stdout
        );
    }
}
