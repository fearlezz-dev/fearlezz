//! The core loop through the CLI: config, run and result store, journal, plan, stages and
//! claims, status, the overview of every journal. Every test drives a real git repository.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Repo, executable, runs};

/// `tests` passes unless `src/broken` exists; `lint` checks a value in `src/`.
/// Each check appends a line to `.runs/<name>` so tests can see real runs. `.runs/` is ignored.
const CONFIG: &str = r#"
[check.tests]
run = "echo run >> .runs/tests; test ! -e src/broken"
stage = "working"
inputs = ["src/**"]

[check.docs]
run = "echo run >> .runs/docs"
stage = "working"
inputs = ["docs/**"]

[check.screens]
run = "echo run >> .runs/screens; echo shot > \"$FEARLEZZ_OUT/home.txt\"; echo '{\"kind\":\"screen\",\"name\":\"home\",\"file\":\"home.txt\"}' > \"$FEARLEZZ_OUT/proof.jsonl\""
stage = "look"
inputs = ["src/**"]

[check.e2e]
run = "echo run >> .runs/e2e"
stage = "merge"
inputs = ["src/**"]
"#;

fn repo() -> Repo {
    let repo = Repo::new(
        CONFIG,
        &[
            (".gitignore", ".runs/\n"),
            (".runs/.keep", ""),
            ("src/lib.rs", "fn a() {}\n"),
            ("docs/readme.md", "docs\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/x");
    repo
}

// Config

#[test]
fn config_rejects_a_check_with_an_unknown_stage() {
    let repo = Repo::new(
        "[check.a]\nrun = \"true\"\nstage = \"someday\"\ninputs = [\"**\"]\n",
        &[],
    );
    let out = repo.fz(&["--plan"]);
    assert!(!out.ok);
    assert!(out.stderr.contains("someday"), "stderr: {}", out.stderr);
}

#[test]
fn config_rejects_a_names_pattern_with_an_unknown_placeholder() {
    let repo = Repo::new(
        "[check.a]\nrun = \"true\"\nstage = \"look\"\ninputs = [\"**\"]\nstills = \
         \"*.png\"\nnames = \"{screen}/{mode}\"\n",
        &[],
    );
    let out = repo.fz(&["--plan"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stderr.contains("{mode}"), "stderr: {}", out.stderr);
    for known in ["screen", "state", "theme", "viewport"] {
        assert!(out.stderr.contains(known), "{known}: {}", out.stderr);
    }
}

#[test]
fn projects_can_add_their_own_stages() {
    let repo = Repo::new(
        "[stages]\norder = [\"working\", \"qa\", \"merge\"]\n\n[check.a]\nrun = \"true\"\nstage = \"qa\"\ninputs = [\"**\"]\n",
        &[("a.txt", "a")],
    );
    repo.branch("feat/qa");
    repo.write("a.txt", "b");
    let out = repo.fz(&["--plan"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(out.stdout.contains("qa"), "{}", out.stdout);
}

/// Work whose checks `unit` and `screens` wait in `working` and `look`, beside `more`.
fn later_checks(more: &str) -> Repo {
    let repo = Repo::new(
        &format!(
            "[check.unit]\nrun = \"true\"\nstage = \"working\"\n\n\
             [check.screens]\nrun = \"true\"\nstage = \"look\"\n\n{more}"
        ),
        &[("src/a.txt", "a")],
    );
    repo.branch("feat/later");
    repo.write("src/a.txt", "b");
    repo
}

#[test]
fn a_first_run_goes_to_the_first_stage_with_checks() {
    let repo = later_checks("");
    let status = repo.fz(&[]);
    assert_eq!(status.last_line(), "next: when ready: fearlezz run");
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("stage exploring -> working"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("1 passed"), "{}", out.stdout);
    assert_eq!(
        out.last_line(),
        "next: when ready: fearlezz run --stage look"
    );
    // Only the first: the later stages still wait for the agent to move on.
    let out = repo.fz(&["run"]);
    assert!(!out.stdout.contains(" -> "), "{}", out.stdout);
    assert_eq!(
        out.last_line(),
        "next: when ready: fearlezz run --stage look"
    );

    // Past every stage without one, and never past a check that fails.
    let repo = Repo::new(
        "[check.screens]\nrun = \"false\"\nstage = \"look\"\n",
        &[("src/a.txt", "a")],
    );
    repo.branch("feat/look");
    repo.write("src/a.txt", "b");
    let out = repo.fz(&["run"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("stage exploring -> look"),
        "{}",
        out.stdout
    );
    assert_eq!(
        out.last_line(),
        "next: fix screens, then fearlezz run screens"
    );
}

/// A platform this machine is not, beside the one it stands in for.
const OTHER_PLATFORM: &str = "[platform.here]\nruns-on = \"here\"\ndefault = true\n\n\
                              [platform.other]\nruns-on = \"other\"\nos = \"windows\"\n\n";

#[test]
fn a_first_run_never_skips_a_stage_this_machine_has_checks_in() {
    // A named check's result on work that changed nothing says nothing about the others.
    let repo = later_checks("");
    repo.write("src/a.txt", "a");
    repo.fz(&["run", "screens"]);
    let out = repo.fz(&["run"]);
    assert!(!out.stdout.contains(" -> "), "{}", out.stdout);
    repo.write("src/a.txt", "b");
    let out = repo.fz(&["run"]);
    assert!(
        out.stdout.contains("stage exploring -> working"),
        "{}",
        out.stdout
    );

    // One left to CI has nothing to run here, so its stage is not where a first run starts.
    let repo = Repo::new(
        &format!(
            "{OTHER_PLATFORM}[check.unit]\nrun = \"true\"\nstage = \"working\"\non = [\"other\"]\n\n\
             [check.screens]\nrun = \"true\"\nstage = \"look\"\n"
        ),
        &[("src/a.txt", "a")],
    );
    repo.branch("feat/look");
    repo.write("src/a.txt", "b");
    let out = repo.fz(&["run"]);
    assert!(
        out.stdout.contains("stage exploring -> look")
            && out.stdout.contains("left to CI unit")
            && out.stdout.contains("1 passed"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_first_run_stays_where_exploring_has_checks() {
    // Also when this machine leaves that check to CI: the project gave exploring a check.
    let elsewhere = format!(
        "{OTHER_PLATFORM}[check.quick]\nrun = \"true\"\nstage = \"exploring\"\non = [\"other\"]\n"
    );
    for (more, ran) in [
        (
            "[check.quick]\nrun = \"true\"\nstage = \"exploring\"\n",
            true,
        ),
        (elsewhere.as_str(), false),
    ] {
        let repo = later_checks(more);
        let out = repo.fz(&["run"]);
        assert!(out.ok, "{}{}", out.stdout, out.stderr);
        assert!(!out.stdout.contains(" -> "), "{}", out.stdout);
        assert_eq!(out.stdout.contains("1 passed"), ran, "{}", out.stdout);
        assert!(
            repo.fz(&[]).stdout.contains("stage exploring"),
            "{}",
            out.stdout
        );
    }
}

#[test]
fn only_a_plain_first_run_moves_the_stage_by_itself() {
    // Nothing changed, so there is nothing to prove yet.
    let repo = later_checks("");
    repo.write("src/a.txt", "a");
    let out = repo.fz(&["run"]);
    assert!(!out.stdout.contains(" -> "), "{}", out.stdout);

    // A named check runs where the work stands.
    repo.write("src/a.txt", "b");
    let out = repo.fz(&["run", "unit"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains(" -> "), "{}", out.stdout);

    // Whoever asked for exploring stays there, and hears where the checks are.
    let out = repo.fz(&["run", "--stage", "exploring"]);
    for out in [out, repo.fz(&["run"])] {
        assert!(!out.stdout.contains("-> working"), "{}", out.stdout);
        assert!(
            out.stdout
                .contains("nothing to run in exploring; unit waits in working"),
            "{}",
            out.stdout
        );
        assert_eq!(out.last_line(), "next: fearlezz run --stage working");
    }
}

// Plan

#[test]
fn plan_lists_every_check_once_the_work_changed_something() {
    let repo = repo();
    let out = repo.fz(&["--plan"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(
        !out.stdout.contains("tests"),
        "nothing changed yet: {}",
        out.stdout
    );

    repo.write("src/lib.rs", "fn b() {}\n");
    let out = repo.fz(&["--plan"]);
    for check in ["tests", "screens", "e2e", "docs"] {
        assert!(out.stdout.contains(check), "{check}: {}", out.stdout);
    }
}

#[test]
fn since_refuses_odd_input_instead_of_crashing() {
    let out = repo().fz(&["--since", "2ü"]);
    assert!(!out.ok);
    assert!(out.stderr.contains("is not like 2h"), "{}", out.stderr);
}

#[test]
fn an_unreadable_journal_line_is_skipped_with_a_warning() {
    let repo = repo();
    repo.fz(&["say", "note", "first"]);
    let journals = repo.path(".git/fearlezz/journals");
    let dir = std::fs::read_dir(&journals)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let events = dir.join("events.jsonl");
    let mut text = std::fs::read_to_string(&events).unwrap();
    text.push_str(
        "{\"at\":\"2026-01-01T00:00:00Z\",\"event\":{\"type\":\"from_the_future\"}}\n{\"at\":",
    );
    std::fs::write(&events, text).unwrap();
    let out = repo.fz(&["--all"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(
        out.stderr.contains("skipped 2 unreadable entries"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_deleted_file_counts_as_touched() {
    let repo = repo();
    repo.remove("docs/readme.md");
    let out = repo.fz(&["--plan"]);
    assert!(out.stdout.contains("docs"), "{}", out.stdout);
}

#[test]
fn every_command_ends_with_a_next_line() {
    let repo = repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    // Every command that prints for people; `result`, `compare --json` and errors are for
    // programs or say what to do themselves. `update` is covered in tests/presets.rs.
    for args in [
        vec!["--plan"],
        vec!["run"],
        vec![],
        vec!["--all"],
        vec!["say", "note", "hi"],
        vec!["run", "--stage", "working", "--no-run"],
        vec!["--since", "1h"],
        vec!["setup", "sync"],
        vec!["setup", "down"],
        vec!["say", "ask", "ready?"],
    ] {
        let out = repo.fz(&args);
        assert!(out.ok, "{args:?}: {}", out.stderr);
        assert!(
            out.last_line().starts_with("next: "),
            "{args:?}: {}",
            out.stdout
        );
    }
}

#[test]
fn a_check_runs_its_steps_in_order_and_stops_at_the_first_that_fails() {
    let config = r#"
[check.steps]
run = ["echo one >> .runs/steps", "test ! -e src/broken", "echo three >> .runs/steps"]
stage = "working"
"#;
    let repo = Repo::new(config, &[(".gitignore", ".runs/\n"), ("src/lib.rs", "")]);
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/lib.rs", "fn a() {}\n");
    let out = repo.fz(&["run", "steps"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(runs(&repo.path(".runs/steps")), 2);

    repo.write("src/broken", "x");
    let out = repo.fz(&["run", "steps"]);
    assert!(!out.ok, "{}", out.stdout);
    assert_eq!(
        runs(&repo.path(".runs/steps")),
        3,
        "the third step never ran"
    );
}

#[test]
fn every_step_of_a_check_in_a_folder_runs_there() {
    let config = r#"
[check.steps]
run = ["test -e here", "test -e here"]
stage = "working"
dir = "app"
"#;
    let repo = Repo::new(config, &[("app/here", "")]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("app/here", "x");
    let out = repo.fz(&["run", "steps"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

#[test]
fn a_failed_check_that_joins_commands_with_and_is_told_to_split_them_into_steps() {
    let config = r#"
[check.joined]
run = "true && test ! -e src/broken"
stage = "working"

[check.steps]
run = ["true", "test ! -e src/broken"]
stage = "working"

[check.moved]
run = "cd src && test ! -e broken"
stage = "working"
"#;
    let repo = Repo::new(config, &[("src/lib.rs", "")]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/broken", "x");
    let out = repo.fz(&["run"]);
    assert!(!out.ok, "{}", out.stdout);
    let hint = "  fix: list the commands of check joined as steps, run = [\"true\", \"test ! -e \
                src/broken\"]";
    assert!(out.stdout.contains(hint), "{}", out.stdout);
    // A check already in steps is told nothing of the kind, nor one whose first command
    // changes the shell for the next, which a step of its own would lose.
    assert!(out.stdout.contains("fail moved"), "{}", out.stdout);
    assert_eq!(out.stdout.matches("as steps").count(), 1, "{}", out.stdout);
}

#[test]
fn a_check_needs_at_least_one_step() {
    let repo = Repo::new("[check.a]\nrun = []\nstage = \"working\"\n", &[]);
    let out = repo.fz(&["--plan"]);
    assert!(!out.ok);
    assert!(out.stderr.contains("check a"), "{}", out.stderr);
}

// Run and result store

#[test]
fn run_runs_the_checks_of_the_current_stage_and_earlier() {
    let repo = repo();
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/lib.rs", "fn b() {}\n");
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(runs(&repo.path(".runs/tests")), 1);
    assert_eq!(runs(&repo.path(".runs/docs")), 1, "every check is needed");
    assert_eq!(runs(&repo.path(".runs/screens")), 0, "look comes later");
}

#[test]
fn unchanged_inputs_reuse_the_earlier_result() {
    let repo = repo();
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.fz(&["run"]);
    let out = repo.fz(&["run"]);
    assert_eq!(runs(&repo.path(".runs/tests")), 1);
    assert!(out.stdout.contains("2 reused"), "{}", out.stdout);

    repo.write("docs/readme.md", "other\n");
    repo.fz(&["run", "tests"]);
    assert_eq!(
        runs(&repo.path(".runs/tests")),
        1,
        "docs are not an input of tests"
    );

    repo.write("src/lib.rs", "fn c() {}\n");
    repo.fz(&["run", "tests"]);
    assert_eq!(runs(&repo.path(".runs/tests")), 2);
}

#[test]
fn a_negated_input_leaves_what_it_matches_out_until_a_later_input_takes_it_back() {
    let config = r#"
[check.tests]
run = "echo run >> .runs/tests"
stage = "working"
inputs = ["src/**", "!src/gen/**", "src/gen/keep.rs"]
"#;
    let repo = Repo::new(
        config,
        &[
            (".gitignore", ".runs/\n"),
            ("src/lib.rs", "fn a() {}\n"),
            ("src/gen/out.rs", "fn g() {}\n"),
            ("src/gen/keep.rs", "fn k() {}\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.fz(&["run", "tests"]);
    assert_eq!(runs(&repo.path(".runs/tests")), 1);

    repo.write("src/gen/out.rs", "fn h() {}\n");
    repo.fz(&["run", "tests"]);
    assert_eq!(
        runs(&repo.path(".runs/tests")),
        1,
        "src/gen/out.rs is negated, so not an input"
    );

    repo.write("src/gen/keep.rs", "fn l() {}\n");
    repo.fz(&["run", "tests"]);
    assert_eq!(
        runs(&repo.path(".runs/tests")),
        2,
        "the later src/gen/keep.rs takes it back"
    );
}

/// `whole` sets no inputs, so it reads the whole tree outside `no_proof`; `src` reads `src/**`.
fn no_proof_repo() -> Repo {
    let config = r#"
no_proof = ["docs/**"]

[check.whole]
run = "echo run >> .runs/whole"
stage = "working"

[check.src]
run = "echo run >> .runs/src"
stage = "working"
inputs = ["src/**"]
"#;
    let repo = Repo::new(
        config,
        &[
            (".gitignore", ".runs/\n"),
            ("src/lib.rs", "fn a() {}\n"),
            ("build.txt", "one\n"),
            ("docs/readme.md", "docs\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo
}

#[test]
fn a_check_without_inputs_reruns_after_a_change_to_any_file_outside_no_proof() {
    let repo = no_proof_repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    assert!(repo.fz(&["run"]).ok);
    assert_eq!(runs(&repo.path(".runs/whole")), 1);

    repo.write("build.txt", "two\n");
    assert!(repo.fz(&["run"]).ok);
    assert_eq!(runs(&repo.path(".runs/whole")), 2, "build.txt is read");
}

#[test]
fn an_edit_only_to_a_no_proof_file_reuses_every_result() {
    let repo = no_proof_repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    assert!(repo.fz(&["run"]).ok);
    repo.write("docs/readme.md", "other\n");
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("2 reused"), "{}", out.stdout);
    assert_eq!(runs(&repo.path(".runs/whole")), 1);
    assert_eq!(runs(&repo.path(".runs/src")), 1);
}

#[test]
fn a_check_with_inputs_reuses_while_its_inputs_stay_the_same() {
    let repo = no_proof_repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    assert!(repo.fz(&["run"]).ok);
    repo.write("build.txt", "two\n");
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}", out.stdout);
    assert_eq!(runs(&repo.path(".runs/src")), 1, "{}", out.stdout);
    assert_eq!(runs(&repo.path(".runs/whole")), 2, "{}", out.stdout);
}

#[test]
fn every_check_is_needed_whatever_its_inputs() {
    let repo = no_proof_repo();
    repo.write("build.txt", "two\n");
    let out = repo.fz(&["--plan"]);
    assert!(out.stdout.contains("src"), "{}", out.stdout);
    repo.fz(&["run"]);
    assert_eq!(runs(&repo.path(".runs/src")), 1);
}

#[test]
fn reuse_survives_a_commit() {
    let repo = repo();
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.fz(&["run", "tests"]);
    repo.commit("work");
    repo.fz(&["run", "tests"]);
    assert_eq!(runs(&repo.path(".runs/tests")), 1);
}

#[test]
fn a_check_only_sees_the_env_vars_it_declares() {
    let config = r#"
[check.env]
run = "echo \"seen=$SECRET_THING declared=$MODE\" > \"$FEARLEZZ_OUT/env.txt\"; echo '{\"kind\":\"text\",\"file\":\"env.txt\"}' > \"$FEARLEZZ_OUT/proof.jsonl\""
stage = "working"
inputs = ["**"]
env = ["MODE"]
"#;
    let repo = Repo::new(config, &[("a.txt", "a")]);
    repo.branch("feat/env");
    repo.write("a.txt", "b");
    let out = repo.fz_env(
        &["run", "env"],
        &[("SECRET_THING", "leak"), ("MODE", "fast")],
    );
    assert!(out.ok, "{}", out.stderr);
    let result: serde_json::Value =
        serde_json::from_str(&repo.fz(&["--check", "env"]).stdout).unwrap();
    let dir = std::path::Path::new(result["dir"].as_str().unwrap());
    let seen = std::fs::read_to_string(dir.join("env.txt")).unwrap();
    assert_eq!(seen.trim(), "seen= declared=fast");
}

#[test]
fn a_declared_env_var_is_an_input() {
    let config = "[check.env]\nrun = \"echo run >> .runs/env\"\nstage = \"working\"\ninputs = [\"a.txt\"]\nenv = [\"MODE\"]\n";
    let repo = Repo::new(config, &[(".gitignore", ".runs/\n"), ("a.txt", "a")]);
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/env");
    repo.write("a.txt", "b");
    repo.fz_env(&["run", "env"], &[("MODE", "fast")]);
    repo.fz_env(&["run", "env"], &[("MODE", "fast")]);
    repo.fz_env(&["run", "env"], &[("MODE", "slow")]);
    assert_eq!(runs(&repo.path(".runs/env")), 2);
}

#[test]
fn proof_items_and_the_log_are_recorded_with_the_result() {
    let repo = repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    let out = repo.fz(&["run", "screens"]);
    assert!(out.ok, "{}", out.stderr);
    let result = repo.fz(&["--check", "screens"]);
    let json: serde_json::Value = serde_json::from_str(&result.stdout).unwrap();
    assert_eq!(json["outcome"], "passed");
    assert_eq!(json["proofs"][0]["kind"], "screen");
    assert_eq!(json["exit_code"], 0);
    assert!(json["tree"].as_str().unwrap().len() >= 40);
    let dir = std::path::PathBuf::from(json["dir"].as_str().unwrap());
    assert_eq!(
        std::fs::read_to_string(dir.join("home.txt")).unwrap(),
        "shot\n"
    );
}

#[test]
fn a_failure_shows_its_tail_and_says_what_to_fix() {
    let repo = repo();
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/broken", "x");
    let out = repo.fz(&["run"]);
    assert!(!out.ok, "a failed check fails the command");
    assert!(out.stdout.contains("fail tests"), "{}", out.stdout);
    assert!(out.last_line().contains("tests"), "{}", out.stdout);
    assert!(out.lines().len() <= 12, "{}", out.stdout);
}

#[test]
fn a_failure_is_never_hidden_by_an_earlier_pass_on_the_same_inputs() {
    // `flaky` reads `.runs/mode`, which is not an input: same inputs, different result.
    let config = "[check.flaky]\nrun = \"echo run >> .runs/flaky; test \\\"$(cat .runs/mode)\\\" = pass\"\nstage = \"working\"\ninputs = [\"a.txt\"]\n";
    let repo = Repo::new(config, &[(".gitignore", ".runs/\n"), ("a.txt", "a")]);
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/flaky");
    repo.write("a.txt", "b");
    repo.write(".runs/mode", "pass");
    assert!(repo.fz(&["run", "flaky"]).ok);
    repo.write(".runs/mode", "fail");
    repo.fz(&["run", "flaky", "--fresh"]);
    repo.write(".runs/mode", "pass");
    let out = repo.fz(&["run", "flaky"]);
    assert_eq!(
        runs(&repo.path(".runs/flaky")),
        3,
        "after a failure the pass is not reused"
    );
    assert!(out.stdout.contains("unstable"), "{}", out.stdout);
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let status = repo.fz(&[]);
    assert!(status.stdout.contains("unstable"), "{}", status.stdout);
    // Running again on the same inputs cannot clear it, so next says what can.
    assert!(
        status.last_line().starts_with("next: make flaky stable"),
        "{}",
        status.stdout
    );
}

#[test]
fn another_worktree_reuses_results_but_keeps_its_own_journal() {
    let repo = repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("work");
    repo.fz(&["run", "tests"]);
    repo.fz(&["say", "note", "first branch note"]);

    let other = repo.worktree("feat/y");
    let out = other.fz(&["run", "tests"]);
    assert!(out.stdout.contains("1 reused"), "{}", out.stdout);
    let status = other.fz(&[]);
    assert!(status.stdout.contains("feat/y"), "{}", status.stdout);
    assert!(
        !status.stdout.contains("first branch note"),
        "{}",
        status.stdout
    );
}

// Ready to merge

const READY: &str = "next: all proof is in: ready to merge";
const FINAL: &[&str] = &["run", "--stage", "merge", "--reason", "done"];

/// A branch with a committed change that the checks read.
fn committed_change() -> Repo {
    let repo = repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    repo
}

#[test]
fn ready_needs_only_proof_of_a_committed_change() {
    let repo = committed_change();
    let out = repo.fz(FINAL);
    assert!(out.ok, "{}", out.stdout);
    assert_eq!(out.last_line(), READY);
}

#[test]
fn ready_needs_everything_committed() {
    let repo = committed_change();
    repo.write("src/lib.rs", "fn c() {}\n");
    let out = repo.fz(FINAL);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.last_line().contains("commit"), "{}", out.stdout);

    repo.commit("the rest");
    let status = repo.fz(&[]);
    assert_eq!(status.last_line(), READY, "{}", status.stdout);
}

#[test]
fn a_journal_from_before_claims_were_removed_still_reads() {
    let repo = committed_change();
    repo.fz(&["say", "note", "first"]);
    let events = repo.path(".git/fearlezz/journals/feat%2Fx/events.jsonl");
    let mut text = std::fs::read_to_string(&events).unwrap();
    for line in [
        r#"{"at":"2026-01-01T00:00:00Z","type":"started","kind":"bug","goal":"the goal"}"#,
        r#"{"at":"2026-01-01T00:00:00Z","type":"claim","id":"c1","text":"works","check":null}"#,
        r#"{"at":"2026-01-01T00:00:00Z","type":"link","claim":"c1","check":"tests"}"#,
    ] {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&events, text).unwrap();
    let out = repo.fz(FINAL);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stderr.is_empty(), "{}", out.stderr);
    assert_eq!(out.last_line(), READY);
}

#[test]
fn a_journal_from_before_approvals_were_removed_still_reads() {
    let repo = committed_change();
    repo.fz(&["say", "note", "first"]);
    let events = repo.path(".git/fearlezz/journals/feat%2Fx/events.jsonl");
    let mut text = std::fs::read_to_string(&events).unwrap();
    for line in [
        r#"{"at":"2026-01-01T00:00:00Z","type":"approve","check":"tests","key":"k","said":"ship it"}"#,
        r#"{"at":"2026-01-01T00:00:00Z","type":"approve","check":"tests","key":"k","said":"ok","by":"lead","url":"https://github.com/o/r/pull/7#issuecomment-1"}"#,
    ] {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&events, text).unwrap();
    let out = repo.fz(FINAL);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stderr.is_empty(), "{}", out.stderr);
    assert_eq!(out.last_line(), READY);
    let since = repo.fz_env(&["--since", "1000d"], &[]);
    assert!(!since.stdout.contains("approved"), "{}", since.stdout);
}

#[test]
fn say_has_no_claims_anymore() {
    let repo = committed_change();
    for args in [
        vec!["say", "start", "--kind", "feature"],
        vec!["say", "claim", "works"],
        vec!["say", "link", "c1", "tests"],
    ] {
        assert!(!repo.fz(&args).ok, "{args:?}");
    }
}

#[test]
fn only_a_final_run_of_the_whole_work_answers_for_it() {
    let repo = committed_change();
    assert!(repo.fz(&["run", "--stage", "working", "--reason", "x"]).ok);

    repo.fz(&["run", "--stage", "merge", "--no-run"]);
    let named = repo.fz(&["run", "tests"]);
    assert!(named.ok, "{}", named.stdout);
}

// Stages

#[test]
fn the_final_stage_counts_what_this_work_already_passed_and_says_from_when() {
    let repo = committed_change();
    assert!(repo.fz(&["run", "--stage", "working"]).ok);
    let later = jiff::Timestamp::now() + jiff::SignedDuration::from_secs(20 * 60 + 20);
    let out = repo.fz_env(FINAL, &[("FEARLEZZ_NOW", &later.to_string())]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(out.last_line(), READY);
    assert_eq!(runs(&repo.path(".runs/tests")), 1, "not run again");
    assert_eq!(runs(&repo.path(".runs/e2e")), 1);
    let said = |id: &str| {
        let line = format!("reused {id}: this work passed it 20 min ago on the same inputs");
        out.lines().iter().filter(|l| **l == line).count()
    };
    let said = (said("tests"), said("docs"), said("e2e"));
    assert_eq!(said, (1, 1, 0), "{}", out.stdout);

    let out = repo.fz(&["run", "--fresh"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(runs(&repo.path(".runs/tests")), 2, "--fresh runs all");
    assert!(!out.stdout.contains("reused tests"), "{}", out.stdout);
}

#[test]
fn the_final_stage_never_counts_a_pass_of_other_work() {
    let repo = committed_change();
    repo.fz(&["run", "tests"]);
    let other = repo.worktree("feat/y");
    std::fs::create_dir_all(other.root.join(".runs")).unwrap();
    // While working it is taken over, as before; for the last stage the work passes itself.
    assert!(other.fz(&["run", "tests"]).stdout.contains("1 reused"));
    let out = other.fz(FINAL);
    assert_eq!(out.last_line(), READY, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(runs(&other.root.join(".runs/tests")), 1, "{}", out.stdout);
}

/// Only people who can write to the repository are trusted with their own results.
#[test]
fn the_final_stage_counts_nothing_of_a_pull_request_from_a_fork() {
    for (answer, fresh) in [
        (r#""isCrossRepository":false"#, false),
        (r#""isCrossRepository":true,"number":7"#, true),
        // Whether it is one is not known.
        (r#""number":7"#, true),
    ] {
        let repo = committed_change();
        let path = repo.fake_gh(&format!(
            r#"printf '{{"title":"feat: a","state":"OPEN",{answer}}}'"#
        ));
        let env = [("PATH", path.as_str())];
        assert!(repo.fz_env(&["run", "--stage", "working"], &env).ok);
        repo.fz_env(&["run", "--stage", "merge", "--no-run"], &env);
        let status = repo.fz_env(&[], &env);
        assert_eq!(
            status.stdout.contains("needs a fresh run"),
            fresh,
            "{answer}: {}",
            status.stdout
        );
        let out = repo.fz_env(&["run"], &env);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        let ran = 1 + usize::from(fresh);
        assert_eq!(runs(&repo.path(".runs/tests")), ran, "{answer}");
        // What it passed at the last stage itself holds.
        repo.fz_env(&["run"], &env);
        assert_eq!(runs(&repo.path(".runs/tests")), ran, "{answer}");
    }
}

/// `gh` doing `first` while working and `then` at the last stage; whether `tests` ran again.
fn runs_again(first: &str, then: &str) -> bool {
    runs_again_after("working", first, then)
}

/// As [`runs_again`], with the first run at `stage`.
fn runs_again_after(stage: &str, first: &str, then: &str) -> bool {
    let repo = committed_change();
    let path = repo.fake_gh(". .runs/gh-says");
    let cache = repo.path(".runs/cache");
    repo.write(".runs/gh-says", first);
    let before = repo.fz_env(&["run", "--stage", stage], &[("PATH", &path)]);
    assert!(before.ok, "{}\n{}", before.stdout, before.stderr);
    repo.write(".runs/gh-says", then);
    // Another cache folder, as if the kept answer were a minute old.
    let env = [
        ("PATH", path.as_str()),
        ("XDG_CACHE_HOME", cache.to_str().unwrap()),
    ];
    let out = repo.fz_env(FINAL, &env);
    // With an open pull request it also says how to wait for it.
    let ready = out.last_line().starts_with(READY);
    assert!(ready, "{}\n{}", out.stdout, out.stderr);
    runs(&repo.path(".runs/tests")) == 2
}

#[test]
fn a_pass_keeps_whether_it_was_made_on_a_fork() {
    let numbered = |number: u32, state: &str, fork: bool| {
        format!(
            r#"echo '{{"number":{number},"title":"feat: a","state":"{state}","isCrossRepository":{fork}}}'"#
        )
    };
    let pull = |state: &str, fork: bool| numbered(7, state, fork);
    let down = "echo 'no network' >&2; exit 1";
    // Closed since, so the branch has no open pull request any more.
    assert!(runs_again(&pull("OPEN", true), &pull("CLOSED", true)));
    // Closed or merged before the first run: GitHub still says whose branch it is.
    for state in ["CLOSED", "MERGED"] {
        assert!(runs_again(&pull(state, true), &pull(state, true)));
        assert!(!runs_again(&pull(state, false), &pull(state, false)));
    }
    assert!(runs_again(down, &pull("OPEN", false)));
    assert!(runs_again(&pull("CLOSED", false), &pull("OPEN", true)));
    // What was known stays known when GitHub does not answer.
    assert!(!runs_again(&pull("OPEN", false), down));
    // A journal can go on over branches: a fork's last stage answers for the fork alone.
    let at_last = |then: &str| runs_again_after("merge", &pull("OPEN", true), then);
    assert!(at_last(&pull("OPEN", false)));
    assert!(at_last(&numbered(8, "OPEN", true)), "another fork");
    assert!(at_last(down), "it may be other work now");
    assert!(!at_last(&pull("OPEN", true)));
    assert!(!at_last(&pull("CLOSED", true)));
    // Nor does the project's own last stage answer for a fork.
    let own = pull("OPEN", false);
    assert!(runs_again_after("merge", &own, &pull("OPEN", true)));
    assert!(!runs_again_after("merge", &own, down));
}

/// Where Fearlezz cannot tell a fork from the project's own work, nothing counts as its own.
#[test]
fn work_on_a_remote_that_cannot_be_asked_runs_again_at_the_final_stage() {
    for (name, url, again) in [
        ("origin", "/srv/git/widget.git", false),
        ("origin", "file:///srv/git/widget.git", false),
        ("origin", "git@github-work:acme/widget.git", true),
        ("origin", "https://someone@github.com/acme/widget.git", true),
        ("origin", "https://git.example.com/acme/widget.git", true),
        ("upstream", "https://github.com/acme/widget.git", true),
    ] {
        let repo = committed_change();
        repo.git(&["remote", "add", name, url]);
        assert!(repo.fz(&["run", "--stage", "working"]).ok);
        let out = repo.fz(FINAL);
        assert!(out.ok, "{url}: {}\n{}", out.stdout, out.stderr);
        let ran = runs(&repo.path(".runs/tests"));
        assert_eq!(ran, 1 + usize::from(again), "{name} {url}");
    }
}

#[test]
fn a_newer_pass_of_other_work_does_not_hide_the_works_own() {
    let repo = committed_change();
    repo.fz(&["run", "tests"]);
    let other = repo.worktree("feat/y");
    std::fs::create_dir_all(other.root.join(".runs")).unwrap();
    assert_eq!(other.fz(FINAL).last_line(), READY);
    assert_eq!(repo.fz(FINAL).last_line(), READY);
    assert_eq!(runs(&repo.path(".runs/tests")), 1);
}

#[test]
fn going_back_a_stage_is_allowed_and_keeps_the_reason() {
    let repo = repo();
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&[
        "run",
        "--stage",
        "working",
        "--reason",
        "screens look wrong",
        "--no-run",
    ]);
    assert!(out.ok, "{}", out.stderr);
    let status = repo.fz(&[]);
    assert!(status.stdout.contains("working"), "{}", status.stdout);
    assert!(
        status.stdout.contains("screens look wrong"),
        "{}",
        status.stdout
    );
}

// Status

#[test]
fn status_is_short_and_shows_the_last_note() {
    let repo = repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.fz(&["run"]);
    repo.fz(&["say", "note", "waiting on the server fix"]);
    let out = repo.fz(&[]);
    assert!(out.lines().len() <= 12, "{}", out.stdout);
    assert!(
        out.stdout.contains("waiting on the server fix"),
        "{}",
        out.stdout
    );
}

#[test]
fn status_says_why_a_check_is_stale() {
    let repo = repo();
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.fz(&["run"]);
    repo.write("src/lib.rs", "fn c() {}\n");
    let out = repo.fz(&[]);
    assert!(out.stdout.contains("stale"), "{}", out.stdout);
    assert!(out.stdout.contains("src/lib.rs"), "{}", out.stdout);
}

#[test]
fn waiting_for_the_developer_puts_the_journal_first() {
    let repo = repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.fz(&["run"]);
    let other = repo.worktree("feat/waiting");
    other.fz(&["say", "ask", "Is the flash too long?"]);
    let all = repo.fz(&["--all"]);
    let first = all.lines()[0];
    assert!(
        first.contains("needs you") && first.contains("feat/waiting"),
        "{}",
        all.stdout
    );
    assert!(
        all.stdout.contains("Is the flash too long?"),
        "{}",
        all.stdout
    );
    let own = other.fz(&[]);
    assert!(own.last_line().contains("waiting"), "{}", own.stdout);
}

#[test]
fn since_shows_what_happened_after_a_moment() {
    let repo = repo();
    repo.fz_env(
        &["say", "note", "old note"],
        &[("FEARLEZZ_NOW", "2026-11-10T08:00:00Z")],
    );
    repo.fz_env(
        &["say", "note", "new note"],
        &[("FEARLEZZ_NOW", "2026-11-10T12:00:00Z")],
    );
    let out = repo.fz_env(
        &["--since", "2h"],
        &[("FEARLEZZ_NOW", "2026-11-10T13:00:00Z")],
    );
    assert!(out.ok, "{}", out.stderr);
    assert!(out.stdout.contains("new note"), "{}", out.stdout);
    assert!(!out.stdout.contains("old note"), "{}", out.stdout);
}

// Overview

#[test]
fn the_overview_of_every_journal_is_text_and_writes_no_page() {
    let repo = repo();
    repo.fz(&["say", "note", "main work"]);
    let other = repo.worktree("feat/waiting");
    other.fz(&["say", "ask", "Pick a variant"]);
    let out = repo.fz(&["--all"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(out.stdout.contains("feat/x"), "{}", out.stdout);
    assert!(out.stdout.contains("feat/waiting"), "{}", out.stdout);
    assert!(out.stdout.contains("Pick a variant"), "{}", out.stdout);
    assert!(!out.stdout.contains("wrote"), "{}", out.stdout);
    assert!(!repo.path(".git/fearlezz/overview.html").exists());
    // Only the host has a page.
    assert!(!repo.fz(&["--page"]).ok);
}

#[test]
fn a_detached_head_needs_a_journal_name() {
    let repo = repo();
    repo.git(&["checkout", "-q", "--detach"]);
    let out = repo.fz(&[]);
    assert!(!out.ok);
    assert!(out.stderr.contains("detached"), "{}", out.stderr);
    let out = repo.fz_env(
        &["say", "note", "from ci"],
        &[("FEARLEZZ_JOURNAL", "ci/42")],
    );
    assert!(out.ok, "{}", out.stderr);
    let all = repo.fz(&["--all"]);
    assert!(all.stdout.contains("ci/42"), "{}", all.stdout);
}

#[test]
fn output_into_a_closed_pipe_ends_quietly() {
    let repo = repo();
    let fz = assert_cmd::cargo::cargo_bin("fearlezz");
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!(
            "'{}' --plan | head -c 1 >/dev/null; '{}' --help | head -c 1 >/dev/null",
            fz.display(),
            fz.display()
        ))
        .current_dir(&repo.root)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
}

/// The result records stored for each set of inputs, by key.
fn stored(repo: &Repo) -> std::collections::BTreeMap<String, usize> {
    let root = repo.path(".git/fearlezz/results");
    std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let n = std::fs::read_dir(e.path())
                .unwrap()
                .flatten()
                .filter(|f| f.path().extension().is_some_and(|x| x == "json"))
                .count();
            (e.file_name().to_string_lossy().to_string(), n)
        })
        .collect()
}

#[test]
fn old_results_are_cleaned_up_but_what_is_read_stays() {
    let config = "[check.c]\nrun = \"test \\\"$(cat .runs/mode)\\\" = pass\"\nstage = \"working\"\ninputs = [\"a.txt\"]\n";
    let repo = Repo::new(config, &[(".gitignore", ".runs/\n"), ("a.txt", "a")]);
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let day =
        |n: i64| (jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * n)).to_string();
    let run = |mode: &str, at: &str| {
        repo.write(".runs/mode", mode);
        repo.fz_env(&["run", "c", "--fresh"], &[("FEARLEZZ_NOW", at)]);
    };
    for mode in ["pass", "fail", "pass", "pass"] {
        run(mode, &day(0));
    }
    assert_eq!(stored(&repo).values().copied().collect::<Vec<_>>(), [4]);

    // A day later the cleanup runs: the latest result, which is the latest pass, and the
    // latest fail stay, so the check is still known to be unstable.
    run("pass", &day(2));
    assert_eq!(stored(&repo).values().copied().collect::<Vec<_>>(), [2]);
    assert!(repo.fz(&[]).stdout.contains("unstable"));

    // Other inputs nobody ran for 30 days go; the ones the journal points at stay.
    let first = stored(&repo).into_keys().next().unwrap();
    repo.write("a.txt", "b");
    run("pass", &day(2));
    repo.write("a.txt", "a");
    run("pass", &day(40));
    let keys: Vec<String> = stored(&repo).into_keys().collect();
    assert_eq!(keys, [first]);
}

// The command line

#[test]
fn an_unknown_subcommand_names_this_fearlezz_so_an_older_one_on_path_shows() {
    let repo = repo();
    let out = repo.fz(&["setp"]);
    assert!(!out.ok);
    assert!(
        out.stderr.contains("unrecognized subcommand 'setp'"),
        "{}",
        out.stderr
    );
    let exe = assert_cmd::cargo::cargo_bin("fearlezz");
    let line = format!(
        "this is Fearlezz {} at {}",
        env!("CARGO_PKG_VERSION"),
        exe.display()
    );
    assert!(out.stderr.contains(&line), "{}", out.stderr);
    assert!(out.stderr.contains("which -a fearlezz"), "{}", out.stderr);
    let code = assert_cmd::Command::cargo_bin("fearlezz")
        .unwrap()
        .arg("setp")
        .output()
        .unwrap()
        .status
        .code();
    assert_eq!(code, Some(2), "clap's exit code");

    // Help and the version stay as clap prints them.
    let out = repo.fz(&["--help"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(out.stdout.contains("Usage: fearlezz"), "{}", out.stdout);
    assert!(!out.stdout.contains("which -a"), "{}", out.stdout);
    let out = repo.fz(&["--version"]);
    assert!(out.ok, "{}", out.stderr);
    assert_eq!(
        out.stdout,
        format!("fearlezz {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(out.stderr.is_empty(), "{}", out.stderr);
}

#[test]
fn fearlezz_alone_says_where_the_work_stands_and_teaches_the_first_step() {
    let repo = repo();
    let out = repo.fz(&[]);
    assert!(out.ok, "{}", out.stderr);
    assert!(
        out.last_line()
            .starts_with("next: make a change; fearlezz --plan shows the proof it will need"),
        "{}",
        out.stdout
    );
}

#[test]
fn run_with_a_stage_moves_and_runs_and_no_run_only_moves() {
    let repo = repo();
    repo.write("src/lib.rs", "fn b() {}\n");
    let out = repo.fz(&["run", "--stage", "working", "--no-run"]);
    assert!(
        out.stdout.contains("stage exploring -> working"),
        "{}",
        out.stdout
    );
    assert_eq!(runs(&repo.path(".runs/tests")), 0);
    assert!(out.last_line().starts_with("next: "), "{}", out.stdout);

    let out = repo.fz(&["run", "--stage", "look"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(
        out.stdout.contains("stage working -> look"),
        "{}",
        out.stdout
    );
    assert_eq!(runs(&repo.path(".runs/tests")), 1);
}

#[test]
fn views_of_the_work_do_not_combine_and_no_run_needs_a_stage() {
    let repo = repo();
    assert!(!repo.fz(&["--all", "--plan"]).ok);
    assert!(!repo.fz(&["run", "--no-run"]).ok);
    assert!(!repo.fz(&["--all", "run"]).ok);
}

// Tools

/// A check whose tool is missing; `node_modules` and `.venv` are ignored, as in real projects.
fn missing_tool() -> Repo {
    let repo = Repo::new(
        "[check.lint]\nrun = \"lintr src\"\nstage = \"working\"\ninputs = [\"src/**\"]\n",
        &[
            (".gitignore", "node_modules/\n.venv/\n"),
            ("src/lib.rs", "fn a() {}\n"),
        ],
    );
    repo.branch("feat/x");
    repo
}

/// Puts an executable `lintr` that passes into `folder`.
fn install_tool(repo: &Repo, folder: &str) {
    executable(
        &repo.path(&format!("{folder}/lintr")),
        "#!/bin/sh\nexit 0\n",
    );
}

#[test]
fn a_missing_tool_is_named_with_how_to_get_it() {
    let repo = missing_tool();
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok);
    assert!(
        out.stdout.contains("fail lint: lintr was not found"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("install lintr"), "{}", out.stdout);
}

#[test]
fn tools_in_the_project_folders_are_found() {
    for folder in ["node_modules/.bin", ".venv/bin"] {
        let repo = missing_tool();
        install_tool(&repo, folder);
        let out = repo.fz(&["run", "lint"]);
        assert!(out.ok, "{folder}: {}{}", out.stdout, out.stderr);
    }
}

#[test]
fn tools_in_the_project_folders_of_a_checks_dir_are_found() {
    // A project in a folder keeps its own packages there, such as a web app in `app/`.
    for folder in ["node_modules/.bin", ".venv/bin"] {
        let repo = Repo::new(
            "[check.lint]\nrun = \"lintr .\"\ndir = \"app\"\nstage = \"working\"\n",
            &[
                (".gitignore", "node_modules/\n.venv/\n"),
                ("app/main.ts", "export {};\n"),
            ],
        );
        repo.branch("feat/x");
        // The root's own tool of the same name fails, so the check passes only when the
        // folder's comes first.
        install_tool(&repo, folder);
        repo.write(&format!("{folder}/lintr"), "#!/bin/sh\nexit 1\n");
        install_tool(&repo, &format!("app/{folder}"));
        let out = repo.fz(&["run", "lint"]);
        assert!(out.ok, "{folder}: {}{}", out.stdout, out.stderr);
    }
}

#[test]
fn a_command_the_shell_could_not_start_never_makes_the_check_unstable() {
    // A script whose interpreter is missing says so in its own words (`env: 'node': No such
    // file or directory`), with the shell's code for a command it could not find.
    let repo = Repo::new(
        "[check.lint]\nstage = \"working\"\nrun = \"test -f .ok || { echo \\\"env: 'node': No such file or directory\\\" >&2; exit 127; }\"\n",
        &[(".gitignore", ".ok\n")],
    );
    assert!(!repo.fz(&["run", "lint"]).ok);
    std::fs::write(repo.path(".ok"), "").unwrap();
    let out = repo.fz(&["run", "lint"]);
    assert!(out.ok, "{}{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("unstable"), "{}", out.stdout);
    assert!(!repo.fz(&[]).stdout.contains("unstable"));
}

#[test]
fn installing_a_missing_tool_does_not_make_the_check_unstable() {
    let repo = missing_tool();
    assert!(!repo.fz(&["run", "lint"]).ok);
    install_tool(&repo, "node_modules/.bin");
    let out = repo.fz(&["run", "lint"]);
    assert!(out.ok, "{}{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("unstable"), "{}", out.stdout);
    assert!(!repo.fz(&[]).stdout.contains("unstable"));
}

#[test]
fn checks_see_the_toolchain_rustup_was_told_to_use() {
    let repo = Repo::new(
        "[check.rust]\nrun = 'test \"$RUSTUP_TOOLCHAIN\" = stable'\nstage = \"working\"\ninputs = [\"src/**\"]\n",
        &[("src/lib.rs", "fn a() {}\n")],
    );
    let out = repo.fz_env(&["run", "rust"], &[("RUSTUP_TOOLCHAIN", "stable")]);
    assert!(out.ok, "{}{}", out.stdout, out.stderr);
}

#[test]
fn a_check_with_each_runs_once_in_every_project_folder() {
    // `each` names the file that marks a project; the check runs in every folder holding one
    // that is not inside another such folder. Each run is its own check, `<id>/<folder>`,
    // which a project tunes like any check.
    let config = r#"
[check.build]
run = "test -f here"
stage = "working"
each = "project.txt"

[check."build/b"]
run = "test -f other"
"#;
    for shell in ["", "\n[env]\nshell = \"env\"\n"] {
        let repo = Repo::new(
            &format!("{config}{shell}"),
            &[
                ("a/project.txt", ""),
                ("a/here", ""),
                ("a/inner/project.txt", ""),
                ("b/project.txt", ""),
                ("b/other", ""),
            ],
        );
        repo.branch("feat/x");
        repo.write("a/x", "\n");
        let plan = repo.fz(&["--plan"]);
        assert!(plan.ok, "{}{}", plan.stdout, plan.stderr);
        for id in ["build/a", "build/b"] {
            assert!(plan.stdout.contains(id), "{id}: {}", plan.stdout);
        }
        assert!(!plan.stdout.contains("build/a/inner"), "{}", plan.stdout);
        assert!(!plan.stdout.contains("build "), "{}", plan.stdout);
        let out = repo.fz(&["run", "--stage", "working"]);
        assert!(out.ok, "{shell}: {}{}", out.stdout, out.stderr);
    }
}

#[test]
fn a_check_with_each_in_a_project_at_the_root_keeps_its_name() {
    let repo = Repo::new(
        "[check.build]\nrun = \"test -f here\"\nstage = \"working\"\neach = \"project.txt\"\n",
        &[("project.txt", ""), ("here", ""), ("tools/project.txt", "")],
    );
    repo.branch("feat/x");
    repo.write("x", "\n");
    let plan = repo.fz(&["--plan"]);
    assert!(plan.stdout.contains("build"), "{}", plan.stdout);
    assert!(!plan.stdout.contains("build/"), "{}", plan.stdout);
    assert!(repo.fz(&["run", "--stage", "working"]).ok);
}

#[test]
fn each_folder_keeps_its_own_result_when_the_command_is_the_same() {
    // The copies differ only in their folder, so the folder is part of what a result is
    // reused by: one folder passing never shows the other as passed.
    let repo = Repo::new(
        "[check.build]\nrun = \"test -f here\"\nstage = \"working\"\neach = \"project.txt\"\n",
        &[("a/project.txt", ""), ("a/here", ""), ("b/project.txt", "")],
    );
    repo.branch("feat/x");
    repo.write("a/x", "\n");
    let out = repo.fz(&["run", "--stage", "working"]);
    assert!(!out.ok, "{}", out.stdout);
    let outcome = |id: &str| {
        let check = repo.fz(&["--check", id]);
        let json: serde_json::Value = serde_json::from_str(&check.stdout).unwrap();
        json["outcome"].as_str().unwrap().to_string()
    };
    assert_eq!(outcome("build/a"), "passed");
    assert_eq!(outcome("build/b"), "failed");
}

#[test]
fn each_cargo_project_is_a_manifest_no_workspace_above_names() {
    // The root workspace's members are its business; a workspace of its own below the root is
    // a project, as is a crate the root workspace excludes.
    let repo = Repo::new(
        "[check.build]\nrun = \"true\"\nstage = \"working\"\neach = \"Cargo.toml\"\n",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/old\"]\n",
            ),
            ("crates/app/Cargo.toml", "[package]\nname = \"app\"\n"),
            ("crates/old/Cargo.toml", "[package]\nname = \"old\"\n"),
            ("ee/Cargo.toml", "[workspace]\nmembers = [\"host\"]\n"),
            ("ee/host/Cargo.toml", "[package]\nname = \"host\"\n"),
        ],
    );
    repo.branch("feat/x");
    repo.write("x", "\n");
    let plan = repo.fz(&["--plan"]);
    assert!(plan.ok, "{}{}", plan.stdout, plan.stderr);
    for id in ["build/ee", "build/crates/old"] {
        assert!(plan.stdout.contains(id), "{id}: {}", plan.stdout);
    }
    for id in ["build/crates/app", "build/ee/host"] {
        assert!(!plan.stdout.contains(id), "{id}: {}", plan.stdout);
    }
}

#[test]
fn a_check_runs_in_the_folder_its_dir_names() {
    let repo = Repo::new(
        "[check.inner]\nrun = \"test -f here\"\nstage = \"working\"\ndir = \"sub\"\n",
        &[("sub/here", "")],
    );
    repo.branch("feat/x");
    repo.write("x", "\n");
    let out = repo.fz(&["run", "--stage", "working"]);
    assert!(out.ok, "{}{}", out.stdout, out.stderr);

    for (config, said) in [
        (
            "[check.inner]\nrun = \"true\"\nstage = \"working\"\ndir = \"../up\"\n",
            "name a folder inside the repository",
        ),
        (
            "[check.inner]\nrun = \"true\"\nstage = \"working\"\neach = 1\n",
            "each names the file that marks a project folder",
        ),
        (
            "[check.build]\nrun = \"true\"\nstage = \"working\"\neach = \"project.txt\"\n\n[check.\"build/gone\"]\nstage = \"look\"\n",
            "[check.\"build/gone\"] tunes the build check of gone, which has no project.txt",
        ),
    ] {
        repo.write("fearlezz.toml", config);
        let out = repo.fz(&["--plan"]);
        assert!(!out.ok, "{config}: {}", out.stdout);
        assert!(out.stderr.contains(said), "{config}: {}", out.stderr);
    }
}
