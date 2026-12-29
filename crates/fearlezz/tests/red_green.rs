//! Red before green: CI runs a check on the base commit with the change's test files laid
//! over it, to show those tests fail without the change. A fix whose tests pass there too
//! proves nothing about the fix, so a `fix:` commit is held to it.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;

/// Every shell script in `tests/` must pass. The test files are `tests/**`.
const CHECKS: &str = r#"
[check.tests]
run = "for t in tests/*.sh; do sh \"$t\" || exit 1; done"
stage = "working"
inputs = ["src/**", "tests/**"]
test_files = ["tests/**"]
"#;

/// A repository whose `src/value` is 1, with one old test that passes either way.
fn repo() -> Repo {
    let repo = Repo::new(
        CHECKS,
        &[
            (".gitignore", ".runs/\n"),
            ("src/value", "1\n"),
            ("tests/old.sh", "test -e src/value\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo
}

/// `src/value` becomes 2, with a new test file and a commit message.
fn change(repo: &Repo, test: &str, message: &str) {
    repo.write("src/value", "2\n");
    repo.write("tests/new.sh", test);
    repo.commit(message);
}

/// A test that shows the change: it fails while the value is 1.
const SHOWS_IT: &str = "test \"$(cat src/value)\" = 2\n";
/// A test that passes on the base commit too.
const PASSES_ANYWAY: &str = "test -e src/value\n";

/// `fearlezz run --ci`, and the job summary it wrote.
fn ci(repo: &Repo) -> (common::Output, String) {
    let path = repo.path(".runs/summary.md");
    // The summary is appended to, as on GitHub; each run here reads its own.
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    let out = repo.fz_env(
        &["run", "--ci"],
        &[("GITHUB_STEP_SUMMARY", path.to_str().unwrap())],
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{}", out.stdout));
    (out, text)
}

#[test]
fn a_fix_whose_new_test_fails_on_the_base_commit_is_red_before_green() {
    let repo = repo();
    change(&repo, SHOWS_IT, "fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("red before green tests: tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
    assert!(text.contains("**Proven**"), "{text}");
    assert!(
        text.contains("Red before green: `tests` fails on the base commit"),
        "{text}"
    );
}

#[test]
fn inputs_that_leave_the_tests_out_still_run_red_before_green() {
    let repo = Repo::new(
        &CHECKS.replace(
            r#"inputs = ["src/**", "tests/**"]"#,
            r#"inputs = ["src/**"]"#,
        ),
        &[
            (".gitignore", ".runs/\n"),
            ("src/value", "1\n"),
            ("tests/old.sh", "test -e src/value\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let (out, _) = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("not red before green tests"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_check_in_a_folder_takes_only_the_test_files_in_that_folder() {
    // Like the proof host's tests in `ee/`: a check of its own folder that reads code the
    // root shares, with test files at any depth.
    let checks = format!(
        "{CHECKS}\n[check.sub]\nrun = \"for t in tests/*.sh; do sh \\\"$t\\\" || exit 1; done\"\n\
         dir = \"sub\"\nstage = \"working\"\ninputs = [\"sub/**\", \"src/**\"]\n\
         test_files = [\"**/tests/**\"]\n"
    );
    let repo = Repo::new(
        &checks,
        &[
            (".gitignore", ".runs/\n"),
            ("src/value", "1\n"),
            ("tests/old.sh", "test -e src/value\n"),
            ("sub/tests/old.sh", "test -e ../src/value\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    change(&repo, SHOWS_IT, "fix: the value is two");
    let (out, _) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("red before green tests: tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("red before green sub"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_fix_whose_new_test_passes_on_the_base_commit_is_not_proven() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(
            "not red before green tests: tests/new.sh passes on the base commit too, so it \
             does not show the fix"
        ),
        "{}",
        out.stdout
    );
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(
        text.contains("| the tests of `tests` do not show the fix |"),
        "{text}"
    );
}

#[test]
fn a_feature_whose_new_test_passes_on_the_base_commit_is_only_shown() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "feat: a second value");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("not red before green tests"),
        "{}",
        out.stdout
    );
    assert!(text.contains("**Proven**"), "{text}");
}

#[test]
fn a_change_without_test_files_runs_nothing_on_the_base_commit() {
    let repo = repo();
    repo.write("src/value", "2\n");
    repo.commit("fix: the value is two");
    let (out, _) = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("red before green"), "{}", out.stdout);
}

#[test]
fn the_pull_request_title_decides_whether_it_is_a_fix() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "a plain sentence");
    let event = repo.path(".runs/event.json");
    std::fs::write(
        &event,
        r#"{"pull_request": {"title": "fix: the value is two"}}"#,
    )
    .unwrap();
    let out = repo.fz_env(
        &["run", "--ci"],
        &[("GITHUB_EVENT_PATH", event.to_str().unwrap())],
    );
    assert!(!out.ok, "{}", out.stdout);
}

#[test]
fn in_ci_a_feature_title_wins_over_a_fix_commit() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "fix: review comments");
    let event = repo.path(".runs/event.json");
    std::fs::write(
        &event,
        r#"{"pull_request": {"title": "feat: a second value"}}"#,
    )
    .unwrap();
    let out = repo.fz_env(
        &["run", "--ci"],
        &[("GITHUB_EVENT_PATH", event.to_str().unwrap())],
    );
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("not red before green tests"),
        "{}",
        out.stdout
    );
}

#[test]
fn changing_which_files_are_tests_weakens_the_proof() {
    let repo = repo();
    repo.write(
        "fearlezz.toml",
        &format!(
            "{}\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
            CHECKS.replace(
                "test_files = [\"tests/**\"]",
                "test_files = [\"tests/none/**\"]"
            )
        ),
    );
    repo.commit("config");
    let (out, text) = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("it names other test files"), "{text}");
}

// Naming the tests

/// The same tests, through a stand in runner that writes a JUnit report with one case per
/// script, and first "builds": every file a script names on a `# needs` line must exist. A
/// script that exits 3 failed, then passed on the runner's rerun.
const JUNIT: &str = r#"
[check.tests]
run = '''
for t in tests/*.sh; do
  for need in $(sed -n 's/^# needs //p' "$t"); do test -e "$need" || exit 1; done
done
r=0
{
  echo '<testsuite>'
  for t in tests/*.sh; do
    sh "$t"; c=$?
    if [ "$c" = 0 ]; then echo "<testcase classname=\"$t\" name=\"works\"/>"
    elif [ "$c" = 3 ]; then echo "<testcase classname=\"$t\" name=\"works\"><flakyFailure/></testcase>"
    else r=1; echo "<testcase classname=\"$t\" name=\"works\"><failure/></testcase>"; fi
  done
  echo '</testsuite>'
} > "$FEARLEZZ_OUT/junit.xml"
exit $r
'''
stage = "working"
inputs = ["src/**", "tests/**"]
test_files = ["tests/**"]
tests = "junit"
"#;

/// Like `repo`, with the JUnit runner.
fn junit_repo() -> Repo {
    let repo = Repo::new(
        JUNIT,
        &[
            (".gitignore", ".runs/\n"),
            ("src/value", "1\n"),
            ("tests/old.sh", "test -e src/value\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo
}

#[test]
fn a_junit_check_names_the_tests_that_fail_on_the_base_commit() {
    let repo = junit_repo();
    change(&repo, SHOWS_IT, "fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("red before green tests: tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains("  failed on the base, passed here: tests/new.sh::works\n"),
        "{}",
        out.stdout
    );
    assert!(text.contains("`tests/new.sh::works`"), "{text}");
}

#[test]
fn a_junit_check_names_the_new_tests_that_pass_on_both() {
    let repo = junit_repo();
    change(&repo, PASSES_ANYWAY, "feat: a second value");
    let (out, _) = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("  passed on both: tests/new.sh::works\n"),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("tests/old.sh::works"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_test_that_passes_only_on_a_rerun_on_the_base_commit_is_not_red() {
    let repo = junit_repo();
    change(
        &repo,
        "test \"$(cat src/value)\" = 2 || exit 3\n",
        "fix: the value is two",
    );
    let (out, _) = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("not red before green tests"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_test_that_does_not_build_on_the_base_commit_counts_as_red_and_says_so() {
    let repo = junit_repo();
    repo.write("src/helper", "\n");
    change(
        &repo,
        "# needs src/helper\ntest -e src/helper\n",
        "fix: add the helper",
    );
    let (out, _) = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(
            "red before green tests: tests/new.sh does not build on the base commit, which \
             counts as failing, and passes here"
        ),
        "{}",
        out.stdout
    );
}

const NOT_SHOWN: &str = "What this proof does not show";

#[test]
fn a_fix_whose_test_does_not_build_on_the_base_commit_is_told_as_weak() {
    // A feature's tests often call what only the feature adds, so there it says nothing.
    for (message, told) in [
        ("fix: add the helper", true),
        ("feat: add the helper", false),
    ] {
        let repo = junit_repo();
        repo.write("src/helper", "\n");
        change(&repo, "# needs src/helper\ntest -e src/helper\n", message);
        let (out, text) = ci(&repo);
        assert!(out.ok, "{}", out.stdout);
        assert!(text.contains("**Proven**"), "{text}");
        for said in [&out.stdout, &text] {
            assert_eq!(said.contains(NOT_SHOWN), told, "{said}");
            assert_eq!(said.contains("no test shows the fix"), told, "{said}");
        }
    }
}

#[test]
fn a_claim_another_check_could_still_show_is_not_called_unshown() {
    let feature = "feat: a second value";
    // The check that fails may hold the test that shows it.
    let failing = two_checks();
    change(&failing, "false\n", feature);
    let (out, text) = ci(&failing);
    assert!(!out.ok, "{}", out.stdout);
    assert!(!text.contains(NOT_SHOWN), "{text}");
    // A run of one check says nothing of the other.
    let one = two_checks();
    change(&one, SHOWS_IT, feature);
    let mut only = FINAL.to_vec();
    only.push("skips");
    let out = one.fz(&only);
    assert!(
        out.stdout.contains("not red before green skips"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains(NOT_SHOWN), "{}", out.stdout);
    // A base that already fails hides what the new test shows there.
    let broken = repo();
    break_the_base(&broken);
    change(&broken, SHOWS_IT, feature);
    let (out, text) = ci(&broken);
    assert!(out.ok, "{}", out.stdout);
    assert!(!text.contains(NOT_SHOWN), "{text}");
    assert!(
        text.contains("Red before green shows nothing for `tests`"),
        "{text}"
    );
    // The base has no such check, so nothing says what its tests show there.
    let new = repo();
    let config = std::fs::read_to_string(new.path("fearlezz.toml")).unwrap();
    let more =
        "\n[check.more]\nrun = \"sh more/t.sh\"\nstage = \"working\"\ntest_files = [\"more/**\"]\n";
    new.write("fearlezz.toml", &format!("{config}{more}"));
    new.write("more/t.sh", "true\n");
    change(&new, PASSES_ANYWAY, feature);
    let (out, text) = ci(&new);
    assert!(out.ok, "{}", out.stdout);
    assert!(!text.contains(NOT_SHOWN), "{text}");
}

#[test]
fn a_feature_whose_tests_pass_without_it_is_told_and_other_work_is_not() {
    let told = |message: &str| {
        let repo = repo();
        change(&repo, PASSES_ANYWAY, message);
        let (out, text) = ci(&repo);
        assert!(out.ok, "{}", out.stdout);
        assert_eq!(out.stdout.contains(NOT_SHOWN), text.contains(NOT_SHOWN));
        text.contains(NOT_SHOWN)
    };
    assert!(told("feat: a second value"));
    // Nothing should fail without a refactoring.
    assert!(!told("refactor: move the value"));
    assert!(!told("move the value"));
}

#[test]
fn a_change_a_test_shows_leaves_nothing_unshown() {
    for message in ["fix: the value is two", "feat: the value is two"] {
        let repo = repo();
        change(&repo, SHOWS_IT, message);
        let (out, text) = ci(&repo);
        assert!(out.ok, "{}", out.stdout);
        assert!(!text.contains(NOT_SHOWN), "{text}");
        assert!(!out.stdout.contains(NOT_SHOWN), "{}", out.stdout);
    }
}

/// A project with a shell test, a Rust file with its tests inside, a text its app renders and
/// a generated file, on a branch with nothing changed yet.
fn project() -> Repo {
    let checks = format!(
        "no_proof = [\"docs/**\"]\n{}\n[check.render]\nrun = \"sh src/app.sh > \\\"$FEARLEZZ_OUT/app.txt\\\"\"\n\
         stage = \"working\"\ntexts = \"app.txt\"\n\n[check.gen]\nrun = \"cp src/kinds gen/kinds.sh\"\n\
         stage = \"working\"\ngenerates = [\"gen/**\"]\n",
        CHECKS.replace("inputs = [\"src/**\", \"tests/**\"]\n", "")
    );
    let repo = Repo::new(
        &checks,
        &[
            (".gitignore", ".runs/\n"),
            ("src/app.sh", "echo one\n"),
            ("src/quiet.sh", "# Says nothing.\ntrue\ntrue\n"),
            ("src/tool2.sh", "true\n"),
            ("src/kinds", "true\n"),
            ("gen/kinds.sh", "true\n"),
            ("src/lib.rs", LIB),
            ("src/tool.py", "print(1)\n"),
            ("docs/help.sh", "true\n"),
            ("deploy.yaml", "a: 1\n"),
            ("tests/old.sh", "test -e src/app.sh\n"),
            // Data a test reads says nothing of the language tests are written in.
            ("tests/fixtures/sample.py", "print(1)\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo
}

const LIB: &str = "pub fn one() -> u8 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn one() {}\n}\n";

#[test]
fn a_fix_or_feature_without_a_test_is_told_and_passes() {
    for (message, path, code, what) in [
        (
            "fix: more",
            "src/more.sh",
            "true\n",
            "no test shows the fix",
        ),
        (
            "feat: a second value",
            "src/quiet.sh",
            "true\ntrue\nsleep 0\n",
            "no test shows the new behavior",
        ),
        // Its tests inside are not what changed.
        (
            "fix: it is two",
            "src/lib.rs",
            &LIB.replace("    1\n", "    2\n"),
            "no test shows the fix",
        ),
        // Code below the tests inside is still code.
        (
            "fix: it is two",
            "src/lib.rs",
            &format!("{LIB}\npub fn two() -> u8 {{\n    2\n}}\n"),
            "no test shows the fix",
        ),
        // The project's Rust tests are all inside its source files, and this one has none.
        (
            "feat: three",
            "src/three.rs",
            "pub fn three() -> u8 {\n    3\n}\n",
            "no test shows the new behavior",
        ),
    ] {
        let repo = project();
        repo.write(path, code);
        repo.commit(message);
        let (out, text) = ci(&repo);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert!(text.contains("**Proven**"), "{text}");
        for said in [&out.stdout, &text] {
            assert!(said.contains(NOT_SHOWN), "{message}: {said}");
            assert!(said.contains(what), "{message}: {said}");
            assert!(said.contains("the change touches no test"), "{said}");
            assert!(said.contains(&format!("changes `{path}`")), "{said}");
        }
    }
}

#[test]
fn a_change_that_needs_no_test_is_not_told_to_add_one() {
    let inside = LIB
        .replace("    1\n", "    2\n")
        .replace("fn one() {}", "fn one() { assert_eq!(super::one(), 2); }");
    for (why, message, path, code) in [
        (
            "a test inside its Rust file",
            "fix: a",
            "src/lib.rs",
            inside.as_str(),
        ),
        ("docs only", "fix: a", "docs/help.sh", "false\n"),
        (
            "the text it renders shows it",
            "feat: a",
            "src/app.sh",
            "echo two\n",
        ),
        (
            "comments only",
            "fix: a",
            "src/quiet.sh",
            "# Says nothing at all.\ntrue\ntrue\n",
        ),
        (
            "only takes lines away",
            "fix: a",
            "src/quiet.sh",
            "# Says nothing.\ntrue\n",
        ),
        ("config", "fix: a", "deploy.yaml", "a: 2\n"),
        (
            "no test in its language",
            "fix: a",
            "src/tool.py",
            "print(2)\n",
        ),
        (
            "no fix or feature",
            "refactor: a",
            "src/quiet.sh",
            "true\n:\n",
        ),
        (
            "a new test",
            "feat: a",
            "tests/new.sh",
            "test -e src/app.sh.new\n",
        ),
    ] {
        let repo = project();
        repo.write(path, code);
        if path == "tests/new.sh" {
            repo.write("src/app.sh.new", "\n");
            repo.write("src/more.sh", "true\n");
        }
        repo.commit(message);
        let (out, text) = ci(&repo);
        assert!(out.ok, "{why}: {}\n{}", out.stdout, out.stderr);
        assert!(!text.contains(NOT_SHOWN), "{why}: {text}");
        assert!(!out.stdout.contains(NOT_SHOWN), "{why}: {}", out.stdout);
    }
    let generated = project();
    generated.write("src/kinds", "true\n:\n");
    generated.write("gen/kinds.sh", "true\n:\n");
    generated.commit("feat: a");
    let (out, text) = ci(&generated);
    assert!(out.ok, "{}", out.stdout);
    assert!(!text.contains(NOT_SHOWN), "generated: {text}");
    // Tests no check names in its test_files.
    for test in [
        "e2e/menu.look.ts",
        "web/menu.spec.ts",
        "integration_test/app_test.dart",
        "app/src/androidTest/java/Menu.kt",
        "AppUITests/Login.swift",
        "Sources/LoginTests.swift",
        "src/snapshots/menu.snap",
        "pkg/testdata/menu.golden",
        "web/menu-test.js",
    ] {
        let named = project();
        named.write("src/more.sh", "true\n");
        named.write(test, "x\n");
        named.commit("feat: a");
        let (out, text) = ci(&named);
        assert!(out.ok, "{}", out.stdout);
        assert!(!text.contains(NOT_SHOWN), "{test}: {text}");
    }
    // Nothing in the file is other than before.
    let same = project();
    same.git(&["mv", "src/quiet.sh", "src/silent.sh"]);
    same.git(&["update-index", "--chmod=+x", "src/tool2.sh"]);
    same.git(&["commit", "-qm", "fix: a"]);
    same.git(&["reset", "-q", "--hard"]);
    let (out, text) = ci(&same);
    assert!(out.ok, "{}", out.stdout);
    assert!(!text.contains(NOT_SHOWN), "moved: {text}");
    // One project has tests, and the change is in another that has none.
    let nested = Repo::new(
        "[check.tests]\nrun = \"true\"\nstage = \"working\"\neach = \"project.txt\"\n\
         test_files = [\"**/tests/**\"]\n",
        &[
            (".gitignore", ".runs/\n"),
            ("one/project.txt", "\n"),
            ("one/tests/old.sh", "true\n"),
            ("two/project.txt", "\n"),
        ],
    );
    std::fs::create_dir_all(nested.path(".runs")).unwrap();
    nested.branch("change");
    nested.write("two/tool.sh", "true\n");
    nested.commit("feat: a");
    let (out, text) = ci(&nested);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!text.contains(NOT_SHOWN), "nested: {text}");
    // The only tests are of another folder.
    let elsewhere = Repo::new(
        &CHECKS
            .replace("inputs = [\"src/**\", \"tests/**\"]", "dir = \"sub\"")
            .replace("tests/**", "**/tests/**"),
        &[(".gitignore", ".runs/\n"), ("sub/tests/old.sh", "true\n")],
    );
    std::fs::create_dir_all(elsewhere.path(".runs")).unwrap();
    elsewhere.branch("change");
    elsewhere.write("tool.sh", "true\n");
    elsewhere.commit("feat: a");
    let (out, text) = ci(&elsewhere);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!text.contains(NOT_SHOWN), "elsewhere: {text}");
}

/// Every language here has a test, so only what changed decides.
#[test]
fn a_line_that_does_not_run_needs_no_test() {
    const QUERY: &str = "SQL = \"\"\"\nselect 1\n\"\"\"\n\n\ndef one():\n    r\"\"\"One.\n\n    More of it.\n    \"\"\"\n    return 1\n";
    const RAW: &str = "pub fn one() -> u8 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn one() {\n        let a = r#\"<a>\n</a>\"#;\n        assert_eq!(a.len(), 8);\n    }\n}\n";
    const FIELD: &str = "pub struct A {\n    #[cfg(test)]\n    calls: u8,\n}\n\nimpl A {\n    pub fn one() -> u8 {\n        1\n    }\n}\n";
    const PAGE: &str = "<script>\nlet a = 1;\n</script>\n<p>a</p>\n<style>\np {}\n</style>\n";
    const TOOL: &str = "def one():\n    \"\"\"One.\n\n    More of it.\n    \"\"\"\n    return 1\n";
    const APP: &str = "/*\n   What it is.\n*/\nexport const a = 1;\n";
    let mut wrong = Vec::new();
    for (path, before, after, told) in [
        (
            "src/query.py",
            QUERY,
            QUERY.replace("More of", "All of"),
            false,
        ),
        (
            "src/query.py",
            QUERY,
            QUERY.replace("return 1", "return 2"),
            true,
        ),
        (
            "src/query.py",
            QUERY,
            QUERY.replace("select 1", "select 2"),
            true,
        ),
        (
            "src/raw.rs",
            RAW,
            RAW.replace("    1\n", "    2\n").replace("(), 8", "(), 9"),
            false,
        ),
        ("src/raw.rs", RAW, RAW.replace("    1\n", "    2\n"), true),
        (
            "src/field.rs",
            FIELD,
            FIELD.replace("        1\n", "        2\n"),
            true,
        ),
        (
            "src/doc.rs",
            "pub fn one() {}\n",
            "/// ```\n/// a::one();\n/// ```\npub fn one() {\n    two();\n}\n".into(),
            false,
        ),
        ("vitest.setup.ts", "a = 1\n", "a = 2\n".into(), false),
        ("src/Button.cy.tsx", "a = 1\n", "a = 2\n".into(), false),
        ("src/__mocks__/a.ts", "a = 1\n", "a = 2\n".into(), false),
        ("fixtures/a.ts", "a = 1\n", "a = 2\n".into(), false),
        (
            "src/Menu.vue",
            "<template>\n<p>a</p>\n</template>\n<script>\n</script>\n",
            "<template>\n<p>b</p>\n</template>\n<script>\n</script>\n".into(),
            false,
        ),
        (
            "src/Page.svelte",
            PAGE,
            PAGE.replace("p {}", "p { top: 0 }"),
            false,
        ),
        ("src/Page.svelte", PAGE, PAGE.replace("<p>a", "<p>b"), false),
        (
            "src/Page.svelte",
            PAGE,
            PAGE.replace("a = 1", "a = 2"),
            true,
        ),
        (
            "src/tool.py",
            TOOL,
            TOOL.replace("More of", "All of"),
            false,
        ),
        (
            "src/tool.py",
            TOOL,
            TOOL.replace("return 1", "return 2"),
            true,
        ),
        ("src/app.ts", APP, APP.replace("What", "All"), false),
        ("src/app.ts", APP, APP.replace("a = 1", "a = 2"), true),
        ("setup.py", "a = 1\n", "a = 2\n".into(), false),
        ("Package.swift", "let a = 1\n", "let a = 2\n".into(), false),
        (".eslintrc.cjs", "a = 1\n", "a = 2\n".into(), false),
        ("vite.config.ts", "a = 1\n", "a = 2\n".into(), false),
        ("src/a.d.ts", "type A = 1;\n", "type A = 2;\n".into(), false),
        ("src/a.stories.tsx", "a = 1\n", "a = 2\n".into(), false),
        ("examples/a.py", "a = 1\n", "a = 2\n".into(), false),
    ] {
        let repo = Repo::new(
            "[check.tests]\nrun = \"true\"\nstage = \"working\"\ntest_files = [\"tests/**\"]\n",
            &[
                (".gitignore", ".runs/\n"),
                ("tests/old.ts", "a\n"),
                ("tests/old.py", "a\n"),
                ("tests/old.swift", "a\n"),
                ("tests/old.rs", "a\n"),
                (path, before),
            ],
        );
        std::fs::create_dir_all(repo.path(".runs")).unwrap();
        repo.branch("change");
        repo.write(path, &after);
        repo.commit("fix: a");
        let (out, text) = ci(&repo);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        if text.contains(NOT_SHOWN) != told {
            wrong.push(format!("{path}, told {}: {after}", !told));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_changed_text_shows_what_weak_tests_do_not() {
    for (code, told) in [("echo two\n", false), ("echo one #\n", true)] {
        let repo = project();
        repo.write("src/app.sh", code);
        repo.write("tests/new.sh", "true\n");
        repo.commit("feat: a");
        let (out, text) = ci(&repo);
        assert!(out.ok, "{}", out.stdout);
        assert_eq!(text.contains(NOT_SHOWN), told, "{text}");
    }
}

#[test]
fn a_missing_test_is_not_told_while_a_check_fails_or_is_left_out() {
    let failing = project();
    failing.write("src/more.sh", "true\n");
    failing.write("gen/kinds.sh", "stale\n");
    failing.commit("fix: a");
    let (out, text) = ci(&failing);
    assert!(!out.ok, "{}", out.stdout);
    assert!(!text.contains(NOT_SHOWN), "{text}");
    let one = project();
    one.write("src/more.sh", "true\n");
    one.commit("fix: a");
    let mut only = FINAL.to_vec();
    only.push("tests");
    let out = one.fz(&only);
    assert!(!out.stdout.contains(NOT_SHOWN), "{}", out.stdout);
    let whole = one.fz(FINAL);
    assert!(whole.ok, "{}", whole.stdout);
    assert!(whole.stdout.contains(NOT_SHOWN), "{}", whole.stdout);
}

#[test]
fn a_fix_its_tests_block_is_said_once() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(!text.contains(NOT_SHOWN), "{text}");
}

/// Puts a test on the base branch that already fails there, and the code that makes it pass
/// into the change.
fn break_the_base(repo: &Repo) {
    repo.git(&["switch", "-q", "main"]);
    repo.write("tests/broken.sh", "test -e src/fixed\n");
    repo.commit("a broken test");
    repo.git(&["switch", "-q", "change"]);
    repo.git(&["rebase", "-q", "main"]);
    repo.write("src/fixed", "\n");
}

#[test]
fn when_the_base_already_fails_failing_there_shows_nothing() {
    let repo = repo();
    break_the_base(&repo);
    change(&repo, SHOWS_IT, "fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(
            "red before green tests: the base already fails without the change's test files, \
             so failing there shows nothing"
        ),
        "{}",
        out.stdout
    );
    assert!(text.contains("**Proven**"), "{text}");
}

#[test]
fn a_check_the_change_adds_has_nothing_on_the_base_to_compare() {
    let repo = repo();
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &format!(
            "{config}\n[check.more]\nrun = \"sh more/t.sh\"\nstage = \"working\"\ninputs = [\"more/**\"]\ntest_files = [\"more/**\"]\n"
        ),
    );
    repo.write("more/t.sh", "true\n");
    repo.commit("feat: more checks");
    let (out, _) = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(
            "red before green more: the check is new in this change, so the base commit has \
             nothing to compare"
        ),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("already fails"), "{}", out.stdout);
}

#[test]
fn when_the_base_already_fails_a_junit_check_names_only_the_tests_the_change_makes_pass() {
    let repo = junit_repo();
    break_the_base(&repo);
    change(&repo, SHOWS_IT, "fix: the value is two");
    let (out, _) = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("  failed on the base, passed here: tests/new.sh::works\n"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("broken.sh::works"), "{}", out.stdout);
}

// Locally

const FINAL: &[&str] = &["run", "--stage", "merge", "--reason", "done"];

#[test]
fn the_final_stage_shows_red_before_green_locally() {
    let repo = repo();
    change(&repo, SHOWS_IT, "fix: the value is two");
    let out = repo.fz(FINAL);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("red before green tests: tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
}

#[test]
fn the_final_stage_holds_a_fix_whose_tests_pass_on_the_base_commit() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let out = repo.fz(FINAL);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("not red before green tests"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .lines()
            .last()
            .is_some_and(|l| l.starts_with("next: change a test so it fails without the fix")),
        "{}",
        out.stdout
    );
}

/// `tests` as before, and `skips`, which reads the same test files but runs none of them,
/// like a check that runs only the tests its machine can.
fn two_checks() -> Repo {
    let checks = format!(
        "{CHECKS}\n[check.skips]\nrun = \"test -e src/value\"\nstage = \"working\"\n\
         inputs = [\"src/**\", \"tests/**\"]\ntest_files = [\"tests/**\"]\n"
    );
    let repo = Repo::new(
        &checks,
        &[
            (".gitignore", ".runs/\n"),
            ("src/value", "1\n"),
            ("tests/old.sh", "test -e src/value\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo
}

#[test]
fn a_fix_one_check_shows_failing_on_the_base_is_proven_whatever_the_others_show() {
    let repo = two_checks();
    change(&repo, SHOWS_IT, "fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("not red before green skips"),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("  fix: change a test"),
        "{}",
        out.stdout
    );
    assert!(text.contains("**Proven**"), "{text}");

    let out = repo.fz(FINAL);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let status = repo.fz(&[]);
    assert!(
        !status.stdout.contains("next: change a test"),
        "{}",
        status.stdout
    );
}

#[test]
fn a_run_of_one_check_counts_what_another_check_showed_before() {
    let repo = two_checks();
    change(&repo, SHOWS_IT, "fix: the value is two");
    let out = repo.fz(FINAL);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let mut only = FINAL.to_vec();
    only.push("skips");
    let out = repo.fz(&only);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("not red before green skips"),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("  fix: change a test"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_fix_no_check_shows_failing_on_the_base_is_held_on_each() {
    let repo = two_checks();
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        text.contains("| the tests of `tests` do not show the fix |"),
        "{text}"
    );
    assert!(
        text.contains("| the tests of `skips` do not show the fix |"),
        "{text}"
    );
}

#[test]
fn a_check_in_each_project_is_judged_only_on_the_test_files_of_its_own_folder() {
    // Like the core's tests and the proof host's in `ee/`: one check fanned out over a root
    // project and a nested one. The root copy runs no test of the nested project, so a test
    // there passes on the base commit under it, whatever the change does.
    let checks = "[check.tests]\neach = \"Cargo.toml\"\n\
                  run = \"for t in tests/*.sh; do sh \\\"$t\\\" || exit 1; done\"\n\
                  stage = \"working\"\ntest_files = [\"**/tests/**\"]\n";
    let repo = Repo::new(
        checks,
        &[
            (".gitignore", ".runs/\n"),
            ("Cargo.toml", "[package]\nname = \"root\"\n"),
            ("value", "1\n"),
            ("tests/old.sh", "test -e value\n"),
            ("sub/Cargo.toml", "[package]\nname = \"sub\"\n"),
            ("sub/value", "1\n"),
            ("sub/tests/old.sh", "test -e value\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo.write("sub/value", "2\n");
    repo.write("sub/tests/new.sh", "test \"$(cat value)\" = 2\n");
    repo.commit("fix: the value of sub is two");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("red before green tests/sub: sub/tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("red before green tests:"),
        "{}",
        out.stdout
    );
    assert!(text.contains("**Proven**"), "{text}");
    assert!(!text.contains("`tests` "), "{text}");
}

#[test]
fn a_feature_whose_tests_pass_on_the_base_commit_is_only_shown_locally() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "feat: a second value");
    let out = repo.fz(FINAL);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("not red before green tests"),
        "{}",
        out.stdout
    );
}

#[test]
fn earlier_stages_do_not_run_the_base_commit() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let out = repo.fz(&["run", "--stage", "working", "--reason", "go"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("red before green"), "{}", out.stdout);
}

#[test]
fn after_a_blocked_final_run_fearlezz_and_the_hooks_never_say_ready() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let out = repo.fz(FINAL);
    assert!(!out.ok, "{}", out.stdout);
    let status = repo.fz(&[]);
    assert!(
        status
            .last_line()
            .starts_with("next: change a test so it fails without the fix"),
        "{}",
        status.stdout
    );
    let stop = repo.fz_input(
        &["setup", "hook", "claude", "stop"],
        "{\"stop_hook_active\": false}",
    );
    assert!(stop.stdout.contains("\"block\""), "{}", stop.stdout);
}

#[test]
fn a_rebase_onto_a_new_base_needs_red_before_green_again() {
    let repo = repo();
    change(&repo, SHOWS_IT, "fix: the value is two");
    let out = repo.fz(FINAL);
    assert_eq!(
        out.last_line(),
        "next: all proof is in: ready to merge",
        "{}",
        out.stdout
    );
    // The base branch moves on without touching what the check reads.
    repo.git(&["switch", "-q", "main"]);
    repo.write("README", "\n");
    repo.commit("Add a readme");
    repo.git(&["switch", "-q", "change"]);
    repo.git(&["rebase", "-q", "main"]);
    let status = repo.fz(&[]);
    assert!(
        status.last_line().starts_with("next: fearlezz run"),
        "{}",
        status.stdout
    );
    let stop = repo.fz_input(
        &["setup", "hook", "claude", "stop"],
        "{\"stop_hook_active\": false}",
    );
    assert!(stop.stdout.contains("\"block\""), "{}", stop.stdout);
    let again = repo.fz(&["run"]);
    assert!(again.ok, "{}\n{}", again.stdout, again.stderr);
    assert!(
        again
            .stdout
            .contains("red before green tests: tests/new.sh fails on the base commit"),
        "{}",
        again.stdout
    );
    assert_eq!(
        again.last_line(),
        "next: all proof is in: ready to merge",
        "{}",
        again.stdout
    );
}

/// What `cargo test` prints, run by the rust piece's own reader: the test of `tests/new.rs`
/// passes when `src/value` is 2, stops the build when it calls what `src/new_api` holds, ends its
/// process when it crashes, and shares its name with an old test when it says so.
const CARGO: &str = r#"
use = ["rust"]

[check.settings]
off = true

[check.fmt]
off = true

[check.clippy]
off = true

[check.tests]
run = """
if grep -q new_api tests/new.rs && ! test -e src/new_api; then echo 'error[E0425]: cannot find'; exit 101; fi
echo 'test old ... ok'
if grep -q shared tests/new.rs; then echo 'test is_two ... ok'; fi
echo 'test tests::panics - should panic ... ok'
if ! test -e tests/new.rs; then echo 'test result: ok. 2 passed; 0 failed'; exit 0; fi
if test "$(cat src/value)" = 2; then echo 'test is_two ... ok'; echo 'test result: ok. 3 passed; 0 failed'; exit 0; fi
if grep -q crash tests/new.rs; then echo 'error: test failed, to rerun pass --test new'; exit 101; fi
if grep -q hang tests/new.rs; then exec sleep 60; fi
printf 'test is_two ... FAILED\\n\\n---- is_two stdout ----\\nleft: 1\\n\\ntest result: FAILED. 2 passed; 1 failed\\n'
exit 101
"""
"#;

fn cargo_repo() -> Repo {
    let files = [
        (".gitignore", ".runs/\n"),
        ("src/value", "1\n"),
        ("tests/old.rs", "old\n"),
    ];
    let repo = Repo::new(CARGO, &files);
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo.write("src/value", "2\n");
    repo
}

#[test]
fn a_cargo_check_names_the_tests_that_fail_only_without_the_change() {
    let repo = cargo_repo();
    repo.write("tests/new.rs", "is two\n");
    repo.commit("fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        text.contains("Failed on the base, passed here: `is_two`."),
        "{text}"
    );
}

/// The same from `libtest-mimic`, which pads each name to the longest and heads a failure
/// without cargo's `stdout`.
#[test]
fn a_libtest_mimic_check_names_the_tests_that_fail_only_without_the_change() {
    let config = CARGO
        .replace("test is_two ... ", "test is_two         ... ")
        .replace(
            "---- is_two stdout ----",
            "failures:\\\\n\\\\n---- is_two ----",
        )
        .replace(
            "left: 1\\\\n\\\\n",
            "left: 1\\\\n\\\\nfailures:\\\\n    is_two\\\\n\\\\n",
        );
    assert!(config.contains("    is_two\\\\n"), "{config}");
    let red = cargo_red(&config, "is two\n");
    assert!(red.contains("`is_two`"), "{red}");
}

#[test]
fn a_cargo_test_that_does_not_build_on_the_base_commit_says_so() {
    let repo = cargo_repo();
    repo.write("src/new_api", "here\n");
    repo.write("tests/new.rs", "calls new_api\n");
    repo.commit("fix: the value is two");
    let (out, _) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("on the base commit, which counts as failing"),
        "{}",
        out.stdout
    );
}

/// What red before green says of the check of `config` when `tests/new.rs` holds `test`.
fn cargo_red(config: &str, test: &str) -> String {
    let repo = Repo::new(config, &[(".gitignore", ".runs/\n"), ("src/value", "1\n")]);
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo.write("src/value", "2\n");
    repo.write("src/new_api", "here\n");
    repo.write("tests/new.rs", test);
    repo.commit("fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    text.lines()
        .find(|l| l.contains("Red before green: "))
        .unwrap_or_else(|| panic!("{text}"))
        .to_string()
}

#[test]
fn a_cargo_test_that_crashes_or_hangs_on_the_base_commit_still_built_there() {
    for (test, extra) in [("crash\n", ""), ("hang\n", "timeout = \"2s\"\n")] {
        let red = cargo_red(&format!("{CARGO}{extra}"), test);
        assert!(red.contains("fails on the base commit"), "{test}: {red}");
        assert!(!red.contains("build"), "{test}: {red}");
    }
}

#[test]
fn a_cargo_test_that_shares_its_name_with_one_that_passes_is_not_named() {
    let red = cargo_red(CARGO, "shared\n");
    assert!(red.contains("fails on the base commit"), "{red}");
    assert!(!red.contains("is_two"), "{red}");
}

#[test]
fn a_passed_pattern_alone_never_says_a_test_did_not_build() {
    // Without the rust piece, whose `failed` pattern a project's own table would keep.
    let (_, run) = CARGO.split_once("[check.tests]").unwrap();
    let config = format!(
        "[check.tests]{run}stage = \"working\"\ntest_files = [\"tests/**\"]\n\
         tests = {{ count = '(\\d+) passed; (\\d+) failed', passed = '(?m)^test (.+?) \\.\\.\\. ok$' }}\n"
    );
    // One that prints no test at all there, so only the missing pattern decides.
    let config = config.replace("echo 'error[E0425]: cannot find'", "echo 'it failed'");
    let red = cargo_red(&config, "calls new_api\n");
    assert!(red.contains("fails on the base commit"), "{red}");
}

// The language pieces

/// A project on the language piece `piece`, whose test check `check` (its other checks off)
/// is run by a stand in, changes `code` and adds `test`: red before green runs `test` alone on
/// the base commit, so the piece's `test_files` name the one and not the other.
fn piece_names_its_test_files(piece: &str, check: &str, others: &[&str], test: &str, code: &str) {
    // The stand in fails while a file needs two and none is two; the brackets keep this config
    // from matching itself. It counts one test, through the piece's own JUnit glob for Kotlin,
    // whose reader a project cannot swap for another.
    let (count, tests) = if piece == "kotlin" {
        (
            "mkdir -p app/build/test-results/test\necho '<testsuite><testcase \
             name=\"sum\"/></testsuite>' > app/build/test-results/test/sum.xml",
            "",
        )
    } else {
        // The stand in writes no coverage report, so it measures none.
        (
            "echo ran 1",
            "tests = { count = 'ran (\\d+)' }\ncoverage = false\n",
        )
    };
    let mut config = format!(
        "use = [\"{piece}\"]\n\n[check.settings]\noff = true\n\n[check.{check}]\nrun = \
         '''\nif grep -rq 'needs t[w]o' --exclude-dir=.git . && ! grep -rq 'is t[w]o' \
         --exclude-dir=.git .; then exit 1; fi\n{count}\n'''\n{tests}"
    );
    for other in others {
        config = format!("{config}\n[check.{other}]\noff = true\n");
    }
    let repo = Repo::new(&config, &[]);
    repo.branch("change");
    repo.write(code, "is two\n");
    repo.write(test, "needs two\n");
    repo.commit("feat: two");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    // A JUnit check (Kotlin) says its test does not build there, which counts as failing.
    assert!(
        out.stdout
            .contains(&format!("\nred before green {check}: {test} ")),
        "{}",
        out.stdout
    );
}

#[test]
fn the_rust_piece_names_test_folders_at_any_depth() {
    piece_names_its_test_files(
        "rust",
        "tests",
        &["fmt", "clippy"],
        "crates/a/tests/it.rs",
        "crates/a/src/lib.rs",
    );
}

#[test]
fn the_go_piece_names_its_test_files() {
    piece_names_its_test_files(
        "go",
        "go-test",
        &["golangci-lint", "gofmt"],
        "pkg/sum_test.go",
        "pkg/sum.go",
    );
}

#[test]
fn the_vitest_piece_names_its_test_files() {
    piece_names_its_test_files("vitest", "vitest", &[], "src/sum.test.ts", "src/sum.ts");
}

#[test]
fn the_bun_piece_names_its_test_files() {
    // Bun also finds `_test` files, which Vitest does not.
    piece_names_its_test_files("bun", "bun-test", &[], "src/sum_test.ts", "src/sum.ts");
}

#[test]
fn the_python_piece_names_its_test_files() {
    piece_names_its_test_files(
        "python",
        "pytest",
        &["ruff", "ruff-format"],
        "tests/test_sum.py",
        "src/sum.py",
    );
}

#[test]
fn the_kotlin_piece_names_its_test_files() {
    piece_names_its_test_files(
        "kotlin",
        "gradle-test",
        &["ktlint", "detekt"],
        "app/src/test/kotlin/SumTest.kt",
        "app/src/main/kotlin/Sum.kt",
    );
}

#[test]
fn the_flutter_piece_names_its_test_files() {
    piece_names_its_test_files(
        "flutter",
        "flutter-test",
        &["dart-format", "dart-analyze"],
        "test/sum_test.dart",
        "lib/sum.dart",
    );
}

#[test]
fn the_node_test_piece_names_its_test_files() {
    piece_names_its_test_files(
        "node-test",
        "node-test",
        &[],
        "test/sum.test.ts",
        "src/sum.ts",
    );
}

#[test]
fn the_go_race_piece_names_its_test_files() {
    piece_names_its_test_files("go-race", "go-race", &[], "pkg/sum_test.go", "pkg/sum.go");
}

#[test]
fn the_dart_piece_names_its_test_files() {
    piece_names_its_test_files(
        "dart",
        "dart-test",
        &["dart-format", "dart-analyze"],
        "test/sum_test.dart",
        "lib/sum.dart",
    );
}

// Which change is a fix, locally

#[test]
fn uncommitted_work_on_a_fix_base_tip_is_not_a_fix() {
    let repo = repo();
    repo.git(&["switch", "-q", "main"]);
    repo.write("src/other", "\n");
    repo.commit("fix: an earlier fix");
    repo.git(&["switch", "-q", "change"]);
    repo.git(&["rebase", "-q", "main"]);
    repo.write("src/value", "2\n");
    repo.write("tests/new.sh", PASSES_ANYWAY);
    let out = repo.fz(FINAL);
    assert!(
        out.stdout.contains("not red before green tests"),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("next: change a test so it fails"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_fix_followed_by_a_plain_commit_is_still_a_fix() {
    let repo = repo();
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    repo.write("src/note", "\n");
    repo.commit("Format the code");
    let out = repo.fz(FINAL);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.last_line()
            .starts_with("next: change a test so it fails without the fix"),
        "{}",
        out.stdout
    );
}

// When red before green cannot run

/// A repository whose base commit cannot be prepared: `[env] prepare` fails while
/// `src/broken` exists, and the change removes it.
fn unpreparable_base(message: &str) -> Repo {
    let repo = Repo::new(
        &format!("{CHECKS}\n[env]\nprepare = \"test ! -e src/broken\"\n"),
        &[
            (".gitignore", ".runs/\n"),
            ("src/value", "1\n"),
            ("src/broken", "\n"),
            ("tests/old.sh", "test -e src/value\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo.remove("src/broken");
    change(&repo, SHOWS_IT, message);
    repo
}

#[test]
fn a_fix_whose_red_before_green_cannot_run_is_not_proven() {
    let repo = unpreparable_base("fix: the value is two");
    let (out, text) = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("red before green tests did not run:"),
        "{}",
        out.stdout
    );
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(text.contains("red before green did not run"), "{text}");
}

#[test]
fn a_feature_whose_red_before_green_cannot_run_says_so() {
    let repo = unpreparable_base("feat: a second value");
    let (out, text) = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(text.contains("**Proven**"), "{text}");
    assert!(
        text.contains("the changed tests of `tests` did not run on the base commit"),
        "{text}"
    );
    assert!(
        text.contains("To show it: make the check run on the base commit"),
        "{text}"
    );
}

#[test]
fn locally_a_fix_whose_red_before_green_cannot_run_is_held() {
    let repo = unpreparable_base("fix: the value is two");
    let out = repo.fz(FINAL);
    assert!(!out.ok, "{}", out.stdout);
    let status = repo.fz(&[]);
    assert!(
        status
            .last_line()
            .starts_with("next: red before green tests did not run ("),
        "{}",
        status.stdout
    );
}

#[test]
fn the_base_commit_is_prepared_with_its_own_env() {
    let repo = repo();
    // The change adds a prepare step that needs a folder only the change has.
    repo.write(
        "fearlezz.toml",
        &format!(
            "{CHECKS}\n[env]\nprepare = \"test -d newdir\"\n\n[settings.skill]\nagents = \
             []\n\n[settings.hooks]\nagents = []\n"
        ),
    );
    repo.write("newdir/keep", "\n");
    change(&repo, SHOWS_IT, "fix: the value is two");
    // Adding a prepare step weakens the floor, which holds the run; only red before green
    // is the subject here.
    let out = repo.fz(FINAL);
    assert!(
        out.stdout
            .contains("red before green tests: tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
}

#[test]
fn the_base_commit_runs_in_its_own_shell() {
    let repo = repo();
    // The change adds a shell that needs a folder only the change has.
    repo.write(
        "fearlezz.toml",
        &format!(
            "{CHECKS}\n[env]\nshell = \"test -d newdir &&\"\n\n[settings.skill]\nagents = \
             []\n\n[settings.hooks]\nagents = []\n"
        ),
    );
    repo.write("newdir/keep", "\n");
    change(&repo, SHOWS_IT, "fix: the value is two");
    // Adding a shell weakens the floor, which holds the run; only red before green is the
    // subject here.
    let out = repo.fz(FINAL);
    assert!(
        out.stdout
            .contains("red before green tests: tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_scheduled_check_runs_red_before_green_like_any_other() {
    let repo = Repo::new(
        &CHECKS.replace(
            "stage = \"working\"",
            "stage = \"working\"\nschedule = true",
        ),
        &[
            (".gitignore", ".runs/\n"),
            ("src/value", "1\n"),
            ("tests/old.sh", "test -e src/value\n"),
        ],
    );
    repo.branch("change");
    change(&repo, SHOWS_IT, "fix: the value is two");
    let out = repo.fz(&["run", "--ci", "--scheduled"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("red before green tests: tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
}

/// A fake `gh` whose branch has an open pull request titled `title`.
fn open_pull(title: &str) -> String {
    format!("printf '{{\"title\":\"{title}\",\"state\":\"OPEN\"}}'")
}

#[test]
fn locally_the_open_pull_request_title_decides_as_in_ci() {
    let repo = repo();
    let path = repo.fake_gh(&open_pull("chore: tidy the value"));
    change(&repo, PASSES_ANYWAY, "fix: review comments");
    let out = repo.fz_env(FINAL, &[("PATH", &path)]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains(
            "red before green not needed: the pull request title is \"chore: tidy the value\""
        ),
        "{}",
        out.stdout
    );
}

#[test]
fn locally_a_fix_title_holds_a_change_without_fix_commits() {
    let repo = repo();
    let path = repo.fake_gh(&open_pull("fix: the value is two"));
    change(&repo, PASSES_ANYWAY, "a plain sentence");
    let out = repo.fz_env(FINAL, &[("PATH", &path)]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("red before green: the pull request title is \"fix: the value is two\""),
        "{}",
        out.stdout
    );
}

#[test]
fn without_gh_the_commits_decide() {
    let repo = repo();
    repo.git(&[
        "remote",
        "add",
        "origin",
        "https://github.com/acme/widget.git",
    ]);
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let id = repo.git(&["rev-parse", "--short", "HEAD"]);
    // The test's own PATH, with each folder that holds gh (CI's runners have it in /usr/bin)
    // replaced by one of links to everything else in it.
    let farm = std::env::temp_dir().join(format!("fearlezz-tests-no-gh-{}", std::process::id()));
    let mut dirs = Vec::new();
    for (i, dir) in std::env::split_paths(&std::env::var_os("PATH").unwrap()).enumerate() {
        if !dir.join("gh").exists() {
            dirs.push(dir);
            continue;
        }
        let copy = farm.join(i.to_string());
        std::fs::create_dir_all(&copy).unwrap();
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let link = copy.join(entry.file_name());
            if entry.file_name() != "gh" && !link.exists() {
                std::os::unix::fs::symlink(entry.path(), link).unwrap();
            }
        }
        dirs.push(copy);
    }
    let path = std::env::join_paths(dirs).unwrap().into_string().unwrap();
    let out = repo.fz_env(FINAL, &[("PATH", path.as_str())]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains(&format!(
            "red before green: commit {} is fix: the value is two (no pull request title: gh is not \
             installed)",
            id.trim()
        )),
        "{}",
        out.stdout
    );
}

#[test]
fn a_branch_without_a_pull_request_has_no_title() {
    let repo = repo();
    let path = repo.fake_gh("echo 'no pull requests found for branch \"change\"' >&2; exit 1");
    change(&repo, PASSES_ANYWAY, "chore: tidy");
    let out = repo.fz_env(FINAL, &[("PATH", &path)]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains(
            "red before green not needed: no commit since the base is fix: (no pull request \
             title: no open pull request)"
        ),
        "{}",
        out.stdout
    );
}

#[test]
fn a_gh_that_fails_says_so() {
    // Signed out or offline: gh exits with an error of its own, which the line names.
    let repo = repo();
    let path = repo
        .fake_gh("echo 'To get started with GitHub CLI, please run:  gh auth login' >&2; exit 4");
    change(&repo, PASSES_ANYWAY, "chore: tidy");
    let out = repo.fz_env(FINAL, &[("PATH", &path)]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains(
            "(no pull request title: gh failed: To get started with GitHub CLI, please run:  gh \
             auth login)"
        ),
        "{}",
        out.stdout
    );
}

#[test]
fn a_closed_pull_request_gives_no_title() {
    let repo = repo();
    let path = repo.fake_gh("printf '{\"title\":\"chore: old\",\"state\":\"MERGED\"}'");
    change(&repo, PASSES_ANYWAY, "fix: the value is two");
    let out = repo.fz_env(FINAL, &[("PATH", &path)]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("(no pull request title: no open pull request)"),
        "{}",
        out.stdout
    );
}

/// A report nobody can read on the base commit is no test that failed there.
#[test]
fn a_proof_line_nobody_can_read_on_the_base_commit_shows_no_fix() {
    let repo = repo();
    repo.git(&["switch", "-q", "main"]);
    repo.write(
        "src/list.sh",
        "echo '{broken' > \"$FEARLEZZ_OUT/proof.jsonl\"\n",
    );
    repo.commit("a list that breaks off");
    repo.git(&["switch", "-q", "change"]);
    repo.git(&["merge", "-q", "--no-edit", "main"]);
    repo.write("src/list.sh", ": > \"$FEARLEZZ_OUT/proof.jsonl\"\n");
    change(&repo, "sh src/list.sh\n", "fix: the value is two");
    let (out, _) = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("not red before green tests"),
        "{}",
        out.stdout
    );
}

/// Nor does it take from a test that did fail there: without that test the base commit passes.
#[test]
fn a_proof_line_nobody_can_read_on_the_base_commit_is_no_broken_base() {
    let repo = repo();
    repo.git(&["switch", "-q", "main"]);
    repo.write(
        "src/list.sh",
        "echo '{broken' > \"$FEARLEZZ_OUT/proof.jsonl\"\n",
    );
    repo.write("tests/old.sh", "sh src/list.sh\n");
    repo.commit("a list that breaks off");
    repo.git(&["switch", "-q", "change"]);
    repo.git(&["merge", "-q", "--no-edit", "main"]);
    repo.write("src/list.sh", ": > \"$FEARLEZZ_OUT/proof.jsonl\"\n");
    change(&repo, SHOWS_IT, "fix: the value is two");
    let (out, _) = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("\nred before green tests: tests/new.sh fails on the base commit"),
        "{}",
        out.stdout
    );
}

/// Nor does a tool that left no report there say that a test failed, or hide one that did.
#[test]
fn a_missing_report_on_the_base_commit_neither_shows_nor_hides_a_fix() {
    let from = "|| exit 1; done\"";
    let to = "|| exit 1; done; test ! -e src/report || : > $FEARLEZZ_OUT/findings.jsonl\"\n\
              findings = { read = \"jsonl\", silent = false }";
    for (test, ok, said) in [
        (PASSES_ANYWAY, false, "not red before green tests"),
        (
            SHOWS_IT,
            true,
            "\nred before green tests: tests/new.sh fails",
        ),
    ] {
        let repo = repo();
        repo.git(&["switch", "-q", "main"]);
        let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
        assert!(config.contains(from), "{config}");
        repo.write("fearlezz.toml", &config.replace(from, to));
        repo.commit("a tool that leaves no report");
        repo.git(&["switch", "-q", "change"]);
        repo.git(&["merge", "-q", "--no-edit", "main"]);
        repo.write("src/report", "\n");
        change(&repo, test, "fix: the value is two");
        let (out, _) = ci(&repo);
        assert_eq!(out.ok, ok, "{}\n{}", out.stdout, out.stderr);
        assert!(out.stdout.contains(said), "{}", out.stdout);
    }
}

/// Nor is a JUnit or coverage report cut short there: only the tests it names say so.
#[test]
fn a_test_report_cut_short_on_the_base_commit_neither_shows_nor_hides_a_fix() {
    let lcov = r#"tests = "junit"
coverage = "lcov""#;
    let measures = r#"printf 'SF:src/value\nDA:1,1\n' > "$FEARLEZZ_OUT/lcov.info"
grep -q 2 src/value && echo end_of_record >> "$FEARLEZZ_OUT/lcov.info"
exit $r"#;
    let junit = "grep -q 2 src/value && echo '</testsuite>'";
    let coverage = [("tests = \"junit\"", lcov), ("exit $r", measures)];
    for edits in [&[("echo '</testsuite>'", junit)][..], &coverage] {
        let repo = junit_repo();
        let mut config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
        for (from, to) in edits {
            config = config.replace(from, to);
        }
        repo.git(&["switch", "-q", "main"]);
        repo.write("fearlezz.toml", &config);
        repo.commit("a report that breaks off");
        repo.git(&["switch", "-q", "change"]);
        repo.git(&["merge", "-q", "--no-edit", "main"]);
        change(&repo, PASSES_ANYWAY, "fix: the value is two");
        let (out, _) = ci(&repo);
        assert!(!out.ok, "{}", out.stdout);
        let said = "not red before green tests";
        assert!(out.stdout.contains(said), "{}", out.stdout);
        repo.write("tests/new.sh", SHOWS_IT);
        repo.commit("fix: a test that shows it");
        let (out, _) = ci(&repo);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        let said = "failed on the base, passed here: tests/new.sh::works";
        assert!(out.stdout.contains(said), "{}", out.stdout);
    }
}
