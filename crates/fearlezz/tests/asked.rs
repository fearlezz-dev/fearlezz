//! What was asked of a piece of work: the agent says it in a few parts and links each to a
//! check's test or pictures; Fearlezz says where each part stands. It is never proof and
//! never holds the work.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Output, Repo};
use fearlezz_proof::asked::Asked;

/// `tests` reports each script in `tests/` as a JUnit test case; `page` renders a text.
const CONFIG: &str = r#"
[check.tests]
run = '''
r=0
{
  echo '<testsuite>'
  for t in tests/*.sh; do
    if sh "$t"; then echo "<testcase classname=\"$t\" name=\"$(basename "$t" .sh)\"/>"
    else r=1; echo "<testcase classname=\"$t\" name=\"$(basename "$t" .sh)\"><failure/></testcase>"; fi
  done
  echo '</testsuite>'
} > "$FEARLEZZ_OUT/junit.xml"
exit $r
'''
stage = "working"
test_files = ["tests/**"]
tests = "junit"

[check.page]
run = "cp src/value \"$FEARLEZZ_OUT/home.txt\""
stage = "working"
texts = "*.txt"
"#;

fn repo() -> Repo {
    let repo = Repo::new(
        CONFIG,
        &[
            ("src/value", "1\n"),
            ("tests/old.sh", "test -e src/value\n"),
        ],
    );
    repo.branch("feat/x");
    repo
}

fn ok(repo: &Repo, args: &[&str]) -> Output {
    let out = repo.fz(args);
    assert!(out.ok, "{args:?}: {}\n{}", out.stdout, out.stderr);
    out
}

/// `args` are refused, saying `said`, and leave the list as it was.
fn refused(repo: &Repo, args: &[&str], said: &str) {
    let before = repo.fz(&["--asked"]).stdout;
    let out = repo.fz(args);
    assert!(!out.ok, "{args:?}: {}", out.stdout);
    assert!(out.stderr.contains(said), "{args:?}: {}", out.stderr);
    assert_eq!(repo.fz(&["--asked"]).stdout, before);
}

#[test]
fn the_agent_says_what_was_asked_and_is_told_to_show_it_before_building() {
    let repo = repo();
    let first = repo.fz(&[]);
    assert!(
        first.last_line().contains("fearlezz say asked"),
        "{}",
        first.stdout
    );
    let out = ok(
        &repo,
        &[
            "say",
            "asked",
            "The value is two",
            "It reads two",
            "It shows two",
        ],
    );
    for line in [
        "asked: The value is two",
        "  1. It reads two: nothing shows this",
        "  2. It shows two: nothing shows this",
    ] {
        assert!(out.lines().contains(&line), "{line}: {}", out.stdout);
    }
    assert!(
        out.last_line()
            .starts_with("next: show the developer this list"),
        "{}",
        out.stdout
    );
    let status = repo.fz(&[]);
    assert!(
        status.stdout.contains("asked: The value is two (2 parts"),
        "{}",
        status.stdout
    );
    assert!(
        !status.last_line().contains("say asked"),
        "{}",
        status.stdout
    );
}

#[test]
fn a_part_stands_by_what_its_test_and_text_showed_never_by_what_the_agent_says() {
    let repo = repo();
    ok(
        &repo,
        &[
            "say",
            "asked",
            "Two",
            "It reads two",
            "It is there",
            "It shows two",
        ],
    );
    ok(&repo, &["say", "part", "1", "--by", "tests: new"]);
    ok(&repo, &["say", "part", "2", "--by", "tests: old"]);
    ok(&repo, &["say", "part", "3", "--by", "page: home"]);
    let at = |line: &str| {
        let out = ok(&repo, &["--asked"]);
        assert!(out.stdout.contains(line), "{line}: {}", out.stdout);
    };
    at("  1. It reads two: nothing shows this");

    repo.write("src/value", "2\n");
    repo.write("tests/new.sh", "test \"$(cat src/value)\" = 2\n");
    repo.commit("feat: two");
    ok(&repo, &["run", "--stage", "working"]);
    // Until the final stage no test ran on the base commit.
    at("  1. It reads two: weak");
    at("tests: new: it never ran without the change");
    at("  3. It shows two: waits for your look");
    at("page: home: 1 picture to look at");

    ok(&repo, &["run", "--stage", "merge"]);
    at("  1. It reads two: shown");
    at("  2. It is there: weak");

    // What ran before an edit says nothing about the code now.
    repo.write("src/value", "2 \n");
    at("  1. It reads two: nothing shows this");
}

#[test]
fn a_part_that_changes_or_drops_keeps_its_old_words() {
    let repo = repo();
    ok(&repo, &["say", "asked", "Two", "It reads two", "It sings"]);
    let out = ok(&repo, &["say", "part", "1", "--text", "It reads 2"]);
    assert!(
        out.stdout.contains("     was: It reads two"),
        "{}",
        out.stdout
    );
    assert!(
        out.last_line().starts_with("next: tell the developer"),
        "{}",
        out.stdout
    );
    ok(&repo, &["say", "part", "2", "--drop", "out of scope"]);
    ok(&repo, &["say", "part", "It logs two", "--by", "tests: old"]);
    let out = ok(&repo, &["--asked"]);
    for line in [
        "  1. It reads 2: nothing shows this",
        "  2. It sings: dropped, out of scope",
        "  3. It logs two: nothing shows this",
    ] {
        assert!(out.lines().contains(&line), "{line}: {}", out.stdout);
    }
    // The block for the pull request holds the same list, dropped part and old words too.
    let list = Asked::read(&out.stdout).expect("the block");
    assert_eq!(list.purpose, "Two");
    assert_eq!(list.parts.len(), 3);
    assert_eq!(list.parts[0].was, ["It reads two"]);
    assert_eq!(list.parts[1].dropped.as_deref(), Some("out of scope"));
    assert_eq!(list.parts[2].links[0].to_string(), "tests: old");
}

#[test]
fn a_list_takes_five_parts_and_only_links_to_checks_there_are() {
    let repo = repo();
    refused(
        &repo,
        &["say", "part", "It reads two"],
        "fearlezz say asked",
    );
    refused(
        &repo,
        &["say", "asked", "Two", "1", "2", "3", "4", "5", "6"],
        "at most 5 parts",
    );
    refused(&repo, &["say", "asked", " "], "empty");
    ok(&repo, &["say", "asked", "Two", "a", "b", "c", "d", "e"]);
    // A second list would hide what the first one said.
    refused(&repo, &["say", "asked", "Three", "a"], "fearlezz say part");
    refused(&repo, &["say", "part", "f"], "at most 5 parts");
    refused(&repo, &["say", "part", "6", "--text", "f"], "no part 6");
    refused(&repo, &["say", "part", "1"], "--by");
    refused(&repo, &["say", "part", "1", "--by", "test: new"], "tests");
    refused(
        &repo,
        &["say", "part", "1", "--text", &"x".repeat(301)],
        "300 characters",
    );
    ok(&repo, &["say", "part", "1", "--drop", "no"]);
    refused(&repo, &["say", "part", "1", "--text", "f"], "dropped");
    ok(&repo, &["say", "part", "f"]);
}

#[test]
fn what_was_asked_never_holds_the_work() {
    let repo = repo();
    repo.write("src/value", "2\n");
    repo.commit("feat: two");
    ok(&repo, &["say", "asked", "Two", "Nothing shows me"]);
    let out = ok(&repo, &["run", "--stage", "merge"]);
    assert_eq!(out.last_line(), "next: all proof is in: ready to merge");
}

#[test]
fn a_work_without_a_list_says_so() {
    let repo = repo();
    let out = ok(&repo, &["--asked"]);
    assert!(
        out.stdout.contains("no list of what was asked"),
        "{}",
        out.stdout
    );
    assert!(out.last_line().contains("fearlezz say asked"));
}
