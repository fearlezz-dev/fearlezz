//! Test counts: a check with a `tests` reader says how many tests it ran, from JUnit reports or
//! a pattern in its output, and a run of zero tests fails, so a test command that proves nothing
//! cannot pass.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;

/// A test runner that prints what `cargo test` prints, for the test files in `src/`: one
/// `test result` line per file, with as many passed tests as the file has lines.
const CARGO: &str = r#"
[check.tests]
run = '''
for f in src/*.txt; do
  n=$(wc -l < "$f" | tr -d ' ')
  echo "test result: ok. $n passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"
done
'''
stage = "working"
inputs = ["src/**"]
tests = { count = 'test result: \w+\. (\d+) passed; (\d+) failed' }
"#;

/// A test runner that writes a JUnit report: one test case per line of `src/a.txt`, skipped
/// when the line says skip. No report while `src/no-report` exists.
const JUNIT: &str = r#"
[check.tests]
run = '''
test -e src/no-report && exit 0
{
  echo '<testsuites><testsuite name="all">'
  while read -r line; do
    case "$line" in
      skip*) echo "<testcase name=\"$line\"><skipped/></testcase>" ;;
      *) echo "<testcase name=\"$line\"/>" ;;
    esac
  done < src/a.txt
  echo '</testsuite></testsuites>'
} > "$FEARLEZZ_OUT/junit.xml"
'''
stage = "working"
inputs = ["src/**"]
tests = "junit"
"#;

fn repo(config: &str, files: &[(&str, &str)]) -> Repo {
    let repo = Repo::new(config, files);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo
}

/// The line `fearlezz run --ci` shows for the tests check.
fn ci_line(repo: &Repo) -> (bool, String, String) {
    let out = repo.fz(&["run", "--ci"]);
    let line = out
        .lines()
        .into_iter()
        .find(|l| l.contains(" tests  "))
        .unwrap_or_else(|| panic!("{}", out.stdout))
        .to_string();
    (out.ok, line, out.stdout)
}

#[test]
fn ci_shows_how_many_tests_the_cargo_output_counts() {
    let repo = repo(
        CARGO,
        &[("src/a.txt", "1\n2\n3\n"), ("src/b.txt", "1\n2\n")],
    );
    let (ok, line, out) = ci_line(&repo);
    assert!(ok, "{out}");
    assert!(line.starts_with("passed tests"), "{line}");
    assert!(line.contains("  5 tests  "), "{line}");
}

#[test]
fn the_job_summary_shows_the_count() {
    let repo = repo(CARGO, &[("src/a.txt", "1\n2\n3\n")]);
    let summary = repo.path("summary.md");
    let out = repo.fz_env(
        &["run", "--ci"],
        &[("GITHUB_STEP_SUMMARY", summary.to_str().unwrap())],
    );
    assert!(out.ok, "{}", out.stdout);
    let text = std::fs::read_to_string(&summary).unwrap();
    assert!(text.contains("| check | result | tests | time |"), "{text}");
    assert!(text.contains("| tests | passed | 3 |"), "{text}");
}

#[test]
fn zero_tests_fails_the_check() {
    let repo = repo(CARGO, &[("src/a.txt", "")]);
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("fail tests: it ran no tests, so it proves nothing"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains("  fix: make it run its tests, or give it the tests reader its runner needs"),
        "{}",
        out.stdout
    );
}

#[test]
fn output_without_a_test_result_fails_the_check() {
    let repo = repo(
        &CARGO.replace("echo \"test result", "echo \"all good"),
        &[("src/a.txt", "1\n")],
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("no line of its output matches"),
        "{}",
        out.stdout
    );
}

#[test]
fn junit_counts_the_test_cases_that_ran() {
    let repo = repo(JUNIT, &[("src/a.txt", "one\ntwo\nskip three\n")]);
    let (ok, line, out) = ci_line(&repo);
    assert!(ok, "{out}");
    assert!(line.contains("  2 tests  "), "{line}");
}

#[test]
fn junit_without_a_report_fails_and_says_where_it_looked() {
    let repo = repo(JUNIT, &[("src/a.txt", "one\n"), ("src/no-report", "")]);
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("no JUnit report matching $FEARLEZZ_OUT/junit.xml written by this run"),
        "{}",
        out.stdout
    );
}

#[test]
fn an_unknown_reader_is_an_error() {
    let repo = Repo::new(
        &CARGO.replace("tests = { count", "tests = { mocha"),
        &[("src/a.txt", "1\n")],
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok);
    assert!(out.stderr.contains("mocha"), "{}", out.stderr);
}

#[test]
fn dropping_the_reader_weakens_the_floor() {
    let repo = Repo::new(CARGO, &[("src/a.txt", "1\n")]);
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let reader = config.lines().find(|l| l.starts_with("tests = ")).unwrap();
    repo.write("fearlezz.toml", &config.replace(&format!("{reader}\n"), ""));
    repo.commit("drop the reader");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it no longer counts its tests"),
        "{}",
        out.stdout
    );
}

/// What CI says once the reader of `CARGO` goes from `was` to `now`.
fn reader_goes(was: &str, now: &str) -> common::Output {
    let reader = CARGO.lines().find(|l| l.starts_with("tests = ")).unwrap();
    let repo = Repo::new(&CARGO.replace(reader, was), &[("src/a.txt", "1\n")]);
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let config = if was.is_empty() {
        config.replace(
            "inputs = [\"src/**\"]",
            &format!("inputs = [\"src/**\"]\n{now}"),
        )
    } else {
        config.replace(was, now)
    };
    repo.write("fearlezz.toml", &config);
    repo.commit("another reader");
    repo.fz(&["run", "--ci"])
}

#[test]
fn counting_tests_another_way_weakens_the_floor() {
    let count = r"count = '(\d+) passed'";
    let failed = "failed = '(?m)^FAILED (.+)$'";
    for (was, now, how) in [
        (
            format!("tests = {{ {count} }}"),
            r"tests = { count = '(\d+) (?:passed|failed)' }".into(),
            "its tests are counted another way",
        ),
        (
            r#"tests = { junit = "**/a.xml" }"#.into(),
            r#"tests = { junit = "**/b.xml" }"#.into(),
            "its tests are counted another way (**/a.xml, now **/b.xml)",
        ),
        (
            r#"tests = { junit = "a.xml" }"#.into(),
            r#"tests = { count = "a.xml" }"#.into(),
            "its tests are counted another way (junit, now count)",
        ),
        (
            format!("tests = {{ {count}, {failed} }}"),
            format!("tests = {{ {count} }}"),
            "it no longer reads which tests failed",
        ),
        (
            format!("tests = {{ {count}, {failed} }}"),
            format!("tests = {{ {count}, failed = '(?m)^NEVER (.+)$' }}"),
            "it reads which tests failed another way",
        ),
    ] {
        let out = reader_goes(&was, &now);
        assert!(!out.ok, "{}", out.stdout);
        let line = format!("weakens tests: {how}");
        assert!(out.stdout.contains(&line), "{line}: {}", out.stdout);
    }
}

#[test]
fn counting_tests_for_the_first_time_or_naming_more_weakens_nothing() {
    let count = r"tests = { count = '(\d+) passed' }";
    let named = r"tests = { count = '(\d+) passed', failed = '(?m)^FAILED (.+)$', passed = '(?m)^ok (.+)$' }";
    for (was, now) in [("", count), (count, named)] {
        let out = reader_goes(was, now);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert!(!out.stdout.contains("weakens"), "{}", out.stdout);
    }
}

/// A JUnit report with `n` test cases.
fn report(n: usize) -> String {
    let cases = "<testcase name=\"t\"/>".repeat(n);
    format!("<testsuites><testsuite name=\"all\">{cases}</testsuite></testsuites>\n")
}

#[test]
fn junit_reports_anywhere_count_when_this_run_wrote_them() {
    let config = r#"
[check.tests]
run = "mkdir -p mod/build/results && cp src/report.xml mod/build/results/a.xml"
stage = "working"
inputs = ["src/**"]
tests = { junit = "**/build/results/*.xml" }
"#;
    let repo = repo(config, &[("src/report.xml", &report(3))]);
    let (ok, line, out) = ci_line(&repo);
    assert!(ok, "{out}");
    assert!(line.contains("  3 tests  "), "{line}");
}

#[test]
fn an_old_junit_report_is_not_proof() {
    let config = r#"
[check.tests]
run = "true"
stage = "working"
inputs = ["src/**"]
tests = { junit = "build/*.xml" }
"#;
    let repo = repo(
        config,
        &[("src/a.txt", "1\n"), ("build/old.xml", &report(5))],
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("no JUnit report matching build/*.xml written by this run"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_pattern_without_numbers_counts_its_matches() {
    let config = r#"
[check.tests]
run = "printf -- '--- PASS: TestA\n    --- PASS: TestA/sub\n--- FAIL: TestB\nok pkg\n'"
stage = "working"
inputs = ["src/**"]
tests = { count = '--- (?:PASS|FAIL):' }
"#;
    let repo = repo(config, &[("src/a.txt", "1\n")]);
    let (_, line, out) = ci_line(&repo);
    assert!(line.contains("  3 tests  "), "{out}");
}

#[test]
fn a_passed_pattern_names_each_test_that_passed_in_the_proof() {
    let config = r#"
[check.tests]
run = "printf 'test a::adds ... ok\\ntest a::same ... ok\\ntest b::skips ... ignored\\ntest a::same ... ok\\ntest result: ok. 3 passed; 0 failed\\n'"
stage = "working"
inputs = ["src/**"]
tests = { count = '(\d+) passed; (\d+) failed', passed = '(?m)^test (.+?) \.\.\. ok$' }
"#;
    let repo = repo(config, &[("src/a.txt", "1\n")]);
    let out = repo.fz(&["run", "--ci", "--proof", "proof"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let proof = std::fs::read_to_string(repo.path("proof/proof.json")).unwrap();
    let proof: serde_json::Value = serde_json::from_str(&proof).unwrap();
    let check = proof["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "tests")
        .unwrap();
    // Two tests of one name stay two, since each is a test of its own.
    let names: Vec<&str> = check["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["a::adds", "a::same", "a::same"]);
}
