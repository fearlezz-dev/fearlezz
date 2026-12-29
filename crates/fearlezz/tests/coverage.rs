//! Coverage: a test check that reads its coverage report finds each line the change touched
//! that no test ran, judged like any finding. Old untested code never counts. How strict it is
//! follows the project's coverage: under the target (80%) a change must test that share of its
//! lines or it blocks; at or above it more tests add little, so untested lines are only hints.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Repo, edit_stored};

/// A test runner that measures `src/*.txt` as lcov: a line holding `miss` ran in no test, a
/// line holding `skip` is not code, every other line ran. It fails while `src/fail` exists.
const LCOV: &str = r#"
[check.tests]
run = '''
for f in src/*.txt; do
  echo "SF:$f"
  n=0
  while IFS= read -r line; do
    n=$((n + 1))
    case "$line" in
      *miss*) echo "DA:$n,0" ;;
      *skip*) ;;
      *) echo "DA:$n,3" ;;
    esac
  done < "$f"
  echo "end_of_record"
done > "$FEARLEZZ_OUT/lcov.info"
echo "test result: ok. 1 passed; 0 failed"
test ! -e src/fail
'''
stage = "working"
inputs = ["src/**"]
tests = { count = 'test result: \w+\. (\d+) passed; (\d+) failed' }
coverage = "lcov"
"#;

/// A project at 67%: two of its three lines ran.
const OLD: &str = "one\nmiss from long ago\nthree\n";

/// The same runner, with a fixed level for every uncovered line, for tests of what is read.
fn flagged() -> String {
    format!("{LCOV}\n[lints.coverage]\nuncovered = \"flag\"\n")
}

fn feature(config: &str, files: &[(&str, &str)]) -> Repo {
    let repo = Repo::new(config, files);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo
}

#[test]
fn changed_lines_no_test_ran_are_found_in_runs() {
    let repo = feature(&flagged(), &[("src/a.txt", OLD)]);
    repo.write(
        "src/a.txt",
        &format!("{OLD}four\nmiss one\nskip\nmiss two\nfive\nmiss three\n"),
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("flag src/a.txt:5  uncovered  changed lines 5 to 7 ran in no test"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains("flag src/a.txt:9  uncovered  this changed line ran in no test"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("src/a.txt:2"), "{}", out.stdout);
}

#[test]
fn tested_changes_have_no_coverage_findings() {
    let repo = feature(LCOV, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}four\n"));
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("uncovered"), "{}", out.stdout);
}

#[test]
fn a_project_can_make_uncovered_code_block() {
    let config = format!("{LCOV}\n[lints.coverage]\nuncovered = \"gate\"\n");
    let repo = feature(&config, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}miss new\n"));
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("gate src/a.txt:4  uncovered"),
        "{}",
        out.stdout
    );
}

#[test]
fn coverage_findings_never_excuse_a_failing_test_run() {
    let repo = feature(LCOV, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}miss new\n"));
    repo.write("src/fail", "");
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
}

#[test]
fn a_run_that_writes_no_report_fails() {
    let config = LCOV.replace("$FEARLEZZ_OUT/lcov.info", "/dev/null");
    let repo = feature(&config, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}four\n"));
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("no lcov report matching $FEARLEZZ_OUT/lcov.info written by this run"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains("  fix: make its command leave what the check reads"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_report_left_by_an_earlier_run_is_not_read() {
    let config = LCOV
        .replace("$FEARLEZZ_OUT/lcov.info", "coverage/lcov.info")
        .replace("done > \"coverage", "done > \"${COVER:-coverage}")
        .replace(
            "coverage = \"lcov\"",
            "coverage = { lcov = \"coverage/lcov.info\" }",
        )
        .replace(
            "stage = \"working\"",
            "stage = \"working\"\nenv = [\"COVER\"]",
        );
    let config = format!("{config}\n[lints.coverage]\nuncovered = \"flag\"\n");
    let repo = feature(&config, &[("src/a.txt", OLD), ("coverage/.keep", "")]);
    repo.write("src/a.txt", &format!("{OLD}miss new\n"));
    let first = repo.fz(&["run", "tests"]);
    assert!(first.ok, "{}", first.stdout);
    assert!(first.stdout.contains("uncovered"), "{}", first.stdout);
    repo.write("src/a.txt", &format!("{OLD}miss newer\n"));
    let out = repo.fz_env(&["run", "tests"], &[("COVER", "/dev/null#")]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("no lcov report matching coverage/lcov.info"),
        "{}",
        out.stdout
    );
}

#[test]
fn reading_coverage_another_way_runs_the_check_again() {
    let repo = feature(LCOV, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}four\n"));
    assert!(repo.fz(&["run", "tests"]).ok);
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &config.replace(
            "coverage = \"lcov\"",
            "coverage = { lcov = \"$FEARLEZZ_OUT/*.info\" }",
        ),
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.stdout.contains("1 reused"), "{}", out.stdout);
}

#[test]
fn a_report_from_a_project_folder_names_files_from_there() {
    let config = flagged()
        .replace("for f in src/*.txt", "for f in lib/*.txt")
        .replace("test ! -e src/fail", "true")
        .replace(
            "inputs = [\"src/**\"]",
            "inputs = [\"app/**\"]\ndir = \"app\"",
        );
    let repo = feature(&config, &[("app/lib/a.txt", OLD)]);
    repo.write("app/lib/a.txt", &format!("{OLD}miss new\n"));
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("flag app/lib/a.txt:4  uncovered"),
        "{}",
        out.stdout
    );
}

/// `go test -coverprofile`: blocks by import path, from the module go.mod names.
#[test]
fn a_go_coverprofile_names_files_by_import_path() {
    let config = r#"
[check.go-test]
run = '''
cat > "$FEARLEZZ_OUT/cover.out" <<'EOF'
mode: set
example.com/m/pkg/a.go:1.1,4.2 2 1
example.com/m/pkg/a.go:5.1,6.9 1 0
example.com/m/pkg/a.go:6.9,7.2 1 1
EOF
echo "--- PASS: TestA"
'''
stage = "working"
tests = { count = '(?m)^\s*--- (?:PASS|FAIL):' }
coverage = "go"

[lints.coverage]
uncovered = "flag"
"#;
    let old = "package pkg\n\nfunc A() {\n}\n";
    let repo = feature(
        config,
        &[
            ("go.mod", "module example.com/m\n\ngo 1.22\n"),
            ("pkg/a.go", old),
        ],
    );
    repo.write("pkg/a.go", &format!("{old}func B() {{\n  b()\n}}\n"));
    let out = repo.fz(&["run", "go-test"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("flag pkg/a.go:5  uncovered  this changed line ran in no test"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("pkg/a.go:6"), "{}", out.stdout);
}

/// A runner that writes JaCoCo XML, as Kover does: `com/x/Foo.kt` with line 3 covered, line 4
/// missed and line 5 partly covered.
const JACOCO: &str = r#"
[check.gradle-test]
run = '''
cat > "$FEARLEZZ_OUT/jacoco.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!DOCTYPE report PUBLIC "-//JACOCO//DTD Report 1.1//EN" "report.dtd">
<report name="app">
  <package name="com/x">
    <sourcefile name="Foo.kt">
      <line nr="3" mi="0" ci="4" mb="0" cb="0"/>
      <line nr="4" mi="2" ci="0" mb="0" cb="0"/>
      <line nr="5" mi="1" ci="1" mb="1" cb="1"/>
    </sourcefile>
  </package>
</report>
EOF
echo "--- PASS: FooTest"
'''
stage = "working"
tests = { count = '(?m)^\s*--- (?:PASS|FAIL):' }
coverage = "jacoco"

[lints.coverage]
uncovered = "flag"
"#;

/// JaCoCo names source files by package, found under any source folder.
#[test]
fn a_jacoco_report_finds_files_by_package() {
    let config = JACOCO;
    let file = "app/src/main/kotlin/com/x/Foo.kt";
    let repo = feature(config, &[(file, "package com.x\n\n")]);
    repo.write(
        file,
        "package com.x\n\nfun a() = 1\nfun b() = 2\nfun c() = 3\n",
    );
    let out = repo.fz(&["run", "gradle-test"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains(&format!(
            "flag {file}:4  uncovered  this changed line ran in no test"
        )),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains(&format!("{file}:5")), "{}", out.stdout);
}

#[test]
fn removing_coverage_weakens_the_proof() {
    let repo = Repo::new(LCOV, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &config.replace("coverage = \"lcov\"\n", ""),
    );
    repo.commit("drop coverage");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it no longer measures coverage"),
        "{}",
        out.stdout
    );
}

/// The JaCoCo runner above, for a change that touches only a test file.
#[test]
fn a_jacoco_report_of_files_the_change_did_not_touch_is_fine() {
    let file = "app/src/main/kotlin/com/x/Foo.kt";
    let repo = feature(
        JACOCO,
        &[(
            file,
            "package com.x\n\nfun a() = 1\nfun b() = 2\nfun c() = 3\n",
        )],
    );
    repo.write("app/src/test/kotlin/com/x/FooTest.kt", "package com.x\n");
    let out = repo.fz(&["run", "gradle-test"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("uncovered"), "{}", out.stdout);
}

/// Kotlin may leave the common root package out of its folders.
#[test]
fn a_jacoco_file_outside_its_package_folder_is_found_by_name() {
    let file = "app/src/main/kotlin/Foo.kt";
    let repo = feature(JACOCO, &[(file, "package com.x\n\n")]);
    repo.write(
        file,
        "package com.x\n\nfun a() = 1\nfun b() = 2\nfun c() = 3\n",
    );
    let out = repo.fz(&["run", "gradle-test"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains(&format!("flag {file}:4  uncovered")),
        "{}",
        out.stdout
    );
}

#[test]
fn lowering_the_coverage_level_weakens_the_proof() {
    let config = format!("{LCOV}\n[lints.coverage]\nuncovered = \"gate\"\n");
    let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &config.replace("uncovered = \"gate\"", "uncovered = \"flag\""),
    );
    repo.commit("lower coverage");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("weakens"), "{}", out.stdout);
    assert!(out.stdout.contains("uncovered"), "{}", out.stdout);
}

#[test]
fn a_project_turns_off_the_coverage_a_piece_measures() {
    let config = r#"
use = ["go"]

[check.go-test]
run = "echo '--- PASS: TestA'"
coverage = false

[check.golangci-lint]
off = true

[check.gofmt]
off = true
"#;
    let repo = feature(config, &[("a.go", "package a\n")]);
    repo.write("a.go", "package a\n\nfunc A() {}\n");
    let out = repo.fz(&["run", "go-test"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

#[test]
fn under_the_target_a_mostly_untested_change_blocks() {
    let repo = feature(LCOV, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}four\nmiss one\nmiss two\n"));
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("gate src/a.txt:5  uncovered  changed lines 5 to 6 ran in no test"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains(
            "why: the project is at 50% and this change tests 1 of its 3 lines; under 80%, a \
             change must test 80% of its lines"
        ),
        "{}",
        out.stdout
    );
}

#[test]
fn under_the_target_a_mostly_tested_change_is_flagged() {
    // Two of seven lines ran; with the change, eleven of seventeen.
    let low = format!("{OLD}{}", "miss old\n".repeat(4));
    let repo = feature(LCOV, &[("src/a.txt", &low)]);
    let tested = "ran\n".repeat(9);
    repo.write("src/a.txt", &format!("{low}{tested}miss new\n"));
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("flag src/a.txt:17  uncovered"),
        "{}",
        out.stdout
    );
}

#[test]
fn at_the_target_untested_lines_are_only_hints() {
    let high = format!("{}miss from long ago\n", "ran\n".repeat(20));
    let repo = feature(LCOV, &[("src/a.txt", &high)]);
    repo.write("src/a.txt", &format!("{high}miss new\nmiss two\n"));
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("hint src/a.txt:22  uncovered"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains("why: the project is at 86%; at or above 80% more tests add little"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_check_sets_its_own_target() {
    let config = LCOV.replace(
        "coverage = \"lcov\"",
        "coverage = { read = \"lcov\", target = 50 }",
    );
    let repo = feature(&config, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}miss new\n"));
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("hint src/a.txt:4  uncovered"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_changed_test_file_is_not_measured() {
    let config = LCOV.replace(
        "coverage = \"lcov\"",
        "coverage = \"lcov\"\ntest_files = [\"src/*_test.txt\"]",
    );
    let repo = feature(&config, &[("src/a.txt", OLD), ("src/a_test.txt", "ran\n")]);
    repo.write("src/a_test.txt", "ran\nmiss helper\n");
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("uncovered"), "{}", out.stdout);
}

#[test]
fn reading_coverage_another_way_weakens_the_proof() {
    let repo = Repo::new(LCOV, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &config.replace("coverage = \"lcov\"", "coverage = \"jacoco\""),
    );
    repo.commit("read jacoco");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it reads its coverage as jacoco instead of lcov"),
        "{}",
        out.stdout
    );
}

#[test]
fn lowering_the_target_weakens_the_proof() {
    let repo = Repo::new(LCOV, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &config.replace(
            "coverage = \"lcov\"",
            "coverage = { read = \"lcov\", target = 60 }",
        ),
    );
    repo.commit("lower the target");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: its coverage target is lower (80%, now 60%)"),
        "{}",
        out.stdout
    );
}

/// What CI says once a branch edits the config of [`LCOV`], in a project with two source files,
/// a generated one, data, prose and a script.
fn ci_after(edit: impl Fn(&str) -> String) -> common::Output {
    let repo = Repo::new(
        &LCOV.replace("*.txt", "*.rb"),
        &[
            ("src/a.rb", "one\n"),
            ("src/b.rb", "one\n"),
            ("src/gen/c.rb", "one\n"),
            ("src/data.json", "{}\n"),
            ("src/notes.md", "notes\n"),
            ("src/api.d.ts", "one\n"),
            ("api/d.rb", "one\n"),
            ("src/run.sh", "one\n"),
            ("src/app.env.example", "A=1\n"),
            ("src/wrapper.jar", "one\n"),
        ],
    );
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write("fearlezz.toml", &edit(&config));
    repo.commit("config");
    repo.fz(&["run", "--ci"])
}

const GENERATOR: &str = "[check.gen]\nrun = \"true\"\nstage = \"working\"\n";

#[test]
fn taking_code_out_of_what_coverage_measures_weakens_the_proof() {
    let inputs = |to: &str| ci_after(|c| c.replace("inputs = [\"src/**\"]", to));
    for (out, how) in [
        (
            inputs("inputs = [\"src/a.rb\"]"),
            "its coverage no longer counts src/b.rb and 1 more file",
        ),
        (
            inputs("inputs = [\"src/**\", \"!src/b.rb\"]"),
            "its coverage no longer counts src/b.rb",
        ),
        (
            ci_after(|c| format!("{GENERATOR}generates = [\"src/gen/**\"]\n{c}")),
            "its coverage no longer counts src/gen/c.rb, which gen says it generates",
        ),
        (
            ci_after(|c| {
                c.replace(
                    "coverage = \"lcov\"",
                    "coverage = { lcov = \"$FEARLEZZ_OUT/*.info\" }",
                )
            }),
            "its coverage report is another one ($FEARLEZZ_OUT/lcov.info, now $FEARLEZZ_OUT/*.info)",
        ),
        (
            ci_after(|c| format!("{c}\n[lints.coverage]\nuncovered = \"hint\"\n")),
            "it is added at hint, and without it a finding may be a gate",
        ),
        // Its own inputs leave it out, whatever needs no proof.
        (
            ci_after(|c| {
                format!("no_proof = [\"src/b.rb\"]\n{c}").replace(
                    "inputs = [\"src/**\"]",
                    "inputs = [\"src/*/*\", \"src/a.rb\"]",
                )
            }),
            "its coverage no longer counts src/b.rb",
        ),
        // Another format hides nothing else.
        (
            ci_after(|c| {
                c.replace(
                    "coverage = \"lcov\"",
                    "coverage = { jacoco = \"*.xml\", target = 10 }",
                ) + "\n[lints.coverage]\nuncovered = \"off\"\n"
            }),
            "it is added at off, and without it a finding may be a gate",
        ),
    ] {
        assert!(!out.ok, "{how}: {}", out.stdout);
        let line = |l: &str| l.starts_with("weakens ") && l.ends_with(how);
        assert!(out.stdout.lines().any(line), "{how}: {}", out.stdout);
    }
}

#[test]
fn what_coverage_still_measures_or_never_did_weakens_nothing() {
    for (what, out) in [
        (
            "wider inputs",
            ci_after(|c| c.replace("inputs = [\"src/**\"]\n", "")),
        ),
        (
            "the same files, said otherwise",
            ci_after(|c| c.replace("[\"src/**\"]", "[\"src/*.rb\", \"src/gen/**\"]")),
        ),
        (
            "generated data, prose and declarations",
            ci_after(|c| {
                format!(
                    "{GENERATOR}generates = [\"src/*.json\", \"src/*.md\", \"src/*.d.ts\", \
                     \"src/*.example\", \"src/*.jar\"]\n{c}"
                )
            }),
        ),
        (
            "generated files it does not read",
            ci_after(|c| format!("{GENERATOR}generates = [\"api/**\"]\n{c}")),
        ),
        (
            "the report it read, by its path",
            ci_after(|c| {
                c.replace(
                    "coverage = \"lcov\"",
                    "coverage = { lcov = \"$FEARLEZZ_OUT/lcov.info\" }",
                )
            }),
        ),
        (
            "a level no lower than it had",
            ci_after(|c| format!("{c}\n[lints.coverage]\nuncovered = \"gate\"\n")),
        ),
    ] {
        assert!(out.ok, "{what}: {}\n{}", out.stdout, out.stderr);
        assert!(!out.stdout.contains("weakens"), "{what}: {}", out.stdout);
    }
}

/// A check of one folder that names no inputs reads the whole tree, but measures its folder.
#[test]
fn a_folders_check_loses_only_code_it_may_measure() {
    let lost = |coverage: &str, base: &str, head: &str, files: &[&str]| {
        let config = |inputs: &str| {
            format!(
                "[check.api]\nrun = \"true\"\ndir = \"api\"\nstage = \"working\"\n\
                 coverage = \"{coverage}\"\n{inputs}"
            )
        };
        let files: Vec<(&str, &str)> = files.iter().map(|f| (*f, "one\n")).collect();
        let repo = Repo::new(&config(base), &files);
        repo.branch("feat/x");
        repo.write("fearlezz.toml", &config(head));
        repo.commit("config");
        let out = repo.fz(&["run", "--ci"]).stdout;
        let named = out.lines().find(|l| l.starts_with("weakens "));
        named.map(str::to_string)
    };
    let go = ["api/main.go", "api/more.go", "worker/main.go", "libs/a.go"];
    let api = "inputs = [\"api/**\"]\n";
    assert_eq!(lost("go", "", api, &go), None);
    for (base, head, how) in [
        ("", "inputs = [\"api/main.go\"]\n", "counts api/more.go"),
        // Code beside its folder that its own inputs name is code it said it measures.
        (
            "inputs = [\"api/**\", \"libs/**\"]\n",
            api,
            "counts libs/a.go",
        ),
    ] {
        let named = lost("go", base, head, &go).unwrap_or_default();
        assert!(named.ends_with(how), "{how}: {named}");
    }
    // Beside each file no report names, one that it does.
    let kotlin = [
        "api/src/A.kt",
        "api/more/B.kt",
        "api/build.gradle.kts",
        "api/gradle/deps.kts",
    ];
    let named = lost("jacoco", "", "inputs = [\"api/src/**\"]\n", &kotlin).unwrap_or_default();
    assert!(named.ends_with("counts api/more/B.kt"), "{named}");
    let scripts = [
        "api/a.rb",
        "api/b.rb",
        "api/a.fish",
        "api/a.zsh",
        "api/a.ps1",
        "api/a.bat",
        "api/a.prisma",
    ];
    let named = lost("lcov", "", "inputs = [\"api/a.rb\"]\n", &scripts).unwrap_or_default();
    assert!(named.ends_with("counts api/b.rb"), "{named}");
}

/// The root's copy of a check for each project leaves a nested project's code to its own copy.
#[test]
fn a_copy_loses_no_code_another_copy_measures() {
    let config = |inputs: &str| {
        format!(
            "[check.tests]\nrun = \"true\"\neach = \"Cargo.toml\"\nstage = \"working\"\n\
             coverage = \"lcov\"\n{inputs}"
        )
    };
    for (inputs, how) in [
        ("inputs = [\"src/**\"]\n", None),
        ("inputs = [\"src/a.rs\"]\n", Some("counts src/b.rs")),
    ] {
        let repo = Repo::new(
            &config(""),
            &[
                ("Cargo.toml", "[workspace]\n"),
                ("src/a.rs", "one\n"),
                ("src/b.rs", "one\n"),
                ("ee/Cargo.toml", "[workspace]\n"),
                ("ee/c.rs", "one\n"),
            ],
        );
        repo.branch("feat/x");
        repo.write("fearlezz.toml", &config(inputs));
        repo.commit("config");
        let out = repo.fz(&["run", "--ci"]).stdout;
        assert!(out.contains("tests/ee"), "{out}");
        let named: Vec<&str> = out.lines().filter(|l| l.starts_with("weakens ")).collect();
        assert_eq!(named.len(), usize::from(how.is_some()), "{out}");
        assert!(how.is_none_or(|how| named[0].ends_with(how)), "{out}");
    }
}

/// The copies of a check for each project measure the code between them, so a project that comes,
/// goes or joins the root's loses only what no copy measures any more.
#[test]
fn code_moves_between_the_copies_of_a_check_unless_no_copy_measures_it() {
    const OWN: &str = "[workspace]\n";
    const JOINED: [(&str, &str); 2] = [
        ("Cargo.toml", "[workspace]\nmembers = [\"ee\"]\n"),
        ("ee/Cargo.toml", "[package]\nname = \"ee\"\n"),
    ];
    let config = |inputs: &str| {
        format!(
            "[check.tests]\nrun = \"true\"\neach = \"Cargo.toml\"\nstage = \"working\"\n\
             coverage = \"lcov\"\n{inputs}"
        )
    };
    let src = "inputs = [\"src/**\"]\n";
    let ee = "inputs = [\"src/**\", \"ee/**\"]\n";
    let own: &[(&str, &str)] = &[("ee/Cargo.toml", OWN), ("ee/c.rs", "one\n")];
    let mut wrong = Vec::new();
    let lost = Some("weakens tests/ee: its coverage no longer counts ee/c.rs");
    for (what, before, base, change, head, how) in [
        ("joins, unread", own, "", &JOINED[..], src, lost),
        ("joins one that was narrow", own, src, &JOINED, src, lost),
        ("joins one that reads it", own, src, &JOINED, ee, None),
        ("joins one that reads all", own, "", &JOINED, "", None),
        ("comes", &[], "", own, src, None),
        (
            "splits off",
            &[JOINED[0], JOINED[1], own[1]],
            "",
            &[("Cargo.toml", OWN), own[0]],
            src,
            None,
        ),
    ] {
        let mut files = vec![("Cargo.toml", OWN), ("src/a.rs", "one\n")];
        files.retain(|(f, _)| !before.iter().any(|(b, _)| b == f));
        files.extend_from_slice(before);
        let repo = Repo::new(&config(base), &files);
        repo.branch("feat/x");
        for (file, text) in change {
            repo.write(file, text);
        }
        repo.write("fearlezz.toml", &config(head));
        repo.commit("projects");
        let out = repo.fz(&["run", "--ci"]).stdout;
        let named: Vec<&str> = out.lines().filter(|l| l.starts_with("weakens ")).collect();
        if named != Vec::from_iter(how) {
            wrong.push(format!("{what}: {named:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Another copy takes code over only when it proves as much of it as the one it comes from.
#[test]
fn a_copy_that_proves_less_takes_no_code_over() {
    let config = |each: &str, more: &str| {
        format!(
            "[env]\nup = \"true\"\n[check.tests]\nrun = \"true\"\n{each}stage = \"working\"\n\
             needs = [\"services\"]\ncoverage = \"lcov\"\n{more}"
        )
    };
    let each = "each = \"Cargo.toml\"\n";
    let src = "inputs = [\"src/**\"]\n";
    let own = |table: &str| format!("[check.\"tests/ee\"]\n{table}\n");
    let lost = ["weakens tests: its coverage no longer counts ee/c.rs"];
    let mut wrong = Vec::new();
    for (what, before, more, named) in [
        // Without inputs the root still reads the code, but its copy is the one to measure it.
        ("no coverage", each, own("coverage = false"), &lost[..]),
        (
            "a lower target",
            each,
            own("coverage = { read = \"lcov\", target = 10 }"),
            &lost,
        ),
        (
            "another report",
            each,
            own("coverage = { lcov = \"$FEARLEZZ_OUT/other.info\" }"),
            &lost,
        ),
        ("all of it tests", each, own("test_files = [\"**\"]"), &lost),
        ("on a schedule", each, own("schedule = true"), &lost),
        ("a later stage", each, own("stage = \"merge\""), &lost),
        ("another command", each, own("run = \"echo\""), &lost),
        ("no services", each, own("needs = []"), &lost),
        ("inputs of its own", each, own("inputs = [\"ee/**\"]"), &[]),
        (
            "a higher target",
            each,
            own("coverage = { read = \"lcov\", target = 90 }"),
            &[],
        ),
        ("its first copies", "", src.to_string(), &[]),
    ] {
        let joined = "[workspace]\nmembers = [\"ee\"]\n";
        let package = "[package]\nname = \"ee\"\n";
        let repo = Repo::new(
            &config(before, ""),
            &[
                ("Cargo.toml", joined),
                ("src/a.rs", "one\n"),
                ("ee/Cargo.toml", package),
                ("ee/c.rs", "one\n"),
            ],
        );
        repo.branch("feat/x");
        repo.write("Cargo.toml", "[workspace]\n");
        repo.write("ee/Cargo.toml", "[workspace]\n");
        repo.write("fearlezz.toml", &config(each, &more));
        repo.commit("split");
        let out = repo.fz(&["run", "--ci"]).stdout;
        let found: Vec<&str> = out.lines().filter(|l| l.starts_with("weakens ")).collect();
        if found != named {
            wrong.push(format!("{what}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A copy that measured its project before keeps it, however else it is tuned, unless its target
/// is lower than that of the root, which measured the project too and no longer does.
#[test]
fn a_copy_that_already_measured_its_code_keeps_it_unless_by_a_lower_target() {
    let config = |inputs: &str, own: &str| {
        format!(
            "[check.tests]\nrun = \"true\"\neach = \"Cargo.toml\"\nstage = \"working\"\n\
             coverage = \"lcov\"\n{inputs}[check.\"tests/ee\"]\nenv = [\"DATABASE_URL\"]\n{own}"
        )
    };
    let all = "inputs = [\"**/*.rs\"]\n";
    let src = "inputs = [\"src/**\"]\n";
    let target = |share: u8| format!("coverage = {{ read = \"lcov\", target = {share} }}\n");
    let gone = "weakens tests/ee: it no longer measures coverage";
    let lost = "weakens tests: its coverage no longer counts ee/c.rs";
    let mut wrong = Vec::new();
    for (what, was, inputs, own, expected) in [
        (
            "the root reads all",
            String::new(),
            "",
            String::new(),
            &[][..],
        ),
        ("an equal target", String::new(), src, String::new(), &[]),
        ("a higher target", target(90), src, target(90), &[]),
        ("a lower target", target(10), src, target(10), &[lost]),
        (
            "a lower one, root unchanged",
            target(10),
            all,
            target(10),
            &[],
        ),
        (
            "a lower one, root reads all",
            target(10),
            "",
            target(10),
            &[],
        ),
        (
            "no coverage any more",
            String::new(),
            src,
            "coverage = false\n".into(),
            &[lost, gone],
        ),
    ] {
        let repo = Repo::new(
            &config(all, &was),
            &[
                ("Cargo.toml", "[workspace]\n"),
                ("src/a.rs", "one\n"),
                ("ee/Cargo.toml", "[workspace]\n"),
                ("ee/c.rs", "one\n"),
            ],
        );
        repo.branch("feat/x");
        repo.write("src/a.rs", "one\ntwo\n");
        repo.write("fearlezz.toml", &config(inputs, &own));
        repo.commit("inputs");
        let out = repo.fz(&["run", "--ci"]).stdout;
        let mut found: Vec<&str> = out.lines().filter(|l| l.starts_with("weakens ")).collect();
        found.sort_by_key(|l| l.contains("tests/ee"));
        if found != expected {
            wrong.push(format!("{what}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A project that joins one above takes its check with it, but not the levels of the tables that
/// judge what the check of the project above finds in the same code.
#[test]
fn a_lower_level_is_named_also_when_every_check_it_judged_goes_with_its_folder() {
    let config = "[check.tests]\nrun = \"true\"\neach = \"Cargo.toml\"\nstage = \"working\"\n\
                  coverage = \"lcov\"\n\
                  [check.lint]\nrun = \"true\"\neach = \"Cargo.toml\"\nstage = \"working\"\n\
                  findings = { read = \"cargo\", lints = [\"clippy\"] }\n\
                  [lints.clippy]\nunwrap_used = \"gate\"\n";
    let mut wrong = Vec::new();
    for (what, head, expected) in [
        ("the same levels", config.to_string(), &[][..]),
        (
            "untested lines are off",
            format!("{config}[lints.coverage]\nuncovered = \"off\"\n"),
            &[
                "weakens lints.coverage.uncovered: it is added at off, and without it a finding may be a gate",
            ],
        ),
        (
            "a lint is off",
            config.replace("\"gate\"", "\"off\""),
            &["weakens lints.clippy.unwrap_used: it goes from gate to off"],
        ),
    ] {
        let repo = Repo::new(
            config,
            &[
                ("ee/Cargo.toml", "[package]\nname = \"ee\"\n"),
                ("ee/c.rs", "one\n"),
            ],
        );
        repo.branch("feat/x");
        repo.write("Cargo.toml", "[workspace]\nmembers = [\"ee\"]\n");
        repo.write("fearlezz.toml", &head);
        repo.commit("join");
        let out = repo.fz(&["run", "--ci"]).stdout;
        let found: Vec<&str> = out.lines().filter(|l| l.starts_with("weakens ")).collect();
        if found != expected {
            wrong.push(format!("{what}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The check of a project that moves is held to the tables it read, and one that joins a project
/// above also to a table its check newly reads.
#[test]
fn lint_levels_are_held_when_the_only_project_of_a_check_moves() {
    let config = |lints: &str, tables: &str| {
        format!(
            "[check.lint]\nrun = \"true\"\neach = \"Cargo.toml\"\nstage = \"working\"\n\
             findings = {{ read = \"cargo\", lints = [{lints}] }}\n{tables}"
        )
    };
    let gate = "[lints.clippy]\nunwrap_used = \"gate\"\n";
    let off = "[lints.clippy]\nunwrap_used = \"off\"\n";
    let more = format!("{gate}[lints.rustc]\nunused = \"flag\"\n");
    let (one, two) = ("\"clippy\"", "\"clippy\", \"rustc\"");
    let (renamed, joined) = (("app/Cargo.toml", "ee/Cargo.toml"), ("Cargo.toml", ""));
    let newly =
        |levels: &str| format!("weakens lint/ee: its findings newly get levels from {levels}");
    let mut wrong = Vec::new();
    for (what, (new, gone), was, now, expected) in [
        (
            "renamed, a lower level",
            renamed,
            config(one, gate),
            config(one, off),
            vec!["weakens lints.clippy.unwrap_used: it goes from gate to off".to_string()],
        ),
        (
            "renamed, the first levels of a table it read",
            renamed,
            config(one, ""),
            config(one, off),
            vec![newly(
                "[lints.clippy] that may be below their own (off: unwrap_used)",
            )],
        ),
        (
            "joined, another table",
            joined,
            config(one, gate),
            config(two, &more),
            vec![newly(
                "[lints.rustc] that may be below their own (flag: unused)",
            )],
        ),
        (
            "renamed only",
            renamed,
            config(one, gate),
            config(one, gate),
            vec![],
        ),
    ] {
        let repo = Repo::new(&was, &[("ee/Cargo.toml", "[package]\nname = \"ee\"\n")]);
        repo.branch("feat/x");
        repo.write(new, "[workspace]\nmembers = [\"ee\"]\n");
        if !gone.is_empty() {
            std::fs::remove_file(repo.path(gone)).unwrap();
        }
        repo.write("fearlezz.toml", &now);
        repo.commit("move");
        let out = repo.fz(&["run", "--ci"]).stdout;
        let found: Vec<&str> = out.lines().filter(|l| l.starts_with("weakens ")).collect();
        if found != expected {
            wrong.push(format!("{what}: {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The check of a project that is removed is not held against another project's check, one that
/// was there or one that comes in the same change, which reads more tables than it did.
#[test]
fn a_removed_projects_check_is_not_compared_with_another_projects() {
    let own = "[check.\"lint/ee\"]\nfindings = { read = \"cargo\", lints = [\"clippy\"] }\n";
    let config = |own: &str| {
        format!(
            "[check.lint]\nrun = '''echo '{{\"reason\":\"build-finished\"}}' '''\neach = \"Cargo.toml\"\nstage = \"working\"\n\
             findings = {{ read = \"cargo\", lints = [\"clippy\", \"rustc\"] }}\n{own}\
             [lints.clippy]\nunwrap_used = \"gate\"\n[lints.rustc]\nunused = \"flag\"\n"
        )
    };
    for comes in [false, true] {
        let repo = Repo::new(
            &config(own),
            &[
                ("Cargo.toml", "[workspace]\n"),
                ("ee/Cargo.toml", "[workspace]\n"),
            ],
        );
        repo.branch("feat/x");
        repo.write("fearlezz.toml", &config(""));
        std::fs::remove_file(repo.path("ee/Cargo.toml")).unwrap();
        if comes {
            repo.write("tools/Cargo.toml", "[workspace]\n");
        }
        repo.commit("remove");
        let out = repo.fz(&["run", "--ci"]).stdout;
        assert!(out.contains("passed lint"), "{comes}: {out}");
        assert!(!out.contains("weakens"), "{comes}: {out}");
    }
}

#[test]
fn code_that_newly_needs_no_proof_is_named_once() {
    let out = ci_after(|c| {
        format!("no_proof = [\"src/b.rb\"]\n{c}").replace("inputs = [\"src/**\"]\n", "")
    });
    assert!(!out.ok, "{}", out.stdout);
    let named = out.stdout.lines().filter(|l| l.starts_with("weakens "));
    assert_eq!(named.count(), 1, "{}", out.stdout);
}

#[test]
fn ci_shows_what_was_measured() {
    let repo = Repo::new(LCOV, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    repo.write("src/a.txt", &format!("{OLD}four\nmiss one\nmiss two\n"));
    repo.commit("feat: more");
    let out = repo.fz(&["run", "--ci"]);
    assert!(
        out.stdout
            .contains("  1 test  coverage 50%, 1 of 3 changed lines  "),
        "{}",
        out.stdout
    );
}

#[test]
fn naming_test_files_for_the_first_time_weakens_coverage() {
    let repo = Repo::new(LCOV, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &config.replace(
            "coverage = \"lcov\"",
            "coverage = \"lcov\"\ntest_files = [\"src/**\"]",
        ),
    );
    repo.commit("name test files");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it names other test files"),
        "{}",
        out.stdout
    );
}

#[test]
fn naming_other_test_files_runs_the_check_again() {
    let repo = feature(LCOV, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}four\n"));
    assert!(repo.fz(&["run", "tests"]).ok);
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &config.replace(
            "coverage = \"lcov\"",
            "coverage = \"lcov\"\ntest_files = [\"src/*_test.txt\"]",
        ),
    );
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.stdout.contains("1 reused"), "{}", out.stdout);
}

#[test]
fn a_target_without_a_reader_says_to_name_one() {
    let config = LCOV.replace("coverage = \"lcov\"", "coverage = { target = 70 }");
    let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stderr
            .contains("names no reader; write read = \"lcov\""),
        "{}",
        out.stderr
    );
}

/// Go marks every line of a block, comments and blank lines too.
#[test]
fn a_go_block_does_not_flag_its_comments_or_blank_lines() {
    let config = r#"
[check.go-test]
run = '''
printf 'mode: set\nexample.com/m/a.go:3.11,8.2 2 0\n' > "$FEARLEZZ_OUT/cover.out"
echo "--- PASS: TestA"
'''
stage = "working"
tests = { count = '(?m)^\s*--- (?:PASS|FAIL):' }
coverage = "go"

[lints.coverage]
uncovered = "flag"
"#;
    let repo = feature(
        config,
        &[
            ("go.mod", "module example.com/m\n"),
            ("a.go", "package a\n"),
        ],
    );
    repo.write(
        "a.go",
        "package a\n\nfunc A() {\n\t// why\n\n\ta()\n\tb()\n}\n",
    );
    let out = repo.fz(&["run", "go-test"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("flag a.go:3  uncovered  changed lines 3 to 8 ran in no test"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("tests 0 of its 4 lines"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_jacoco_file_is_not_matched_by_name_to_another_package() {
    // The report also names a file the repository has, so it is read at all.
    let config = JACOCO.replace(
        "  </package>\n</report>",
        "  </package>\n  <package name=\"util\">\n    <sourcefile name=\"Bar.kt\">\n      \
         <line nr=\"1\" mi=\"0\" ci=\"1\" mb=\"0\" cb=\"0\"/>\n    </sourcefile>\n  \
         </package>\n</report>",
    );
    let file = "app/src/main/kotlin/util/Foo.kt";
    let repo = feature(
        &config,
        &[
            (file, "package util\n\n"),
            ("app/src/main/kotlin/util/Bar.kt", "package util\n"),
        ],
    );
    repo.write(
        file,
        "package util\n\nfun a() = 1\nfun b() = 2\nfun c() = 3\n",
    );
    let out = repo.fz(&["run", "gradle-test"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("uncovered"), "{}", out.stdout);
}

/// A JaCoCo file the repository does not keep (generated code) counts toward nothing, as it
/// does in an lcov report.
#[test]
fn a_jacoco_file_the_repository_does_not_keep_counts_toward_nothing() {
    let config = JACOCO.replace(
        "  </package>\n</report>",
        "  </package>\n  <package name=\"com/x/gen\">\n    <sourcefile name=\"Gen.kt\">\n      \
         <line nr=\"1\" mi=\"5\" ci=\"0\" mb=\"0\" cb=\"0\"/>\n      \
         <line nr=\"2\" mi=\"5\" ci=\"0\" mb=\"0\" cb=\"0\"/>\n      \
         <line nr=\"3\" mi=\"5\" ci=\"0\" mb=\"0\" cb=\"0\"/>\n    </sourcefile>\n  \
         </package>\n</report>",
    );
    let file = "app/src/main/kotlin/com/x/Foo.kt";
    let repo = Repo::new(&config, &[(file, "package com.x\n\n")]);
    repo.branch("feat/x");
    repo.write(
        file,
        "package com.x\n\nfun a() = 1\nfun b() = 2\nfun c() = 3\n",
    );
    repo.commit("feat: foo");
    let out = repo.fz(&["run", "--ci"]);
    assert!(
        out.stdout.contains("coverage 66%, 2 of 3 changed lines"),
        "{}",
        out.stdout
    );
}

/// A JaCoCo file that is no single file of the repository counts toward nothing, and the
/// check's log says which, so a report naming files from elsewhere is not lost unseen.
#[test]
fn a_jacoco_file_no_repository_file_is_named_in_the_log() {
    let config = JACOCO.replace(
        "  </package>\n</report>",
        "  </package>\n  <package name=\"com/x/gen\">\n    <sourcefile name=\"Gen.kt\">\n      \
         <line nr=\"1\" mi=\"5\" ci=\"0\" mb=\"0\" cb=\"0\"/>\n    </sourcefile>\n  \
         </package>\n</report>",
    );
    let file = "app/src/main/kotlin/com/x/Foo.kt";
    let repo = feature(&config, &[(file, "package com.x\n\n")]);
    repo.write(
        file,
        "package com.x\n\nfun a() = 1\nfun b() = 2\nfun c() = 3\n",
    );
    let out = repo.fz(&["run", "gradle-test"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let logs = logs(&repo.path(".git/fearlezz/results"));
    assert!(
        logs.contains(
            "coverage: the jacoco report names com/x/gen/Gen.kt, which is no single file of the \
             repository's code, so it counts toward nothing"
        ),
        "{logs}"
    );
}

/// Every check log stored below `dir`, one after another.
fn logs(dir: &std::path::Path) -> String {
    let mut text = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            text.push_str(&logs(&path));
        } else if path.file_name().is_some_and(|n| n == "output.log") {
            text.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
        }
    }
    text
}

/// When git cannot list the project's files, nothing would count, so coverage would pass
/// unmeasured; the check fails instead.
#[test]
fn coverage_fails_when_git_cannot_list_the_files() {
    let config = flagged().replace(
        "test ! -e src/fail\n",
        "test ! -e src/fail\n[ -e src/break ] && echo broken > \"$(git rev-parse --git-dir)/index\"\ntrue\n",
    );
    let repo = feature(&config, &[("src/a.txt", OLD)]);
    repo.write("src/a.txt", &format!("{OLD}miss one\n"));
    repo.write("src/break", "");
    let out = repo.fz(&["run", "tests"]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        format!("{}{}", out.stdout, out.stderr).contains("could not list the repository's files"),
        "{}\n{}",
        out.stdout,
        out.stderr
    );
}

/// A file another check's `generates` names, from that check's folder, is proven by the check
/// that writes it, not by tests: its untested lines are no finding, though the tests read it.
#[test]
fn files_a_check_generates_are_never_measured() {
    let config = format!(
        "{}\n[check.bridge]\nrun = \"true\"\nstage = \"working\"\ndir = \"app\"\n\
         generates = [\"gen/**\"]\n",
        flagged()
            .replace("for f in src/*.txt;", "for f in src/*.txt app/gen/*.txt;")
            .replace("inputs = [\"src/**\"]", "inputs = [\"src/**\", \"app/**\"]")
    );
    let repo = feature(
        &config,
        &[("src/a.txt", OLD), ("app/gen/bridge.txt", "one\n")],
    );
    repo.write("src/a.txt", &format!("{OLD}miss one\n"));
    repo.write("app/gen/bridge.txt", "one\nmiss generated\n");
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("flag src/a.txt:4  uncovered  this changed line ran in no test"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("app/gen/bridge.txt"), "{}", out.stdout);
}

/// A runner that leaves `src/report` as its coverage report `file`, read by `coverage`.
fn leaves(coverage: &str, file: &str, report: &str) -> Repo {
    let config = format!(
        r#"
[check.tests]
run = "cp src/report $FEARLEZZ_OUT/{file}"
stage = "working"
coverage = {coverage}
"#
    );
    let files = [
        ("src/report", report),
        ("src/a.txt", "one\n"),
        ("go.mod", "module m\n"),
    ];
    let repo = feature(&config, &files);
    repo.write("src/a.txt", "one\ntwo\n");
    repo
}

/// The same, where `reader` finds its report by itself.
fn leaves_for(reader: &str, report: &str) -> Repo {
    let file = match reader {
        "lcov" => "lcov.info",
        "go" => "cover.out",
        _ => "jacoco.xml",
    };
    leaves(&format!("\"{reader}\""), file, report)
}

/// What nobody could read may be lines no test ran, so it never counts as covered.
#[test]
fn a_coverage_report_that_breaks_off_or_is_another_format_fails_the_check() {
    let unsaid = r#"<report name="a"><package name="x"><sourcefile name="A.kt"><line nr="1" mi="" ci="2"/></sourcefile></package></report>"#;
    for (reader, report, said) in [
        ("lcov", "SF:src/a.txt\nDA:1,3\n", "end_of_record"),
        ("lcov", "SF:src/a.txt\nDA:1\nend_of_record\n", "`DA:1`"),
        ("lcov", "TN:\nDA:1,0\nend_of_record\n", "`DA:1,0`"),
        (
            "lcov",
            "SF:src/a.txt\nDA:1,3\nend_of_record\nSF",
            "nobody can read: `SF`",
        ),
        ("lcov", "Error: no coverage data\n", "no lcov report"),
        (
            "jacoco",
            "<?xml version=\"1.0\"?>",
            "breaks off before its first",
        ),
        (
            "go",
            "mode: set\nm/src/a.txt:1.1,2.4 1",
            "`m/src/a.txt:1.1,2.4 1`",
        ),
        ("go", "<html></html>\n", "no go report"),
        (
            "jacoco",
            r#"<report name="a"><package name="x"><sourcefile name="A.kt">"#,
            "</report>",
        ),
        ("jacoco", "", "no jacoco report"),
        ("jacoco", r#"<coverage line-rate="1"/>"#, "no jacoco report"),
        ("jacoco", unsaid, "<line>"),
    ] {
        let repo = leaves_for(reader, report);
        let out = repo.fz(&["run", "tests"]);
        assert!(!out.ok, "{report}: {}", out.stdout);
        assert!(out.stdout.contains(said), "{report}: {}", out.stdout);
        let ci = repo.fz(&["run", "--ci"]);
        assert!(!ci.stdout.contains("coverage 100%"), "{}", ci.stdout);
    }
}

/// A report in another encoding may name files nobody can find, so it is no proof, alone or beside
/// a whole one. The mark some tools begin a file with is UTF-8, and a binary file is no report.
#[test]
fn a_coverage_report_that_is_not_utf8_fails_the_check() {
    let reports: [(&str, &str, &[u8]); 3] = [
        (
            "lcov",
            "TN:\nSF:src/a.txt\nDA:1,3\nDA:2,1\nend_of_record\n",
            b"TN:\nSF:src/caf\xe9.txt\nDA:1,0\nend_of_record\n",
        ),
        (
            "go",
            "mode: set\nm/src/a.txt:1.1,2.4 1 1\n",
            b"mode: set\nm/src/caf\xe9.go:1.1,2.4 1 0\n",
        ),
        (
            "jacoco",
            r#"<report name="a"/>"#,
            b"<report name=\"caf\xe9\"/>",
        ),
    ];
    for (reader, whole, bad) in reports {
        let marked = [b"\xef\xbb\xbf", whole.as_bytes()].concat();
        let both = [whole.as_bytes(), bad].concat();
        let alone = if reader == "jacoco" { bad } else { &both };
        let binary: &[u8] = b"\x89PNG\x00\xff<x";
        for (first, second, passes) in [
            (alone, None, false),
            (whole.as_bytes(), Some(bad), false),
            (&marked, None, true),
            (whole.as_bytes(), Some(binary), true),
        ] {
            // Printed byte by byte, since the config and the change are text.
            let print = |bytes: &[u8], file: &str| {
                let octal = bytes
                    .iter()
                    .fold(String::new(), |said, b| said + &format!("\\{b:03o}"));
                format!("printf '{octal}' > $FEARLEZZ_OUT/{file}\n")
            };
            let steps =
                print(first, "report") + &second.map_or(String::new(), |b| print(b, "report2"));
            let glob = format!("{{ {reader} = \"$FEARLEZZ_OUT/report*\" }}");
            let repo = leaves(&glob, "report", "");
            let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
            let config = config.replace(
                "\"cp src/report $FEARLEZZ_OUT/report\"",
                &format!("'''\n{steps}'''"),
            );
            assert!(config.contains("printf"), "{config}");
            repo.write("fearlezz.toml", &config);
            let out = repo.fz(&["run", "tests"]);
            let what = format!("{reader} {second:?}: {}\n{}", out.stdout, out.stderr);
            assert_eq!(out.ok, passes, "{what}");
            assert_eq!(out.stdout.contains("is not UTF-8"), !passes, "{what}");
        }
    }
}

/// Files a change newly calls generated leave the share and are named to an admin, and a report
/// that broke off, also inside such a file, still fails the check and measures nothing.
#[test]
fn a_broken_report_fails_also_where_a_change_takes_files_out_of_it() {
    let config = "[check.tests]\nrun = \"sh report.sh > $FEARLEZZ_OUT/lcov.info\"\n\
                  stage = \"working\"\ncoverage = \"lcov\"\n";
    let code = r"SF:src/a.rb\nDA:1,1\nDA:2,1\nend_of_record\n";
    let missed = r"SF:src/a.rb\nDA:1,1\nDA:2,0\nend_of_record\n";
    let generated = r"SF:src/gen/c.rb\nDA:1,0\nDA:2,0\n";
    for (report, broken) in [
        (format!(r"{code}{generated}end_of_record\n"), None),
        (format!("{missed}{generated}"), Some("end_of_record")),
        (
            format!(r"{missed}{generated}end_of_record\nSF:src/gen/caf\351.rb\nend_of_record\n"),
            Some("is not UTF-8"),
        ),
    ] {
        let files = [("src/a.rb", "one\n"), ("src/gen/c.rb", "one\n")];
        let repo = Repo::new(config, &[files[0], files[1], ("report.sh", "true\n")]);
        repo.branch("feat/x");
        for (file, _) in files {
            repo.write(file, "one\ntwo\n");
        }
        repo.write("report.sh", &format!("printf '{report}'\n"));
        repo.write(
            "fearlezz.toml",
            &format!("{GENERATOR}generates = [\"src/gen/**\"]\n{config}"),
        );
        repo.commit("generate");
        let out = repo.fz(&["run", "--ci"]);
        let said = &out.stdout;
        assert!(!out.ok, "{report}: {said}");
        let lost = "its coverage no longer counts src/gen/c.rb, which gen says it generates";
        assert!(said.contains(lost), "{report}: {said}");
        assert!(!said.contains("uncovered"), "{report}: {said}");
        let share = "coverage 100%, 1 of 1 changed lines";
        assert_eq!(said.contains(share), broken.is_none(), "{report}: {said}");
        if let Some(why) = broken {
            assert!(said.contains("failed tests"), "{report}: {said}");
            assert!(said.contains(why), "{report}: {said}");
            assert!(!said.contains(" changed lines"), "{report}: {said}");
        }
    }
}

/// What was read of a broken report is no share of the project, whatever failed the check.
#[test]
fn a_failed_test_run_with_a_broken_coverage_report_gives_no_share() {
    let repo = leaves_for("lcov", "Error: no coverage data\n");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let steps = config.replace("run = \"cp", "run = \"trap 'exit 1' EXIT; cp");
    repo.write("fearlezz.toml", &steps);
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.stdout.contains("failed tests"), "{}", out.stdout);
    assert!(!out.stdout.contains("coverage 100%"), "{}", out.stdout);
}

/// A runner that measured nothing says so in its own format, and that is no broken report.
#[test]
fn a_whole_coverage_report_with_nothing_measured_passes() {
    let full = "TN:\nSF:src/a.txt\nFNF:0\nDA:1,3,c2hh\nDA:2,1.0\nLF:2\nend_of_record\n";
    let session = r#"<?xml version="1.0"?><report name="a"><sessioninfo id="s" start="1" dump="2"/></report>"#;
    for (reader, report) in [
        ("lcov", ""),
        ("lcov", "TN:\n"),
        ("lcov", full),
        ("go", ""),
        ("go", "mode: atomic\n"),
        ("jacoco", r#"<report name="a"/>"#),
        ("jacoco", session),
    ] {
        let repo = leaves_for(reader, report);
        let out = repo.fz(&["run", "tests"]);
        assert!(out.ok, "{report}: {}\n{}", out.stdout, out.stderr);
    }
    // A glob may match files of another kind beside the report, such as the run's log.
    let repo = leaves("{ lcov = \"$FEARLEZZ_OUT/*\" }", "lcov.info", full);
    let out = repo.fz(&["run", "tests"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

/// A pass an older Fearlezz kept may stand on such a report, on the same inputs.
#[test]
fn a_stored_pass_with_coverage_from_an_older_fearlezz_runs_once_more() {
    let repo = leaves_for("lcov", "SF:src/a.txt\nDA:2,1\nend_of_record\n");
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
    assert!(!reused());
    assert!(reused());
    // What changed since is how JUnit reports are read.
    edit_stored(&repo, |r| r["readers"] = 1.into());
    assert!(reused());
}
