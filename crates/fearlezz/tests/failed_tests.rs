//! Failed and flaky tests: a test check names each test that failed, from its JUnit reports or
//! a `failed` pattern beside its `count`, in the CLI, the job summary and the proof bundle. A
//! runner that reruns a failed test says so in its report (`<flakyFailure>`, `<flakyError>`); a
//! test that passed only on a rerun fails the check like a failure, unless the check's `flaky_tests`
//! list names it, which shows it apart and weakens the floor.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use std::fmt::Write as _;

use common::Repo;
use serde_json::Value;

/// A runner that prints what `cargo test --quiet` prints, failing each test named in
/// `src/failing.txt` with a panic that names it, and as many lines of other output after them
/// as `src/noise.txt` has.
const CARGO: &str = r#"
[check.tests]
run = '''
n=0
while read -r name; do
  [ -n "$name" ] || continue
  printf -- '---- %s stdout ----\n\nthread %s panicked: it broke\n\n' "$name" "$name"
  n=$((n + 1))
done < src/failing.txt
test -e src/noise.txt && cat src/noise.txt
echo 'failures:'
sed 's/^/    /' src/failing.txt
echo "test result: ok. 3 passed; $n failed; 0 ignored; 0 measured; 0 filtered out"
test "$n" = 0
'''
stage = "working"
inputs = ["src/**"]
tests = { count = 'test result: \w+\. (\d+) passed; (\d+) failed', failed = '(?m)^---- (\S+) stdout ----' }
"#;

/// A runner that writes a JUnit report: one test case per line of `src/cases.txt`, as
/// `<name> <how>` where how is `pass`, `fail`, `flaky` (failed, then passed on a rerun) or
/// `rerun` (failed, and failed again on a rerun). It exits 0 whatever the cases say, as a
/// runner whose retries passed does.
const JUNIT: &str = r#"
[check.tests]
run = '''
{
  echo '<testsuites><testsuite name="all">'
  while read -r name how; do
    case "$how" in
      pass) echo "<testcase name=\"$name\"/>" ;;
      fail) echo "<testcase name=\"$name\"><failure message=\"no\"/></testcase>" ;;
      flaky) echo "<testcase name=\"$name\"><flakyFailure message=\"timeout\"/></testcase>" ;;
      rerun) echo "<testcase name=\"$name\"><failure/><rerunFailure/></testcase>" ;;
    esac
  done < src/cases.txt
  echo '</testsuite></testsuites>'
} > "$FEARLEZZ_OUT/junit.xml"
'''
stage = "working"
inputs = ["src/**"]
tests = "junit"
"#;

fn repo(config: &str, files: &[(&str, &str)]) -> Repo {
    let mut all = vec![(".gitignore", ".runs/\n")];
    all.extend_from_slice(files);
    let repo = Repo::new(config, &all);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo
}

/// `fearlezz run --ci --proof` with the job summary, and what it printed, the summary and the
/// tests check's entry in `proof.json`.
fn prove(repo: &Repo) -> (common::Output, String, Value) {
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    let dir = repo.path(".runs/proof");
    let summary = repo.path(".runs/summary.md");
    let out = repo.fz_env(
        &["run", "--ci", "--proof", dir.to_str().unwrap()],
        &[("GITHUB_STEP_SUMMARY", summary.to_str().unwrap())],
    );
    let text = std::fs::read_to_string(dir.join("proof.json"))
        .unwrap_or_else(|_| panic!("no proof.json\n{}\n{}", out.stdout, out.stderr));
    let proof: Value = serde_json::from_str(&text).unwrap();
    let check = proof["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "tests")
        .unwrap_or_else(|| panic!("no tests check\n{text}"))
        .clone();
    let summary = std::fs::read_to_string(&summary).unwrap_or_default();
    (out, summary, check)
}

/// The cases of a check's proof entry, as (name, failed, flaky).
fn cases(check: &Value) -> Vec<(String, bool, bool)> {
    check["cases"]
        .as_array()
        .map(|cases| {
            cases
                .iter()
                .map(|c| {
                    (
                        c["name"].as_str().unwrap().to_string(),
                        c["failed"].as_bool().unwrap(),
                        c["flaky"].as_bool().unwrap_or(false),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn the_cli_names_the_tests_a_failed_pattern_finds() {
    let repo = repo(
        CARGO,
        &[("src/failing.txt", "tests::two\ncore::sub::inner\n")],
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    let lines = out.lines();
    assert!(lines.contains(&"  failed: tests::two"), "{}", out.stdout);
    assert!(
        lines.contains(&"  failed: core::sub::inner"),
        "{}",
        out.stdout
    );
}

/// Lines enough to push a panic out of the last lines of a check's output.
fn noise() -> String {
    (0..60).fold(String::new(), |mut all, i| {
        writeln!(all, "other output {i}").unwrap();
        all
    })
}

#[test]
fn the_cli_shows_what_a_failed_test_printed() {
    let noise = noise();
    let repo = repo(
        CARGO,
        &[
            ("src/failing.txt", "tests::two\n"),
            ("src/noise.txt", &noise),
        ],
    );
    for args in [&["run", "tests"][..], &["run", "--ci"]] {
        let out = repo.fz(args);
        assert!(!out.ok, "{}", out.stdout);
        let lines = out.lines();
        let named = lines
            .iter()
            .position(|l| *l == "  failed: tests::two")
            .unwrap_or_else(|| panic!("{}", out.stdout));
        assert!(
            lines[named..].contains(&"    thread tests::two panicked: it broke"),
            "{}",
            out.stdout
        );
    }
}

#[test]
fn ci_keeps_what_a_failed_test_printed_in_the_proof_and_the_summary() {
    let noise = noise();
    let repo = repo(
        CARGO,
        &[
            ("src/failing.txt", "tests::two\ncore::three\n"),
            ("src/noise.txt", &noise),
        ],
    );
    let (_, summary, check) = prove(&repo);
    assert!(
        summary.contains("thread tests::two panicked: it broke"),
        "{summary}"
    );
    let output = |name: &str| {
        check["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .and_then(|c| c["output"].as_str())
            .unwrap_or_else(|| panic!("no output for {name}\n{check}"))
            .to_string()
    };
    assert_eq!(
        output("tests::two"),
        "---- tests::two stdout ----\n\nthread tests::two panicked: it broke"
    );
    let last = output("core::three");
    assert!(
        last.starts_with("---- core::three stdout ----\n\nthread core::three panicked"),
        "{last}"
    );
}

/// A runner that prints what `go test -v` prints: each test's own lines before its result
/// line, failing each test named in `src/failing.txt`, after a passing one.
const GO: &str = r#"
[check.tests]
run = '''
printf '=== RUN   TestFirst\n--- PASS: TestFirst (0.00s)\n'
while read -r name; do
  printf '=== RUN   %s\n    a_test.go:5: %s broke\n--- FAIL: %s (0.00s)\n' "$name" "$name" "$name"
done < src/failing.txt
printf '=== RUN   TestLast\n--- PASS: TestLast (0.00s)\nFAIL\n'
exit 1
'''
stage = "working"
inputs = ["src/**"]
tests = { count = '(?m)^\s*--- (?:PASS|FAIL):', failed = '(?m)^\s*--- FAIL: (\S+)' }
"#;

/// What the tests check's proof entry keeps of the failed test `name`'s output.
fn output_of(check: &Value, name: &str) -> String {
    check["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .and_then(|c| c["output"].as_str())
        .unwrap_or_else(|| panic!("no output for {name}\n{check}"))
        .to_string()
}

#[test]
fn a_runner_that_prints_a_tests_lines_before_its_result_keeps_those() {
    let repo = repo(GO, &[("src/failing.txt", "TestA\nTestB\n")]);
    let (_, _, check) = prove(&repo);
    assert_eq!(
        output_of(&check, "TestA"),
        "=== RUN   TestA\n    a_test.go:5: TestA broke\n--- FAIL: TestA (0.00s)"
    );
    assert_eq!(
        output_of(&check, "TestB"),
        "=== RUN   TestB\n    a_test.go:5: TestB broke\n--- FAIL: TestB (0.00s)"
    );
}

#[test]
fn long_output_is_cut_short_and_says_how_much_more() {
    let long = "x".repeat(5000);
    let many = (0..60).fold(String::new(), |mut all, i| {
        write!(all, "said {i}\\n").unwrap();
        all
    });
    let repo = repo(
        &CARGO.replace(
            "thread %s panicked: it broke\\n\\n",
            &format!("thread %s panicked: {long}\\n{many}\\n"),
        ),
        &[("src/failing.txt", "tests::two\n")],
    );
    let (_, _, check) = prove(&repo);
    let output = output_of(&check, "tests::two");
    assert!(output.len() < 4000, "{} bytes", output.len());
    assert!(output.ends_with(" more lines)"), "{output}");
}

#[test]
fn a_test_named_twice_is_named_once() {
    let repo = repo(
        &CARGO.replace(
            "(?m)^---- (\\S+) stdout ----",
            "(?m)^(?:---- |    )(\\S+)(?: stdout ----)?$",
        ),
        &[("src/failing.txt", "tests::two\n")],
    );
    let out = repo.fz(&["run", "tests"]);
    let named = out
        .lines()
        .iter()
        .filter(|l| l.contains("failed: tests::two"))
        .count();
    assert_eq!(named, 1, "{}", out.stdout);
}

#[test]
fn many_failures_are_cut_short_with_how_many_more() {
    let names = (0..15)
        .map(|i| format!("t{i}\n"))
        .collect::<Vec<_>>()
        .concat();
    let repo = repo(CARGO, &[("src/failing.txt", &names)]);
    let out = repo.fz(&["run", "tests"]);
    let named = out
        .lines()
        .iter()
        .filter(|l| l.starts_with("  failed: "))
        .count();
    assert_eq!(named, 10, "{}", out.stdout);
    assert!(out.stdout.contains("  and 5 more failed"), "{}", out.stdout);
}

#[test]
fn ci_names_the_failed_tests_in_the_summary_and_the_proof() {
    let repo = repo(CARGO, &[("src/failing.txt", "tests::two\n")]);
    let (out, summary, check) = prove(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(summary.contains("`tests::two` failed"), "{summary}");
    assert_eq!(cases(&check), [("tests::two".to_string(), true, false)]);
}

#[test]
fn a_failed_junit_case_is_named_and_fails_the_check_though_the_runner_exits_0() {
    let repo = repo(JUNIT, &[("src/cases.txt", "adds pass\nlogs_in fail\n")]);
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.lines().contains(&"  failed: logs_in"), "{}", out.stdout);
    assert!(!out.stdout.contains("failed: adds"), "{}", out.stdout);
}

#[test]
fn a_test_that_fails_its_rerun_too_is_a_failure_not_flaky() {
    let repo = repo(JUNIT, &[("src/cases.txt", "adds pass\nlogs_in rerun\n")]);
    let (out, _, check) = prove(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.lines().contains(&"  failed: logs_in"), "{}", out.stdout);
    assert!(
        cases(&check).contains(&("logs_in".to_string(), true, false)),
        "{check}"
    );
}

#[test]
fn a_test_that_passes_only_on_a_rerun_fails_the_check_and_says_how_to_list_it() {
    let repo = repo(JUNIT, &[("src/cases.txt", "adds pass\nlogs_in flaky\n")]);
    let (out, summary, check) = prove(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.lines()
            .contains(&"  flaky: logs_in (failed, then passed on a rerun)"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("flaky_tests = [\"logs_in\"]"),
        "{}",
        out.stdout
    );
    assert!(
        summary.contains("`logs_in` passed only on a rerun"),
        "{summary}"
    );
    assert!(
        cases(&check).contains(&("logs_in".to_string(), true, true)),
        "{check}"
    );
}

#[test]
fn a_flaky_test_the_check_lists_passes_and_shows_apart() {
    let config = JUNIT.replace(
        "tests = \"junit\"",
        "tests = \"junit\"\nflaky_tests = [\"logs_*\"]",
    );
    let repo = repo(&config, &[("src/cases.txt", "adds pass\nlogs_in flaky\n")]);
    let (out, summary, check) = prove(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.lines()
            .contains(&"  flaky: logs_in (failed, then passed on a rerun; listed in flaky_tests)"),
        "{}",
        out.stdout
    );
    assert!(
        summary.contains("`logs_in` passed only on a rerun"),
        "{summary}"
    );
    assert!(
        cases(&check).contains(&("logs_in".to_string(), false, true)),
        "{check}"
    );
}

#[test]
fn listing_a_flaky_test_weakens_the_floor() {
    let repo = repo(JUNIT, &[("src/cases.txt", "adds pass\nlogs_in flaky\n")]);
    repo.write(
        "fearlezz.toml",
        &std::fs::read_to_string(repo.path("fearlezz.toml"))
            .unwrap()
            .replace(
                "tests = \"junit\"",
                "tests = \"junit\"\nflaky_tests = [\"logs_in\"]",
            ),
    );
    repo.commit("list the flaky test");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it calls more tests flaky (+logs_in)"),
        "{}",
        out.stdout
    );
}

#[test]
fn removing_a_test_from_flaky_judges_it_again() {
    let config = JUNIT.replace(
        "tests = \"junit\"",
        "tests = \"junit\"\nflaky_tests = [\"logs_in\"]",
    );
    let repo = repo(&config, &[("src/cases.txt", "logs_in flaky\n")]);
    assert!(repo.fz(&["run", "tests"]).ok);
    repo.write(
        "fearlezz.toml",
        &std::fs::read_to_string(repo.path("fearlezz.toml"))
            .unwrap()
            .replace("flaky_tests = [\"logs_in\"]\n", ""),
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(
        !out.ok,
        "a pass judged with the old list was reused\n{}",
        out.stdout
    );
}

#[test]
fn the_rust_piece_names_the_tests_cargo_says_failed() {
    let repo = repo(
        r#"use = ["rust"]

[check.tests]
run = "cat cargo.txt; exit 101"
"#,
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
            ),
            (
                "cargo.txt",
                "running 2 tests\ntests::two --- FAILED\n.\nfailures:\n\n---- tests::two stdout ----\n\n\
             thread 'tests::two' (1805252) panicked at src/lib.rs:3:47:\nassertion failed\n\n\n\
             failures:\n    tests::two\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; \
             0 measured; 0 filtered out; finished in 0.00s\n\nrunning 1 test\nfailures:\n\n\
             ---- src/lib.rs - a (line 3) stdout ----\nboom\n\n",
            ),
        ],
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    let named = out
        .lines()
        .iter()
        .filter(|l| l.starts_with("  failed: "))
        .count();
    assert_eq!(named, 2, "{}", out.stdout);
    assert!(
        out.lines().contains(&"  failed: src/lib.rs - a (line 3)"),
        "{}",
        out.stdout
    );
    assert!(
        out.lines().contains(&"  failed: tests::two"),
        "{}",
        out.stdout
    );
}

/// The rust piece on a project whose test command prints `printed` and exits with `exit`.
fn rust_piece(printed: &str, exit: i32) -> Repo {
    repo(
        &format!("use = [\"rust\"]\n\n[check.tests]\nrun = \"cat cargo.txt; exit {exit}\"\n"),
        &[
            (
                "Cargo.toml",
                "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
            ),
            ("cargo.txt", printed),
        ],
    )
}

/// What the proof host's own tests printed when two of them failed. Their runner is
/// `libtest-mimic`: it pads each name to the longest, captures nothing a test prints, and heads
/// a failure without cargo's `stdout`.
const MIMIC: &str = "
running 4 tests
test a_private_work_sends_a_stranger_to_sign_in                  ... ok
test long_line_pictures                                          ... ignored
test releases_are_the_published_ones_newest_first                ... FAILED

thread '<unnamed>' (3625369) panicked at host-tests/tests/host/releases.rs:126:9:
test releases_github_does_not_give_are_never_called_none         ... FAILED

failures:

---- releases_are_the_published_ones_newest_first ----
assertion `left == right` failed: {\"error\":\"not found\"}
  left: 404
 right: 200

---- releases_github_does_not_give_are_never_called_none ----
Down: 404 {\"error\":\"not found\"}


failures:
    releases_are_the_published_ones_newest_first
    releases_github_does_not_give_are_never_called_none

test result: FAILED. 1 passed; 2 failed; 1 ignored; 0 measured; 0 filtered out; finished in 575.82s

";

#[test]
fn the_rust_piece_names_the_tests_libtest_mimic_says_failed() {
    let repo = rust_piece(MIMIC, 101);
    let (out, _, check) = prove(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert_eq!(
        cases(&check),
        [
            (
                "releases_are_the_published_ones_newest_first".to_string(),
                true,
                false
            ),
            (
                "releases_github_does_not_give_are_never_called_none".to_string(),
                true,
                false
            ),
            // Without the spaces that line it up with the others.
            (
                "a_private_work_sends_a_stranger_to_sign_in".to_string(),
                false,
                false
            ),
        ],
        "{check}"
    );
    assert_eq!(
        output_of(&check, "releases_are_the_published_ones_newest_first"),
        "---- releases_are_the_published_ones_newest_first ----\n\
         assertion `left == right` failed: {\"error\":\"not found\"}\n  left: 404\n right: 200"
    );
}

#[test]
fn a_heading_a_passing_test_prints_is_no_failed_test() {
    let repo = rust_piece(
        "\nrunning 1 test\ntest sends_a_request ... ---- request ----\n\
         ---- request ----\nGET /\nok\n\n\
         test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n",
        0,
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}", out.stdout);
}

#[test]
fn a_heading_a_failed_test_prints_is_no_failed_test_of_its_own() {
    let mimic = MIMIC.replace("Down: 404", "---- the answer ----\nDown: 404");
    let cargo = "running 1 test\ntest tests::two ... FAILED\n\nfailures:\n\n\
                 ---- tests::two stdout ----\n---- the answer ----\nDown: 404\n\n\n\
                 failures:\n    tests::two\n\ntest result: FAILED. 0 passed; 1 failed\n";
    for (printed, last, failed) in [
        (
            mimic.as_str(),
            "releases_github_does_not_give_are_never_called_none",
            2,
        ),
        (cargo, "tests::two", 1),
    ] {
        let (_, _, check) = prove(&rust_piece(printed, 101));
        let named = cases(&check);
        assert_eq!(named.iter().filter(|c| c.1).count(), failed, "{named:?}");
        let output = output_of(&check, last);
        assert!(
            output.contains("---- the answer ----\nDown: 404"),
            "{output}"
        );
    }
}

#[test]
fn a_heading_said_again_on_an_indented_line_is_no_failed_test() {
    let repo = rust_piece(
        "\nrunning 1 test\n---- request ----\n    request\ntest sends_a_request ... ok\n\n\
         test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n",
        0,
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}", out.stdout);
}

/// A test may print its own name as a heading, before the runner does, in its message or after.
#[test]
fn a_failed_test_that_prints_its_own_name_keeps_why_it_failed() {
    let list = "\n\nfailures:\n    two\n\ntest result: FAILED. 0 passed; 1 failed\n";
    let mimic = format!(
        "running 1 test\n---- two ----\nconnecting\ntest two ... FAILED\n\nfailures:\n\n\
         ---- two ----\nthe reason\n---- two ----\nmore\n{list}---- two ----\nstopped\n"
    );
    let cargo = format!(
        "running 1 test\ntest two ... FAILED\n\nfailures:\n\n\
         ---- two stdout ----\n---- two ----\nthe reason\n{list}"
    );
    for (printed, heading) in [
        (mimic, "---- two ----\n"),
        (cargo, "---- two stdout ----\n---- two ----\n"),
    ] {
        let (_, _, check) = prove(&rust_piece(&printed, 101));
        assert_eq!(cases(&check), [("two".to_string(), true, false)]);
        let output = output_of(&check, "two");
        assert!(
            output.starts_with(&format!("{heading}the reason")),
            "{output}"
        );
    }
}

/// Cargo runs every test program into one log, so an earlier one may have failed already, and a
/// message may quote what another runner printed.
#[test]
fn each_failed_program_keeps_why_its_own_test_failed() {
    let list = |name: &str| {
        format!("\n\nfailures:\n    {name}\n\ntest result: FAILED. 0 passed; 1 failed\n\n")
    };
    let cargo = format!(
        "running 1 test\ntest one ... FAILED\n\nfailures:\n\n---- one stdout ----\nboom\n{}",
        list("one")
    );
    let mimic = |message: &str| {
        format!(
            "running 1 test\n---- two ----\nconnecting\ntest two ... FAILED\n\nfailures:\n\n\
             ---- two ----\n{message}\n{}",
            list("two")
        )
    };
    for (printed, named, reason) in [
        (
            format!("{cargo}{}", mimic("the reason")),
            &["one", "two"][..],
            "the reason",
        ),
        (
            mimic("the reason\nfailures:\n\nquoted"),
            &["two"][..],
            "the reason",
        ),
        (
            mimic("the reason\nfailures:\n    two\n"),
            &["two"][..],
            "the reason",
        ),
        (
            format!("{}{}", mimic("the reason"), mimic("another")),
            &["two"][..],
            "the reason",
        ),
    ] {
        let (_, _, check) = prove(&rust_piece(&printed, 101));
        let failed: Vec<String> = cases(&check).into_iter().map(|c| c.0).collect();
        assert_eq!(failed, named, "{printed}");
        let output = output_of(&check, "two");
        assert!(
            output.starts_with(&format!("---- two ----\n{reason}")),
            "{output}"
        );
    }
}

/// Two test programs may each have a test of the same name: cargo's heading for one never takes the
/// place of the other runner's.
#[test]
fn programs_whose_failed_tests_share_a_name_keep_what_each_test_printed() {
    let cargo = "running 1 test\ntest two ... FAILED\n\nfailures:\n\n\
                 ---- two stdout ----\n---- two ----\ncargo's reason\n\n\n\
                 failures:\n    two\n\ntest result: FAILED. 0 passed; 1 failed\n\n";
    let mimic = "running 2 tests\ntest one ... FAILED\ntest two ... FAILED\n\nfailures:\n\n\
                 ---- one ----\none's reason\n\n---- two ----\nmimic's reason\n\n\n\
                 failures:\n    one\n    two\n\ntest result: FAILED. 0 passed; 2 failed\n\n";
    // What a test's own child printed is not captured, so it comes before cargo's heading.
    let loud = cargo.replace("test two ...", "---- two ----\nconnecting\ntest two ...");
    let only_one = mimic
        .replace("---- two ----\nmimic's reason\n\n", "")
        .replace("    two\n", "");
    for (printed, two) in [
        (
            format!("{cargo}{mimic}"),
            "---- two stdout ----\n---- two ----\ncargo's reason",
        ),
        (format!("{mimic}{cargo}"), "---- two ----\nmimic's reason"),
        (
            format!("{only_one}{loud}"),
            "---- two stdout ----\n---- two ----\ncargo's reason",
        ),
    ] {
        let (_, _, check) = prove(&rust_piece(&printed, 101));
        let mut failed: Vec<String> = cases(&check).into_iter().map(|c| c.0).collect();
        failed.sort();
        assert_eq!(failed, ["one", "two"], "{printed}");
        let output = output_of(&check, "one");
        assert!(
            output.starts_with("---- one ----\none's reason"),
            "{output}"
        );
        assert!(!output.contains("mimic's reason"), "{output}");
        let output = output_of(&check, "two");
        assert!(output.starts_with(two), "{output}");
    }
}

#[test]
fn a_match_that_names_no_test_ends_what_the_one_before_it_printed() {
    let repo = repo(
        r#"
[check.tests]
run = "cat src/said.txt; exit 1"
stage = "working"
tests = { count = '(\d+) failed', failed = '(?m)^(?:FAIL (.+)|=====)$' }
"#,
        &[(
            "src/said.txt",
            "FAIL adds\nthe reason\n=====\nother output\n1 failed\n",
        )],
    );
    let (_, _, check) = prove(&repo);
    assert_eq!(output_of(&check, "adds"), "FAIL adds\nthe reason");
}

#[test]
fn the_go_piece_names_the_tests_and_subtests_go_says_failed() {
    let repo = repo(
        r#"use = ["go"]

[check.go-test]
run = "cat go.txt; exit 1"
"#,
        &[(
            "go.txt",
            "=== RUN   TestOk\n--- PASS: TestOk (0.00s)\n=== RUN   TestBad\n=== RUN   TestBad/sub_one\n\
             \x20   a_test.go:4: x\n--- FAIL: TestBad (0.00s)\n    --- FAIL: TestBad/sub_one (0.00s)\n\
             \x20   --- PASS: TestBad/fine (0.00s)\nFAIL\nFAIL\tgt\t0.407s\nFAIL\n",
        )],
    );
    let out = repo.fz(&["run", "go-test"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.lines().contains(&"  failed: TestBad"), "{}", out.stdout);
    assert!(
        out.lines().contains(&"  failed: TestBad/sub_one"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("failed: TestOk"), "{}", out.stdout);
}

#[test]
fn a_failed_pattern_without_a_count_is_an_error() {
    let repo = repo(
        &CARGO.replace(
            "tests = { count = 'test result: \\w+\\. (\\d+) passed; (\\d+) failed', ",
            "tests = { ",
        ),
        &[("src/failing.txt", "")],
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stderr.contains("no such reader"), "{}", out.stderr);
}
