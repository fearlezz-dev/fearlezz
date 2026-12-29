//! Test counts: a check with a `tests` reader says how many tests it ran, from JUnit reports or
//! a pattern in its output, and a run of zero tests fails, so a test command that proves nothing
//! cannot pass.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Repo, edit_stored};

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

/// A tests check that runs `steps` and reads every report they leave in `$FEARLEZZ_OUT/reports`.
fn reports(steps: &str, files: &[(&str, &str)]) -> Repo {
    let config = format!(
        r#"
[check.tests]
run = '''
mkdir "$FEARLEZZ_OUT/reports"
cd "$FEARLEZZ_OUT/reports"
{steps}
'''
stage = "working"
tests = {{ junit = "$FEARLEZZ_OUT/reports/*" }}
"#
    );
    repo(&config, files)
}

/// The tests after the cut may have failed, and nothing says how many there were.
#[test]
fn a_junit_report_that_breaks_off_fails_the_check() {
    let whole = report(2);
    for cut in [
        r#"<testsuites><testsuite name="a"><testcase name="t"/>"#,
        // Between two suites, right after one closed.
        r#"<testsuites><testsuite name="a"><testcase name="t"/></testsuite>"#,
        r#"<testsuite name="a"><testsuite name="b"><testcase name="t"/></testsuite>"#,
        r#"<testsuites><testsuite name="a"><testcase name="t"/><testcase na"#,
        r#"<?xml version="1.0"?>"#,
    ] {
        let repo = reports(
            "cp \"$OLDPWD\"/src/* .",
            &[("src/a.xml", &whole), ("src/b.xml", cut)],
        );
        let out = repo.fz(&["run", "tests"]);
        assert!(!out.ok, "{cut}: {}", out.stdout);
        let said = out.stdout.contains("reports/b.xml") && out.stdout.contains("breaks off");
        assert!(said, "{cut}: {}", out.stdout);
    }
}

/// What a report says in another encoding is a guess, so it is no proof, also where every test it
/// seems to name passed, and whatever another report says.
#[test]
fn a_junit_report_that_is_not_utf8_fails_the_check() {
    let latin = "printf \"<testsuite><testcase name='caf\\351'/></testsuite>\" > b.xml";
    // UTF-16, as PowerShell can write what a command prints.
    let text = r#"<testsuite><testcase name="t"/></testsuite>"#;
    let wide = format!(
        "printf '\\376\\377{}' > b.xml",
        text.split("").collect::<Vec<_>>().join("\\000")
    );
    for bad in [latin, &wide] {
        for beside in ["", "cp \"$OLDPWD\"/src/a.xml .\n"] {
            let repo = reports(&format!("{beside}{bad}"), &[("src/a.xml", &report(2))]);
            let out = repo.fz(&["run", "tests"]);
            assert!(!out.ok, "{beside}{bad}: {}", out.stdout);
            let said = out.stdout.contains("reports/b.xml is not UTF-8");
            assert!(said, "{beside}{bad}: {}", out.stdout);
        }
    }
}

/// The mark some tools begin a file with is UTF-8, and a glob may match binary files too.
#[test]
fn a_junit_report_with_a_byte_order_mark_passes_beside_a_binary_file() {
    let repo = reports(
        "printf '\\357\\273\\277' > a.xml; cat \"$OLDPWD\"/src/a.xml >> a.xml\nprintf '\\211PNG\\000\\377<x' > b.png",
        &[("src/a.xml", &report(2))],
    );
    let (ok, line, out) = ci_line(&repo);
    assert!(ok, "{out}");
    assert!(line.contains("  2 tests  "), "{line}");
}

/// A report nobody can open may name a failure, and its path says which one it is.
#[test]
fn a_junit_report_that_cannot_be_opened_fails_the_check() {
    // Paths are kept with forward slashes, so this name leads nowhere.
    let repo = reports(
        "cp \"$OLDPWD\"/src/a.xml .\ncp a.xml 'b\\c.xml'",
        &[("src/a.xml", &report(2))],
    );
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write("fearlezz.toml", &config.replace("reports/*", "reports/**"));
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    let said = "the JUnit report reports/b/c.xml cannot be opened";
    assert!(out.stdout.contains(said), "{}", out.stdout);
}

/// Another tool's report in another encoding is no JUnit report, whatever elements they share.
#[test]
fn another_tools_report_in_latin1_passes_beside_a_junit_report() {
    let repo = reports(
        "cp \"$OLDPWD\"/src/a.xml .\nprintf '<checkstyle><file name=\"caf\\351\"><error line=\"1\"/></file></checkstyle>' > b.xml",
        &[("src/a.xml", &report(2))],
    );
    let (ok, line, out) = ci_line(&repo);
    assert!(ok, "{out}");
    assert!(line.contains("  2 tests  "), "{line}");
}

/// The failures such a report names are still named.
#[test]
fn a_junit_report_that_is_not_utf8_still_names_its_failures() {
    let repo = reports(
        "cp \"$OLDPWD\"/src/a.xml .\nprintf \"<testsuite><testcase name='caf\\351'><failure/></testcase></testsuite>\" > b.xml",
        &[("src/a.xml", &report(2))],
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("failed: caf"), "{}", out.stdout);
}

#[test]
fn whole_junit_reports_pass_beside_an_empty_suite_and_files_of_another_kind() {
    let careless = "<testsuite><testcase name=\"c\"><system-out>a < b</system-out></testcase></testsuite>\n<!-- done -->\n";
    let repo = reports(
        "cp \"$OLDPWD\"/src/* .",
        &[
            ("src/a.xml", &report(2)),
            ("src/b.xml", "<testsuite name=\"none\" tests=\"0\"/>\n"),
            ("src/c.xml", careless),
            ("src/d.txt", "Tests run: 2, Failures: 0\n"),
            (
                "src/e.html",
                "<!DOCTYPE html><html><br><p>2 passed</html>\n",
            ),
            ("src/f.xml", ""),
            ("src/g.txt", "at Foo.<init>(Foo.java:3)\nVec<u8>\n"),
            ("src/h.html", "<!DOCTYPE html><meta charset=\"utf-8\"><p>ok"),
            ("src/j.txt", "<<< running tests\n"),
            ("src/k.xml", "<!-- nothing here -->\n"),
            (
                "src/l.xml",
                "<testsuite><testcase name=\"l\"><system-out>a < b, don't c < d</system-out></testcase></testsuite>",
            ),
            (
                "src/m.xml",
                "<testsuite><testcase name=\"m\"><system-out><![CDATA[<testcase]]></system-out></testcase></testsuite>",
            ),
            (
                "src/i.xml",
                "<testsuite><testcase name=\"i\"/><system-out>a < b</testsuite>\n",
            ),
        ],
    );
    let (ok, line, out) = ci_line(&repo);
    assert!(ok, "{out}");
    assert!(line.contains("  6 tests  "), "{line}");
}

/// Whatever a tag's quotes took with them, a test whose end they took failed all the same.
#[test]
fn a_failure_whose_closing_tag_a_quote_swallowed_still_counts() {
    let report = "<testsuite><testcase name=\"b\"><failure message=\"5\" disk\"/></testcase>\
                  <properties><property name=\"p > q\"/></properties><testcase name=\"c\"></testcase></testsuite>";
    let repo = reports("cp \"$OLDPWD\"/src/* .", &[("src/a.xml", report)]);
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("failed: b\n"), "{}", out.stdout);
}

/// An empty test case a test prints, unescaped, does not end the test.
#[test]
fn a_failure_after_a_printed_test_case_still_counts() {
    let report = "<testsuite><testcase name=\"a\"><system-out><testcase name=\"x\"/></system-out>\
                  <failure/></testcase></testsuite>";
    let repo = reports("cp \"$OLDPWD\"/src/* .", &[("src/a.xml", report)]);
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("failed: a\n"), "{}", out.stdout);
}

/// What a check says of a JUnit report whose runner ends well: whether it passed, its count of tests
/// and the tests it names as failed.
fn judged(tests: &str) -> (bool, String, Vec<String>) {
    let report = format!("<testsuite name=\"s\">{tests}</testsuite>\n");
    let (ok, line, out) = ci_line(&reports(
        "cp \"$OLDPWD\"/src/* .",
        &[("src/a.xml", &report)],
    ));
    let counts =
        |part: &&str| part.starts_with(|c: char| c.is_ascii_digit()) && part.contains(" test");
    let counted = line.split("  ").find(counts);
    let failed = out.lines().filter_map(|l| {
        let (_, name) = l.split_once("failed: ")?;
        Some(name.to_owned())
    });
    (ok, counted.unwrap_or(&line).to_owned(), failed.collect())
}

/// A whole test case a test prints, unescaped, ends nothing and is no test, so what the report says
/// after it is still of the test that printed it, though the runner ends well.
#[test]
fn a_failure_after_a_whole_printed_test_case_still_counts() {
    let printed = "<testcase name=\"x\">said</testcase>";
    let whole = "<testsuites><testsuite name=\"p\"><testcase name=\"x\"><system-out>x</system-out></testcase>\
                 <testcase name=\"y\"/></testsuite></testsuites>";
    let mut wrong = Vec::new();
    for (what, a) in [
        (
            "a failure",
            format!("<system-out>{printed}</system-out><failure/>"),
        ),
        (
            "an error",
            format!("<system-err>{printed}</system-err><error message=\"no\">at a</error>"),
        ),
        (
            "two",
            format!("<system-out>{printed}{printed}</system-out><failure/>"),
        ),
        (
            "a report",
            format!("<system-out>{whole}</system-out><failure/>"),
        ),
        (
            "one in another",
            format!("<system-out><testcase name=\"y\">{printed}</testcase></system-out><failure/>"),
        ),
        ("no output element", format!("{printed}<failure/>")),
        (
            "only its start",
            "<system-out><testcase name=\"x\"></system-out><failure/>".to_owned(),
        ),
        (
            "one with a lone &, no output element",
            "<testcase name=\"x\">R&D said</testcase><failure/>".to_owned(),
        ),
        (
            "the word skipped and an end",
            "<system-out><skipped/></testcase></system-out><failure/>".to_owned(),
        ),
        (
            "only its end",
            "<system-out></testcase></system-out><failure/>".to_owned(),
        ),
        (
            "the end of a report",
            "<system-out></system-out></testcase></system-out><failure/>".to_owned(),
        ),
        (
            "one whose end a stray < took",
            "<system-out><testcase name=\"x\">a <</testcase></system-out><failure/>".to_owned(),
        ),
        (
            "a skipped one",
            "<system-out><testcase name=\"x\"><skipped/></testcase></system-out><failure/>"
                .to_owned(),
        ),
        (
            "the word skipped alone",
            "<system-out><skipped/></system-out><failure/>".to_owned(),
        ),
        ("in its failure", format!("<failure>{printed}</failure>")),
        (
            "the word skipped after a closing tag of its output",
            "<system-out></system-out><skipped/></system-out><failure/>".to_owned(),
        ),
        (
            "the word skipped between tags of its output that nest",
            "<system-out></system-out><skipped/><system-out></system-out><failure/>".to_owned(),
        ),
        (
            "tags of its output and the word skipped in its failure",
            "<system-out><system-out></system-out><failure><testcase name=\"x\"></system-out><skipped/></failure>"
                .to_owned(),
        ),
        (
            "before its failure and in it",
            format!("<system-out>{printed}</system-out><failure>{printed}</failure>"),
        ),
    ] {
        let found = judged(&format!(
            "<testcase name=\"a\">{a}</testcase><testcase name=\"b\"><system-out>ok</system-out></testcase>"
        ));
        let expected = (false, "2 tests".to_owned(), vec!["a".to_owned()]);
        if found != expected {
            wrong.push(format!("{what}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Printed test cases count as none, and the tests that print them pass, are skipped or fail as
/// ever; so do the ones after them.
#[test]
fn a_printed_test_case_is_no_test() {
    let printed = "<testcase name=\"x\">said</testcase>";
    let b = "<testcase name=\"b\"><failure/></testcase>";
    let tail = "<testcase name=\"a\"><system-out></system-out></testcase></system-out>";
    let print =
        |more: &str| format!("<testcase name=\"a\"><system-out>{more}</system-out></testcase>");
    let mut wrong = Vec::new();
    for (what, tests, count, failed) in [
        ("printed whole", print(printed), "1 test", vec![]),
        (
            "printed empty",
            print("<testcase name=\"x\"/>"),
            "1 test",
            vec![],
        ),
        (
            "printed skipped",
            print("<testcase name=\"x\"><skipped/></testcase>"),
            "1 test",
            vec![],
        ),
        (
            "escaped",
            print("&lt;testcase name=\"x\"&gt;&lt;/testcase&gt;"),
            "1 test",
            vec![],
        ),
        (
            "in CDATA",
            print("<![CDATA[<testcase name=\"x\"></testcase>]]>"),
            "1 test",
            vec![],
        ),
        (
            "the next one failed",
            format!("{}{b}", print(printed)),
            "2 tests",
            vec!["b"],
        ),
        (
            "the next one failed, only its start printed",
            format!("{}{b}", print("<testcase name=\"x\">")),
            "2 tests",
            vec!["b"],
        ),
        (
            "a stray < before the end of the output",
            format!("{}{b}", print("a < b")),
            "2 tests",
            vec!["b"],
        ),
        (
            "skipped after it printed one",
            format!(
                "<testcase name=\"a\"><system-out>{printed}</system-out><skipped/></testcase><testcase name=\"c\"/>"
            ),
            "1 test",
            vec![],
        ),
        (
            "whole after a closing tag, in one that failed",
            format!(
                "<testcase name=\"a\"><system-out></testcase>{printed}</system-out><failure/></testcase>"
            ),
            "2 tests",
            vec!["a"],
        ),
        (
            "whole after a closing tag in an attribute, in one that failed",
            format!(
                "<testcase name=\"a\"><properties><property value=\"</testcase>\"/></properties>\
                 <system-out>{printed}</system-out><failure/></testcase>"
            ),
            "2 tests",
            vec!["a"],
        ),
        (
            "whole after the end of a report, in one that failed",
            format!(
                "<testcase name=\"a\"><system-out></system-out></testcase>{printed}</system-out><failure/></testcase>"
            ),
            "2 tests",
            vec!["x"],
        ),
        (
            "a suite's own error after its tests",
            "<testcase name=\"a\"></testcase><error/>".to_owned(),
            "1 test",
            vec![],
        ),
        (
            "in its failure, after a closing tag",
            format!(
                "<testcase name=\"a\"><system-out></testcase></system-out><failure>{printed}</failure></testcase>"
            ),
            "2 tests",
            vec!["a"],
        ),
        (
            "only its start in its failure, after a closing tag",
            "<testcase name=\"a\"><system-out></testcase></system-out><failure><testcase name=\"x\"></failure></testcase>"
                .to_owned(),
            "2 tests",
            vec!["a"],
        ),
        (
            "in the output after its failure, after a closing tag",
            format!(
                "<testcase name=\"a\"><system-out></testcase></system-out><failure/><system-err>{printed}</system-err></testcase>"
            ),
            "2 tests",
            vec!["a"],
        ),
        (
            "only its start in the output after its failure, after two closing tags",
            "<testcase name=\"a\"><system-out></testcase></testcase></system-out><failure/>\
             <system-err><testcase name=\"x\"></system-err></testcase>"
                .to_owned(),
            "2 tests",
            vec!["a"],
        ),
        (
            "the word skipped after a closing tag and the start of another",
            "<testcase name=\"a\"><system-out></testcase><testcase name=\"x\"><skipped/></system-out><failure/></testcase>"
                .to_owned(),
            "2 tests",
            vec!["x"],
        ),
        (
            "whole in the output after its failure, after the end of a report",
            format!("{tail}<failure/><system-err>{printed}</system-err></testcase>"),
            "2 tests",
            vec!["a"],
        ),
        (
            "empty in the output after its failure, after the end of a report",
            format!("{tail}<failure/><system-err><testcase name=\"x\"/></system-err></testcase>"),
            "2 tests",
            vec!["a"],
        ),
        (
            "only its start in the output after its failure, after the end of a report",
            format!("{tail}<failure/><system-err><testcase name=\"x\"></system-err></testcase>"),
            "2 tests",
            vec!["a"],
        ),
        (
            "after a closing tag in its failure, after the end of a report",
            format!("{tail}<failure></failure><testcase name=\"x\"></failure></testcase>"),
            "2 tests",
            vec!["a"],
        ),
        (
            "after a suite's own error",
            "<testcase name=\"a\"></testcase><error>no</error><testcase name=\"b\"></testcase>".to_owned(),
            "2 tests",
            vec![],
        ),
        (
            "a todo that fails, as Node's runner writes it",
            "<testcase name=\"later\"><skipped type=\"todo\" message=\"true\"/>\
             <failure type=\"testCodeFailure\" message=\"not built yet\">at a</failure></testcase>\
             <testcase name=\"b\"/>"
                .to_owned(),
            "1 test",
            vec![],
        ),
        (
            "one that may fail, as Catch2 writes it",
            "<testcase name=\"later\"><skipped message=\"TEST_CASE tagged with !mayfail\"/>\
             <failure message=\"f() == 0\" type=\"CHECK\">FAILED:</failure></testcase>\
             <testcase name=\"b\"/>"
                .to_owned(),
            "1 test",
            vec![],
        ),
        (
            "Catch2's words printed in one that failed",
            "<testcase name=\"a\"><system-out><skipped message=\"TEST_CASE tagged with !mayfail\"/></system-out>\
             <failure/></testcase>"
                .to_owned(),
            "1 test",
            vec!["a"],
        ),
        (
            "a suite's own error after a test whose tags do not nest",
            "<testcase name=\"a\"><system-out><skipped></system-out></testcase><error/>".to_owned(),
            "1 test",
            vec!["a"],
        ),
        (
            "a printed todo in one that failed",
            "<testcase name=\"a\"><system-out><skipped type=\"todo\"/></system-out><failure/></testcase>"
                .to_owned(),
            "1 test",
            vec!["a"],
        ),
        (
            "a todo after a closing tag of the output, in one that failed",
            "<testcase name=\"a\"><system-out></system-out><skipped type=\"todo\"/></system-out><failure/></testcase>"
                .to_owned(),
            "1 test",
            vec!["a"],
        ),
        // Nothing tells it from the test's own.
        (
            "printed with its failure",
            print("<testcase name=\"x\"><failure/></testcase>"),
            "1 test",
            vec!["a"],
        ),
    ] {
        let failed: Vec<String> = failed.into_iter().map(String::from).collect();
        let expected = (failed.is_empty(), count.to_owned(), failed);
        let found = judged(&tests);
        if found != expected {
            wrong.push(format!("{what}: {found:?}, not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The start of a report a test prints takes the end of the test and the tests after it, so a failure
/// among them is said of the test that printed it, whatever else it says of itself.
#[test]
fn a_failure_after_a_test_that_printed_half_a_report_still_counts() {
    let half = "<system-out><testcase name=\"x\"><system-out>half</system-out>";
    let flaky = "<flakyFailure message=\"once\"/>";
    let mut wrong = Vec::new();
    for (own, next, ok) in [
        ("", "<failure/>", false),
        ("<skipped/>", "<failure/>", false),
        ("<skipped/>", "<error/>", false),
        ("<skipped/>", flaky, false),
        (flaky, "<failure/>", false),
        ("", "", true),
    ] {
        let report = format!(
            "<testsuite><testcase name=\"p\"/><testcase name=\"a\">{own}{half}</testcase>\
             <testcase name=\"b\">{next}</testcase></testsuite>"
        );
        let config = "\n[check.tests]\nrun = \"cp src/a.xml $FEARLEZZ_OUT/junit.xml\"\nstage = \"working\"\n\
                      tests = \"junit\"\nflaky_tests = [\"a\"]\n";
        let (passed, line, out) = ci_line(&repo(config, &[("src/a.xml", &report)]));
        if passed != ok || !line.contains("  2 tests  ") || out.contains("failed: a") == ok {
            wrong.push(format!("{own} then {next}: {out}"));
        }
    }
    // The next one prints a closing tag of the output too, which ends what the first one printed.
    for own in ["<skipped/>", flaky] {
        let report = format!(
            "<testsuite><testcase name=\"a\">{own}<system-out><system-out><testcase name=\"x\"></system-out></testcase>\
             <testcase name=\"b\"><system-out></system-out></system-out><failure/></testcase></testsuite>"
        );
        let config = "\n[check.tests]\nrun = \"cp src/a.xml $FEARLEZZ_OUT/junit.xml\"\nstage = \"working\"\n\
                      tests = \"junit\"\nflaky_tests = [\"a\"]\n";
        let (passed, _, out) = ci_line(&repo(config, &[("src/a.xml", &report)]));
        if passed || !out.contains("failed: a") {
            wrong.push(format!("{own} then a closing tag: {out}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An attempt a test only prints as one that passed on a rerun does not make its own failure one
/// `flaky_tests` lets pass, while its own attempts still do.
#[test]
fn a_printed_flaky_attempt_excuses_no_failure() {
    let flaky = "<flakyFailure message=\"once\"/>";
    for (a, ok) in [
        (
            format!("<system-out><testcase name=\"x\">{flaky}</testcase></system-out><failure/>"),
            false,
        ),
        (
            format!("{flaky}<system-out><testcase name=\"x\">said</testcase></system-out>"),
            true,
        ),
        (
            format!(
                "{flaky}<system-out><testcase name=\"x\">said</testcase></system-out><failure/>"
            ),
            true,
        ),
        // With tags that do not nest, whose the failure is is not sure.
        (
            format!("{flaky}<system-out><br></system-out><failure/>"),
            false,
        ),
        // As nextest writes it.
        (format!("<failure/>{flaky}"), true),
    ] {
        let report = format!(
            "<testsuite><testcase name=\"a\">{a}</testcase><testcase name=\"b\"/></testsuite>"
        );
        let config = "\n[check.tests]\nrun = \"cp src/a.xml $FEARLEZZ_OUT/junit.xml\"\nstage = \"working\"\n\
                      tests = \"junit\"\nflaky_tests = [\"a\"]\n";
        let (passed, _, out) = ci_line(&repo(config, &[("src/a.xml", &report)]));
        assert_eq!(passed, ok, "{a}: {out}");
    }
}

/// Quotes and tags in an attribute that is written well, and quotes too many in a tag that
/// loses nothing by them.
#[test]
fn quotes_and_tags_in_whole_attributes_pass() {
    let report = "<?xml version=\"1.0\"?><!DOCTYPE testsuite [<!ELEMENT testsuite (testcase)>]>\
        <!-- <testcase name=\"5\" disk\"/> --><testsuite name='a \"b\"'>\
        <testcase name=\"5&quot; disk &lt;testcase name=&quot;x&quot;/&gt;\" classname='say \"hi\"'/>\
        <testcase name=\"it's > 3\"/>\
        <testcase name=\"a < b, <b>bold</b>\"/>\
        <testcase name = \"spaced\"\n  time=\"1\" ></testcase>\
        <testcase name=\"say \"hi\" twice\"/>\
        <testcase name=\"twice\" name=\"twice\"/>\
        <testcase name=\"last\"/></testsuite>";
    let (ok, line, out) = ci_line(&reports("cp \"$OLDPWD\"/src/* .", &[("src/a.xml", report)]));
    assert!(ok, "{out}");
    assert!(line.contains("  7 tests  "), "{line}");
}

/// Closing tags a test prints close nothing of the report.
#[test]
fn a_failure_that_prints_closing_tags_still_counts() {
    let report = "<testsuite><testsuite><testcase name=\"a\"><failure>got </b></i></failure></testcase>\
                  <testcase name=\"b\"><system-out>x</system-out></testcase></testsuite></testsuite>";
    let repo = reports("cp \"$OLDPWD\"/src/* .", &[("src/a.xml", report)]);
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("failed: a\n"), "{}", out.stdout);
    assert!(!out.stdout.contains("breaks off"), "{}", out.stdout);
}

/// Markup the reader cannot get past hides what it took with it, however well the report closes.
#[test]
fn a_junit_report_that_cannot_be_read_past_a_mistake_fails_the_check() {
    let b = "<testcase name=\"b\"><failure/></testcase>";
    for (tests, past) in [
        // Read to its end as a comment that never closes.
        (
            format!("<testcase name=\"a\"><system-out>x <! y</system-out></testcase>{b}"),
            "<! y",
        ),
        (
            format!("<testcase name=\"a\"><system-out>Class<?> x</system-out></testcase>{b}"),
            "<?> x",
        ),
        (
            format!(
                "<testcase name=\"a\"><system-out>List<? extends A></system-out></testcase>{b}\
                 <testcase name=\"c\"><system-out>Class<?></system-out></testcase>"
            ),
            "<? extends A>",
        ),
        // A quote too many swallows the failure itself.
        (
            "<testcase name=\"b\"><failure message=\"expected 5\" got 6\"/></testcase>".into(),
            "<failure message",
        ),
        // One in a test's own tag, up to a `>` in a later value: in its name, in a failure's
        // message, where a value does not close, and in a tag that is none of the report's.
        (
            "<testcase name=\"5\" disk\"/><testcase name=\"b\"><failure message=\"no\"/></testcase>\
             <testcase name=\"c > d\"/>"
                .into(),
            "<testcase name=\\\"5",
        ),
        (
            "<testcase name=\"a/><testcase name=\"b\"><failure message=\"no\"/></testcase>\
             <testcase name=\"c > d\"/>"
                .into(),
            "<testcase name=\\\"a/>",
        ),
        (
            "<testcase name='it's'/><testcase name='b'><failure/></testcase><testcase name='c > d'/>"
                .into(),
            "<testcase name=\\'it",
        ),
        (
            "<properties><property name=\"5\" disk\"/></properties>\
             <testcase name=\"b\"><failure message=\"no\"/></testcase><testcase name=\"c > d\"/>"
                .into(),
            "<property name",
        ),
        // In a closing tag, which reads its quotes too.
        (
            "<testcase name=\"a\"></testcase\"><testcase name=\"b\"><failure/></testcase>\
             <testcase name=\"c > d\"/>"
                .into(),
            "</testcase",
        ),
        // In a document type a test prints, cut off.
        (
            format!(
                "<testcase name=\"a\"><system-out><!DOCTYPE html PUBLIC \"-//W3C</system-out></testcase>{b}\
                 <testcase name=\"c > d\"/>"
            ),
            "<!DOCTYPE html",
        ),
        // The same where the quotes match again: a value further down starts with `>`.
        (
            "<testcase name=\"b><failure message=\"> 3\"/></testcase>".into(),
            "<testcase name=\\\"b>",
        ),
        (
            "<testcase name=\"a/><testcase name=\"/> b\"><failure/></testcase>".into(),
            "<testcase name=\\\"a/>",
        ),
        (
            "<properties><property name=\"5/></properties><testcase name=\"> b\"><failure/></testcase>\
             <testcase name=\"c\"/>"
                .into(),
            "<property name",
        ),
        (
            "<testcase name=\"b\"><system-out>Foo<'a></system-out><failure>can't</failure></testcase>"
                .into(),
            "<\\'a>",
        ),
        // One in the output, up to the next in another test.
        (
            format!(
                "<testcase name=\"a\"><system-out>a < b isn't</system-out></testcase>{b}\
                 <testcase name=\"it's\"/>"
            ),
            "< b isn",
        ),
    ] {
        let report = format!("<testsuite>{tests}</testsuite>\n");
        let repo = reports("cp \"$OLDPWD\"/src/* .", &[("src/a.xml", &report)]);
        let out = repo.fz(&["run", "tests"]);
        assert!(!out.ok, "{report}: {}", out.stdout);
        let said = format!("reports/a.xml cannot be read past `{past}");
        assert!(out.stdout.contains(&said), "{report}: {}", out.stdout);
    }
}

/// A `<!--` or `<![CDATA[` a test prints unescaped hides all up to the next end mark. When that took
/// the end of the test's output and the start of a failure, the report shows it: the output never
/// ends.
#[test]
fn a_failure_hidden_by_a_printed_comment_or_cdata_fails_the_check() {
    let mut wrong = Vec::new();
    for (what, tests) in [
        (
            "a comment up to an arrow in the failure",
            "<testcase name=\"a\"><system-out>x <!-- y</system-out><failure>a --> b</failure></testcase>",
        ),
        (
            "an error",
            "<testcase name=\"a\"><system-err><!--</system-err><error type=\"E\">a --> b</error></testcase>",
        ),
        (
            "CDATA up to the end of the failure's own",
            "<testcase name=\"a\"><system-out><![CDATA[x</system-out><failure><![CDATA[boom]]></failure></testcase>",
        ),
        (
            "up to an arrow in the failure's message",
            "<testcase name=\"a\"><system-out><!--</system-out><failure message=\"a --> b\"/></testcase>",
        ),
        (
            "the failure of the next test",
            "<testcase name=\"a\"><system-out><!--</system-out></testcase>\
             <testcase name=\"b\"><failure>a --> b</failure></testcase>",
        ),
        (
            "with more output after the failure",
            "<testcase name=\"a\"><system-out><!--</system-out><failure>a --> b</failure>\
             <system-out>more</system-out><system-err>said</system-err></testcase>",
        ),
        (
            "after a comment that hides nothing",
            "<testcase name=\"a\"><system-out><!-- x --><!--</system-out><failure>a --> b</failure></testcase>",
        ),
    ] {
        let tests = format!("{tests}<testcase name=\"c\"><system-out>ok</system-out></testcase>");
        let (ok, _, out) = judged(&tests);
        if ok {
            wrong.push(format!("{what}: {out:?}"));
        }
        let report = format!("<testsuite>{tests}</testsuite>");
        let repo = reports("cp \"$OLDPWD\"/src/* .", &[("src/a.xml", &report)]);
        let said = repo.fz(&["run", "tests"]).stdout;
        if !said.contains("reports/a.xml hides a failure behind `<!") {
            wrong.push(format!("{what}: {said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Comments and CDATA may hold any text, and say nothing of a test, whatever tags are in them.
#[test]
fn what_whole_comments_and_cdata_hold_is_no_failure() {
    let mut wrong = Vec::new();
    for (what, inside) in [
        (
            "the end of the output and a failure in CDATA",
            "<system-out><![CDATA[</system-out><failure>no</failure></testcase>]]></system-out>",
        ),
        (
            "the start of a failure in CDATA",
            "<system-out><![CDATA[</system-out><failure>]]></system-out>",
        ),
        (
            "an end mark in CDATA, split as XML asks",
            "<system-out><![CDATA[</system-out><failure><![CDATA[no]]]]><![CDATA[></failure>]]></system-out>",
        ),
        (
            "a failure in a comment",
            "<system-out><!-- </system-out><failure> --></system-out>",
        ),
        (
            "a comment beside the output",
            "<!-- </testcase><failure>no</failure> --><system-out>x</system-out>",
        ),
        (
            "a test case with a failure, printed in CDATA nobody split",
            "<system-out><![CDATA[<testcase name=\"x\"><system-out>x</system-out>\
             <failure><![CDATA[no]]></failure></testcase>]]></system-out>",
        ),
        (
            "output that never ends, hiding no failure",
            "<system-out><!-- </system-out><system-err> --> x</system-err>",
        ),
    ] {
        let found = judged(&format!(
            "<testcase name=\"a\">{inside}</testcase><testcase name=\"b\"/>"
        ));
        if !found.0 || !found.2.is_empty() {
            wrong.push(format!("{what}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A pass an older Fearlezz kept may stand on a report cut short, or on a failure after a test case
/// a test printed; one that counts its tests in what the runner printed never did.
#[test]
fn a_stored_pass_with_junit_from_an_older_fearlezz_runs_once_more() {
    for (config, once_more) in [(JUNIT, true), (CARGO, false)] {
        let repo = repo(config, &[("src/a.txt", "a\nb\n")]);
        repo.write("src/a.txt", "a\nb\nc\n");
        let reused = || {
            let out = repo.fz(&["run", "tests"]);
            assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
            out.stdout.contains("1 reused")
        };
        assert!(!reused());
        assert!(reused());
        edit_stored(&repo, |r| {
            r.as_object_mut().unwrap().remove("readers");
        });
        assert_eq!(reused(), !once_more);
        assert!(reused());
        // One that failed a report cut short, but let a printed test case end a test, and one that
        // let a printed comment hide a failure.
        for readers in [1, 2] {
            edit_stored(&repo, |r| r["readers"] = readers.into());
            assert_eq!(reused(), !once_more, "{readers}");
            assert!(reused());
        }
    }
}
