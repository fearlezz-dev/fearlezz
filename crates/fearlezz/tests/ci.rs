//! Proving a commit for CI with `fearlezz run --ci`: every check, fresh, with no
//! journal, against the rules of the base branch, so a change cannot weaken its own proof.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::github::FakeGitHub;
use common::{Repo, executable, runs};

/// `tests` fails while `src/broken` exists. Each check appends a line to `.runs/<name>`.
const CHECKS: &str = r#"
[check.tests]
run = "echo run >> .runs/tests; test ! -e src/broken"
stage = "working"
inputs = ["src/**"]

[check.e2e]
run = "echo run >> .runs/e2e"
stage = "merge"
inputs = ["src/**"]

[check.docs]
run = "echo run >> .runs/docs; test ! -e docs/broken"
stage = "working"
inputs = ["docs/**"]
"#;

const NO_PROOF: &str = "no_proof = [\"docs/**\"]\n";

const NEXT: &str =
    "next: this proved the commit, not the work; fearlezz shows where the work stands";

/// `fearlezz.toml` as `Repo::new` writes it, so a branch can change it.
fn full(config: &str) -> String {
    format!("{config}\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n")
}

fn repo_with(config: &str) -> Repo {
    let repo = Repo::new(
        config,
        &[
            (".gitignore", ".runs/\n"),
            ("src/lib.rs", "fn a() {}\n"),
            ("docs/readme.md", "docs\n"),
            ("README.md", "readme\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo
}

/// A branch off `main` with a committed change the checks read.
fn branch_with_change() -> Repo {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    repo
}

/// The branch changes `fearlezz.toml` to `checks`, keeping the rest.
fn with_checks(repo: &Repo, checks: &str) {
    repo.write("fearlezz.toml", &full(&format!("{NO_PROOF}{checks}")));
    repo.commit("config");
}

fn ci(repo: &Repo) -> common::Output {
    repo.fz(&["run", "--ci"])
}

// What runs

#[test]
fn ci_runs_every_check_fresh_and_writes_no_journal() {
    let repo = branch_with_change();
    for round in 1..=2 {
        let out = repo.fz_env(&["run", "--ci"], &[("FEARLEZZ_JOURNAL", "ci/1")]);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert_eq!(out.last_line(), NEXT);
        assert!(!out.stdout.contains("ready to merge"), "{}", out.stdout);
        for check in ["tests", "e2e"] {
            assert_eq!(
                runs(&repo.path(&format!(".runs/{check}"))),
                round,
                "{check}"
            );
        }
    }
    assert!(!repo.path(".git/fearlezz/journals/ci%2F1").exists());
    assert!(!repo.path(".git/fearlezz/journals/ci").exists());
}

#[test]
fn ci_runs_every_check_whatever_its_inputs() {
    let repo = branch_with_change();
    let out = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(runs(&repo.path(".runs/docs")), 1, "{}", out.stdout);
}

#[test]
fn ci_on_the_base_branch_runs_every_check() {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}"));
    let out = ci(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(runs(&repo.path(".runs/tests")), 1, "{}", out.stdout);
    assert_eq!(runs(&repo.path(".runs/e2e")), 1);
}

#[test]
fn ci_fails_when_a_check_fails() {
    let repo = branch_with_change();
    repo.write("src/broken", "x\n");
    repo.commit("break");
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert_eq!(out.last_line(), NEXT);
}

#[test]
fn an_unstable_check_fails_ci_as_its_summary_says() {
    // `flaky` reads `.runs/mode`, which is not an input: the same inputs give both outcomes.
    let repo = repo_with(
        "[check.flaky]\nrun = \"test \\\"$(cat .runs/mode)\\\" = pass\"\nstage = \"working\"\n\
         inputs = [\"src/**\"]\n",
    );
    repo.write(".runs/mode", "fail");
    assert!(!ci(&repo).ok);
    repo.write(".runs/mode", "pass");
    let (out, text) = summary(&repo);
    assert!(out.stdout.contains("unstable flaky"), "{}", out.stdout);
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(!out.ok, "{}", out.stdout);
}

#[test]
fn ci_leaves_the_journal_of_the_branch_alone() {
    let repo = branch_with_change();
    repo.fz(&["say", "note", "started"]);
    assert!(ci(&repo).ok);
    let status = repo.fz(&[]);
    assert!(
        status.stdout.contains("stage exploring"),
        "{}",
        status.stdout
    );
    assert!(
        status.stdout.contains("tests never run"),
        "{}",
        status.stdout
    );
}

#[test]
fn ci_does_not_combine_with_a_stage_or_named_checks() {
    let repo = branch_with_change();
    assert!(!repo.fz(&["run", "--ci", "--stage", "merge"]).ok);
    assert!(!repo.fz(&["run", "--ci", "tests"]).ok);
}

// What it shows

#[test]
fn ci_shows_the_commit_and_each_check_with_its_command() {
    let repo = branch_with_change();
    let head = repo.git(&["rev-parse", "--short", "HEAD"]);
    let out = ci(&repo);
    assert!(
        out.stdout.contains(&format!("commit {}", head.trim())),
        "{}",
        out.stdout
    );
    let line = out
        .lines()
        .into_iter()
        .find(|l| l.contains("passed tests"))
        .unwrap_or_else(|| panic!("{}", out.stdout));
    assert!(line.contains("echo run >> .runs/tests"), "{line}");
    assert!(line.contains(" s "), "{line}");
}

#[test]
fn ci_writes_the_job_summary_when_asked() {
    let repo = branch_with_change();
    let summary = repo.path(".runs/summary.md");
    let out = repo.fz_env(
        &["run", "--ci"],
        &[("GITHUB_STEP_SUMMARY", summary.to_str().unwrap())],
    );
    assert!(out.ok, "{}", out.stdout);
    let text = std::fs::read_to_string(&summary).unwrap();
    assert!(text.contains("| tests | passed |"), "{text}");
    assert!(text.contains("| e2e | passed |"), "{text}");
}

#[test]
fn the_job_summary_shows_the_end_of_a_failing_output() {
    let repo = repo_with(&format!(
        "{NO_PROOF}[check.tests]\nrun = \"echo boom-output; test ! -e src/broken\"\nstage = \"working\"\ninputs = \
         [\"src/**\"]\n"
    ));
    repo.branch("feat/x");
    repo.write("src/broken", "x\n");
    repo.commit("break");
    let summary = repo.path(".runs/summary.md");
    let out = repo.fz_env(
        &["run", "--ci"],
        &[("GITHUB_STEP_SUMMARY", summary.to_str().unwrap())],
    );
    assert!(!out.ok, "{}", out.stdout);
    let text = std::fs::read_to_string(&summary)
        .unwrap_or_else(|_| panic!("{}\n{}", out.stdout, out.stderr));
    assert!(text.contains("boom-output"), "{text}");
}

// The job summary

/// The variables GitHub Actions sets, so the summary can link the run.
const GITHUB: [(&str, &str); 3] = [
    ("GITHUB_SERVER_URL", "https://github.com"),
    ("GITHUB_REPOSITORY", "owner/repo"),
    ("GITHUB_RUN_ID", "42"),
];

/// `fearlezz run --ci` with the variables GitHub Actions sets and `env`, and the job summary
/// it wrote.
fn summary_with(repo: &Repo, env: &[(&str, &str)]) -> (common::Output, String) {
    let path = repo.path(".runs/summary.md");
    // The summary is appended to, as on GitHub; each run here reads its own.
    if path.exists() {
        std::fs::remove_file(&path).unwrap();
    }
    let mut all = GITHUB.to_vec();
    all.push(("GITHUB_STEP_SUMMARY", path.to_str().unwrap()));
    all.extend_from_slice(env);
    let out = repo.fz_env(&["run", "--ci"], &all);
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{}\n{}", out.stdout, out.stderr));
    (out, text)
}

fn summary(repo: &Repo) -> (common::Output, String) {
    summary_with(repo, &[])
}

#[test]
fn the_job_summary_says_proven_and_lists_the_checks() {
    let repo = branch_with_change();
    let (out, text) = summary(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(text.contains("**Proven**"), "{text}");
    assert!(text.contains("| tests | passed |"), "{text}");
    assert!(!text.contains("| what |"), "{text}");
}

#[test]
fn the_job_summary_names_each_blocker_and_what_to_do() {
    let repo = branch_with_change();
    repo.write("src/broken", "x\n");
    repo.commit("break");
    with_checks(
        &repo,
        &CHECKS.replace("[check.e2e]\n", "[check.e2e]\noff = true\n"),
    );
    let (out, text) = summary(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(text.contains("| what | why | what to do |"), "{text}");
    assert!(text.contains("| check `tests` failed |"), "{text}");
    assert!(text.contains("| check `e2e` is weaker |"), "{text}");
    assert!(text.contains("it is gone"), "{text}");
}

#[test]
fn the_job_summary_shows_each_weakening_as_a_diff_of_the_config() {
    let repo = branch_with_change();
    with_checks(&repo, &CHECKS.replace("test ! -e src/broken", "true"));
    let (out, text) = summary(&repo);
    assert!(!out.ok, "{}", out.stdout);
    let diff = "```diff\n [check.tests]\n inputs = [\"src/**\"]\n\
                -run = \"echo run >> .runs/tests; test ! -e src/broken\"\n\
                +run = \"echo run >> .runs/tests; true\"\n stage = \"working\"\n```";
    assert!(text.contains(diff), "{text}");
    assert!(text.contains("`tests`: it runs another command"), "{text}");
}

#[test]
fn the_job_summary_shows_a_check_weakened_two_ways_as_one_diff() {
    let repo = branch_with_change();
    with_checks(
        &repo,
        &CHECKS.replace("test ! -e src/broken", "true").replacen(
            "stage = \"working\"",
            "stage = \"merge\"",
            1,
        ),
    );
    let (out, text) = summary(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert_eq!(text.matches("```diff").count(), 1, "{text}");
    assert!(
        text.contains("`tests`: it runs another command; it moves to a later stage than working"),
        "{text}"
    );
}

#[test]
fn steps_folded_into_one_script_weaken_the_check() {
    // As one script, a failing first line no longer fails the check.
    let steps = CHECKS.replace(
        "run = \"echo run >> .runs/tests; test ! -e src/broken\"",
        "run = [\"test ! -e src/broken\", \"echo run >> .runs/tests\"]",
    );
    let repo = repo_with(&format!("{NO_PROOF}{steps}"));
    repo.branch("feat/x");
    with_checks(
        &repo,
        &steps.replace(
            "run = [\"test ! -e src/broken\", \"echo run >> .runs/tests\"]",
            "run = \"test ! -e src/broken\\necho run >> .runs/tests\"",
        ),
    );
    let (out, text) = summary(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("`tests`: it runs another command"), "{text}");
}

#[test]
fn the_status_comment_is_gone() {
    let repo = branch_with_change();
    assert!(!repo.fz(&["run", "--ci", "--comment", "x.md"]).ok);
}

// The base branch is the floor

#[test]
fn turning_a_check_off_is_red_and_named() {
    let repo = branch_with_change();
    with_checks(
        &repo,
        &CHECKS.replace("[check.e2e]\n", "[check.e2e]\noff = true\n"),
    );
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("weakens e2e: it is gone"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_project_folder_that_goes_takes_its_checks_with_it_but_a_moved_check_weakens() {
    let each = "[check.build]\nrun = \"true\"\nstage = \"working\"\neach = \"project.txt\"\n";
    let repo = Repo::new(each, &[("a/project.txt", ""), ("b/project.txt", "")]);
    repo.branch("feat/x");
    repo.git(&["rm", "-q", "b/project.txt"]);
    repo.commit("b is no project now");
    let out = ci(&repo);
    assert!(out.ok, "{}{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);

    repo.write(
        "fearlezz.toml",
        &full(&format!("{each}\n[check.\"build/a\"]\ndir = \"c\"\n")),
    );
    repo.write("c/keep", "");
    repo.commit("build/a runs elsewhere");
    let out = ci(&repo);
    assert!(!out.ok, "{}{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("weakens build/a: it runs in another folder (a, now c)"),
        "{}",
        out.stdout
    );
}

/// What a change does to the projects of the shared check `build`, each a folder with `mark`.
struct Projects {
    was: &'static [(&'static str, &'static str)],
    /// Folders and files that move, as git sees it.
    moves: &'static [(&'static str, &'static str)],
    removes: &'static [&'static str],
    writes: &'static [(&'static str, &'static str)],
}

const EE: (&str, &str) = ("ee/mark", "ee\n");
const EE_CODE: (&str, &str) = ("ee/main", "code of ee\n");
const WEB: (&str, &str) = ("web/mark", "web\n");
const RENAMED: Projects = Projects {
    was: &[EE, EE_CODE],
    moves: &[("ee", "app")],
    removes: &[],
    writes: &[],
};
const RENAMED_BESIDE: Projects = Projects {
    was: &[EE, EE_CODE, WEB],
    ..RENAMED
};

/// What a proof says is weaker once the projects changed so and the config has `tables` for
/// `was`, then `now`, beside the shared check.
fn weakened(
    projects: &Projects,
    (shared, was): (&str, &str),
    (now_shared, now): (&str, &str),
) -> Vec<String> {
    let config = |shared: &str, own: &str| {
        format!(
            "[check.build]\nrun = \"true\"\nstage = \"working\"\neach = \"mark\"\n{shared}\n{own}"
        )
    };
    weakened_from(projects, &config(shared, was), &config(now_shared, now))
}

/// What a proof says is weaker once the projects changed so and the config is `now` instead of
/// `was`.
fn weakened_from(projects: &Projects, was: &str, now: &str) -> Vec<String> {
    let mut files = vec![("README.md", "readme\n")];
    files.extend(projects.was);
    let repo = Repo::new(was, &files);
    repo.branch("feat/x");
    for (from, to) in projects.moves {
        std::fs::create_dir_all(repo.path(to).parent().unwrap()).unwrap();
        repo.git(&["mv", from, to]);
    }
    for path in projects.removes {
        repo.git(&["rm", "-rq", path]);
    }
    for (path, text) in projects.writes {
        repo.write(path, text);
    }
    repo.write("fearlezz.toml", &full(now));
    repo.commit("move");
    let out = ci(&repo);
    assert!(
        out.stdout.contains("checks to run"),
        "{}{}",
        out.stdout,
        out.stderr
    );
    let lines = out.lines().into_iter();
    lines
        .filter(|l| l.starts_with("weakens "))
        .map(String::from)
        .collect()
}

const OFF: &str = "off = true";
const APP_OFF: &str = "[check.\"build/app\"]\noff = true\n";

/// A project that moves takes its check with it, so a check turned off where the project is now is
/// one the change lost, also while a project beside it keeps its own.
#[test]
fn a_check_turned_off_where_its_project_went_is_gone() {
    let shared = "weakens build/ee: it is gone: the check every project shares is turned off";
    let at = |check: &str, folder: &str| {
        format!(
            "weakens {check}: it is gone: its project is in {folder} now, where it is turned off"
        )
    };
    let mut wrong = Vec::new();
    for (what, projects, was, now, expected) in [
        (
            "renamed, shared off",
            &RENAMED,
            ("", ""),
            (OFF, ""),
            shared.to_owned(),
        ),
        (
            "renamed, off by its table",
            &RENAMED,
            ("", ""),
            ("", APP_OFF),
            at("build/ee", "app"),
        ),
        (
            "another folder with other files, shared off",
            &Projects {
                was: &[EE, EE_CODE],
                moves: &[],
                removes: &["ee"],
                writes: &[("app/mark", "app\n"), ("app/main", "code of app\n")],
            },
            ("", ""),
            (OFF, ""),
            shared.to_owned(),
        ),
        (
            "renamed beside one that keeps it, off by its table",
            &RENAMED_BESIDE,
            ("", ""),
            ("", APP_OFF),
            at("build/ee", "app"),
        ),
        (
            "renamed beside one that keeps it by its table, shared off",
            &RENAMED_BESIDE,
            ("", ""),
            (OFF, "[check.\"build/web\"]\noff = false\n"),
            shared.to_owned(),
        ),
        (
            "renamed, on by its old table alone",
            &RENAMED_BESIDE,
            (OFF, "[check.\"build/ee\"]\noff = false\n"),
            (OFF, ""),
            at("build/ee", "app"),
        ),
        (
            "renamed with its code edited but for one file",
            &Projects {
                was: &[EE, EE_CODE, ("ee/more", "more\n"), WEB],
                writes: &[("app/main", "other words\n")],
                ..RENAMED
            },
            ("", ""),
            ("", APP_OFF),
            at("build/ee", "app"),
        ),
        (
            "joins one above",
            &Projects {
                was: &[("a/b/mark", "b\n"), ("a/b/main", "code\n"), WEB],
                moves: &[],
                removes: &["a/b/mark"],
                writes: &[("a/mark", "a\n")],
            },
            ("", ""),
            ("", "[check.\"build/a\"]\noff = true\n"),
            at("build/a/b", "a"),
        ),
        (
            "joins the root",
            &Projects {
                was: &[EE, EE_CODE, WEB],
                moves: &[],
                removes: &["ee/mark"],
                writes: &[("mark", "root\n")],
            },
            (OFF, "[check.\"build/ee\"]\noff = false\n"),
            (OFF, ""),
            "weakens build/ee: it is gone: its project is at the root now, where it is turned off"
                .to_owned(),
        ),
        (
            "splits, one of them off",
            &Projects {
                was: &[EE, ("ee/x/main", "x\n"), ("ee/y/main", "y\n")],
                moves: &[],
                removes: &["ee/mark"],
                writes: &[("ee/x/mark", "x\n"), ("ee/y/mark", "y\n")],
            },
            ("", ""),
            ("", "[check.\"build/ee/y\"]\noff = true\n"),
            at("build/ee", "ee/y"),
        ),
        (
            "the root goes into a folder",
            &Projects {
                was: &[("mark", "root\n"), ("main", "code\n")],
                moves: &[("mark", "app/mark"), ("main", "app/main")],
                removes: &[],
                writes: &[],
            },
            ("", ""),
            ("", APP_OFF),
            at("build", "app"),
        ),
    ] {
        let found = weakened(projects, was, now);
        if found != [expected.clone()] {
            wrong.push(format!("{what}: {found:#?}, not {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Only a project that surely moved lost its check: one that went, or whose new folder may as well
/// be another project, did not.
#[test]
fn a_check_goes_with_its_project_when_no_other_is_surely_the_same() {
    let gone = |writes: &'static [(&'static str, &'static str)]| Projects {
        was: &[EE, EE_CODE, WEB],
        moves: &[],
        removes: &["ee"],
        writes,
    };
    let mut wrong = Vec::new();
    for (what, projects, was, now) in [
        ("renamed only", RENAMED, ("", ""), ("", "")),
        (
            "renamed, on by its table though shared off",
            RENAMED,
            ("", ""),
            (OFF, "[check.\"build/app\"]\noff = false\n"),
        ),
        (
            "renamed, run in another folder by its table",
            Projects {
                writes: &[("docs/a.md", "docs\n")],
                ..RENAMED
            },
            ("", ""),
            ("", "[check.\"build/app\"]\ndir = \"docs\"\n"),
        ),
        ("removed", gone(&[]), ("", ""), ("", "")),
        (
            "the only one removed, shared off",
            Projects {
                was: &[EE, EE_CODE],
                ..gone(&[])
            },
            ("", ""),
            (OFF, ""),
        ),
        (
            "no project any more, shared off",
            Projects {
                was: &[EE, EE_CODE],
                removes: &["ee/mark"],
                ..gone(&[])
            },
            ("", ""),
            (OFF, ""),
        ),
        (
            "removed, and another one is off",
            gone(&[("app/mark", "app\n"), ("app/main", "code of app\n")]),
            ("", ""),
            ("", APP_OFF),
        ),
        (
            "removed, and another one with the same mark is off",
            gone(&[("app/mark", "ee\n"), ("app/main", "code of app\n")]),
            ("", ""),
            ("", APP_OFF),
        ),
        (
            "removed, and another one with the same code is off",
            gone(&[("app/mark", "app\n"), ("app/main", "code of ee\n")]),
            ("", ""),
            ("", APP_OFF),
        ),
        (
            "in another folder with another mark, which may be another one",
            Projects {
                writes: &[("app/mark", "app\n")],
                ..RENAMED_BESIDE
            },
            ("", ""),
            ("", APP_OFF),
        ),
        (
            "renamed, and another one is off",
            Projects {
                writes: &[("tools/mark", "tools\n")],
                ..RENAMED_BESIDE
            },
            ("", ""),
            ("", "[check.\"build/tools\"]\noff = true\n"),
        ),
        (
            "one added that is off",
            Projects {
                moves: &[],
                writes: &[("app/mark", "app\n")],
                ..RENAMED
            },
            ("", ""),
            ("", APP_OFF),
        ),
    ] {
        let found = weakened(&projects, was, now);
        if !found.is_empty() {
            wrong.push(format!("{what}: {found:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What a project leaves behind in its old folder is not where it went, though the project above
/// has the check on.
#[test]
fn a_check_is_gone_when_its_project_moved_and_left_a_file_to_one_that_has_it() {
    let each = "[check.build]\nrun = \"true\"\nstage = \"working\"\neach = \"Cargo.toml\"\n";
    let package = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
    let repo = Repo::new(
        each,
        &[
            ("Cargo.toml", package("root").as_str()),
            (
                "ee/Cargo.toml",
                &format!("{}\n[workspace]\n", package("ee")),
            ),
            ("ee/src/lib.rs", "// ee\n"),
            ("ee/README.md", "ee\n"),
        ],
    );
    repo.branch("feat/x");
    std::fs::create_dir_all(repo.path("app")).unwrap();
    repo.git(&["mv", "ee/Cargo.toml", "ee/src", "app"]);
    repo.write("fearlezz.toml", &full(&format!("{each}\n{APP_OFF}")));
    repo.commit("ee is app");
    let out = ci(&repo);
    let said = "weakens build/ee: it is gone: its project is in app now, where it is turned off";
    assert!(out.stdout.contains(said), "{}{}", out.stdout, out.stderr);
}

/// A project inside the old folder that was there, off, before is another one, and one that joins a
/// project above that has the check on is proven there, whatever else is new and off outside its folder.
#[test]
fn a_cargo_project_that_is_proven_elsewhere_or_was_another_lost_no_check() {
    let each = "[check.build]\nrun = \"true\"\nstage = \"working\"\neach = \"Cargo.toml\"\n";
    let own = |folder: &str, off: bool| format!("[check.\"build/{folder}\"]\noff = {off}\n");
    let alone =
        |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\n[workspace]\n");
    let nested = own("ee/fuzz", true);
    let repo = Repo::new(
        &format!("{each}\n{nested}"),
        &[
            ("ee/Cargo.toml", alone("ee").as_str()),
            ("ee/src/lib.rs", "// ee\n"),
            ("ee/fuzz/Cargo.toml", alone("fuzz").as_str()),
        ],
    );
    repo.branch("feat/x");
    repo.git(&["rm", "-rq", "ee/Cargo.toml", "ee/src"]);
    repo.commit("only the fuzzer stays");
    let out = ci(&repo);
    assert!(
        out.stdout.contains("checks to run"),
        "{}{}",
        out.stdout,
        out.stderr
    );
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);

    // The one above that is off took nothing in: what is left there is of a project of its own.
    let shared_off = each.replace("each", "off = true\neach");
    let now = format!("{shared_off}\n{}", own("ee/fuzz", false));
    let repo = Repo::new(
        &format!("{now}\n{}", own("ee", false)),
        &[
            ("Cargo.toml", alone("root").as_str()),
            ("ee/Cargo.toml", alone("ee").as_str()),
            ("ee/fuzz/Cargo.toml", alone("fuzz").as_str()),
        ],
    );
    repo.branch("feat/x");
    repo.git(&["rm", "-q", "ee/Cargo.toml"]);
    repo.write("fearlezz.toml", &full(&now));
    repo.commit("only the fuzzer stays, below the root");
    let out = ci(&repo);
    assert!(
        out.stdout.contains("checks to run"),
        "{}{}",
        out.stdout,
        out.stderr
    );
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);

    let workspace = |members: &str| format!("[workspace]\nmembers = [{members}]\n");
    let repo = Repo::new(
        each,
        &[
            ("a/Cargo.toml", workspace("").as_str()),
            ("a/b/Cargo.toml", alone("b").as_str()),
        ],
    );
    repo.branch("feat/x");
    repo.write("a/Cargo.toml", &workspace("\"b\""));
    repo.write(
        "a/b/Cargo.toml",
        "[package]\nname = \"b\"\nversion = \"0.1.0\"\n",
    );
    repo.write("c/Cargo.toml", &alone("c"));
    repo.write(
        "fearlezz.toml",
        &full(&format!("{shared_off}\n{}", own("a", false))),
    );
    repo.commit("b joins a, and c is new");
    let out = ci(&repo);
    assert!(
        out.stdout.contains("checks to run"),
        "{}{}",
        out.stdout,
        out.stderr
    );
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);
}

/// A project that joins a workspace above whose check was off all along is proven no more.
#[test]
fn a_check_is_gone_when_its_project_joins_one_that_was_never_checked() {
    let config = "[check.build]\nrun = \"true\"\nstage = \"working\"\neach = \"Cargo.toml\"\n\n\
         [check.\"build/a\"]\noff = true\n";
    let workspace = |members: &str| format!("[workspace]\nmembers = [{members}]\n");
    let alone = workspace("");
    let package = "[package]\nname = \"b\"\nversion = \"0.1.0\"\n";
    let own = format!("{package}\n[workspace]\n");
    let repo = Repo::new(
        config,
        &[
            ("a/Cargo.toml", &alone),
            ("a/b/Cargo.toml", &own),
            ("a/b/src/lib.rs", ""),
        ],
    );
    repo.branch("feat/x");
    repo.write("a/Cargo.toml", &workspace("\"b\""));
    repo.write("a/b/Cargo.toml", package);
    repo.commit("one workspace");
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    let said = "weakens build/a/b: it is gone: its project is in a now, where it is turned off";
    assert!(out.stdout.contains(said), "{}", out.stdout);
}

/// A project that moved, as git shows it, to where `no_proof` already left everything out runs its
/// check no more, whatever stays beside it.
#[test]
fn a_check_is_gone_when_its_project_moved_to_where_no_proof_leaves_it_out() {
    const VENDORED: Projects = Projects {
        moves: &[("ee", "vendor/ee")],
        ..RENAMED
    };
    let lost = |check: &str, folder: &str| {
        format!(
            "weakens {check}: it is gone: its project is in {folder} now, which no_proof leaves out"
        )
    };
    let mut wrong = Vec::new();
    for (what, projects, now, expected) in [
        ("the only one", &VENDORED, "", lost("build/ee", "vendor/ee")),
        (
            "beside one that keeps it",
            &Projects {
                was: RENAMED_BESIDE.was,
                ..VENDORED
            },
            "",
            lost("build/ee", "vendor/ee"),
        ),
        (
            "below a new one that has the check, which reads nothing there",
            &Projects {
                writes: &[("mark", "root\n")],
                ..VENDORED
            },
            "",
            lost("build/ee", "vendor/ee"),
        ),
        (
            "with its code edited but for one file",
            &Projects {
                was: &[EE, EE_CODE, ("ee/more", "more\n"), WEB],
                writes: &[("vendor/ee/main", "other words\n")],
                ..VENDORED
            },
            "",
            lost("build/ee", "vendor/ee"),
        ),
        (
            "beside a new one that has the check",
            &Projects {
                writes: &[("app/mark", "app\n")],
                ..VENDORED
            },
            "",
            lost("build/ee", "vendor/ee"),
        ),
        (
            "below the root, which is no project though it reads all of it",
            &VENDORED,
            "inputs = [\"**\"]",
            lost("build/ee", "vendor/ee"),
        ),
        (
            "with the check off for every project",
            &VENDORED,
            OFF,
            lost("build/ee", "vendor/ee"),
        ),
        (
            "from the root",
            &Projects {
                was: &[("mark", "root\n"), ("main", "code\n")],
                moves: &[("mark", "vendor/x/mark"), ("main", "vendor/x/main")],
                writes: &[("app/mark", "app\n")],
                ..VENDORED
            },
            "",
            lost("build", "vendor/x"),
        ),
    ] {
        let found = weakened_from(projects, &vendored(""), &vendored(now));
        if found != [expected.clone()] {
            wrong.push(format!("{what}: {found:#?}, not {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What `no_proof` leaves out is no project of the check, so only one that surely moved there lost
/// it: not one that was there, that went, that is still checked, or that may be another one.
#[test]
fn what_no_proof_leaves_out_takes_no_check_unless_a_project_moved_there() {
    let base = Projects {
        was: &[EE, EE_CODE, WEB],
        moves: &[],
        removes: &[],
        writes: &[],
    };
    let mut wrong = Vec::new();
    for (what, projects, was, now) in [
        (
            "one left out moves there too",
            Projects {
                was: &[WEB, ("vendor/a/mark", "a\n"), ("vendor/a/main", "code\n")],
                moves: &[("vendor/a", "vendor/b")],
                ..base
            },
            "",
            "",
        ),
        (
            "removed, and one left out was the same",
            Projects {
                was: &[
                    EE,
                    EE_CODE,
                    WEB,
                    ("vendor/ee/mark", "ee\n"),
                    ("vendor/ee/main", "code of ee\n"),
                ],
                removes: &["ee"],
                ..base
            },
            "",
            "",
        ),
        (
            "removed, and another one is left out",
            Projects {
                removes: &["ee"],
                writes: &[("vendor/x/mark", "x\n"), ("vendor/x/main", "code of x\n")],
                ..base
            },
            "",
            "",
        ),
        (
            "removed, and another one with the same mark is left out",
            Projects {
                removes: &["ee"],
                writes: &[("vendor/x/mark", "ee\n"), ("vendor/x/main", "code of x\n")],
                ..base
            },
            "",
            "",
        ),
        (
            "copied there",
            Projects {
                writes: &[
                    ("vendor/ee/mark", "ee\n"),
                    ("vendor/ee/main", "code of ee\n"),
                ],
                ..base
            },
            "",
            "",
        ),
        (
            "renamed, and copied there",
            Projects {
                moves: &[("ee", "zz")],
                writes: &[
                    ("vendor/ee/mark", "ee\n"),
                    ("vendor/ee/main", "code of ee\n"),
                ],
                ..base
            },
            "",
            "",
        ),
        (
            "renamed beside it",
            Projects {
                moves: &[("ee", "app")],
                ..base
            },
            "",
            "",
        ),
        (
            "moved below one whose check reads it there",
            Projects {
                was: &[("lib/x/mark", "x\n"), ("lib/x/main", "code\n")],
                moves: &[("lib/x", "vendor/x")],
                writes: &[("mark", "root\n")],
                ..base
            },
            "",
            "inputs = [\"vendor/**\"]",
        ),
    ] {
        let found = weakened_from(&projects, &vendored(was), &vendored(now));
        if !found.is_empty() {
            wrong.push(format!("{what}: {found:#?}"));
        }
    }
    // A glob the change adds is named itself, and says all there is to say.
    let moved = Projects {
        moves: &[("ee", "vendor/ee")],
        ..base
    };
    let found = weakened_from(&moved, &each("mark", ""), &vendored(""));
    if found.len() != 1 || !found[0].starts_with("weakens no_proof") {
        wrong.push(format!("left out by this change: {found:#?}"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The shared check `build` where `no_proof` leaves out the folder `vendor`, with `more` of its table.
fn vendored(more: &str) -> String {
    format!("no_proof = [\"vendor/**\"]\n{}", each("mark", more))
}

/// The shared check `build` for each folder with `marker`, beside `more` of its table and others.
fn each(marker: &str, more: &str) -> String {
    format!("[check.build]\nrun = \"true\"\nstage = \"working\"\neach = \"{marker}\"\n{more}\n")
}

/// A check that looks for another file loses the projects that stay where they are without it.
#[test]
fn a_check_is_gone_from_a_project_that_stays_when_each_names_another_file() {
    const ALONE: &str = "[package]\nname = \"x\"\nversion = \"0.1.0\"\n\n[workspace]\n";
    let stays = |was: &'static [(&'static str, &'static str)]| Projects {
        was,
        moves: &[],
        removes: &[],
        writes: &[],
    };
    let lost = |check: &str, place: &str| {
        format!(
            "weakens {check}: it is gone: its project is still {place}, but each names kind now, not mark"
        )
    };
    let ee = || vec![lost("build/ee", "in ee")];
    let beside = stays(&[EE, EE_CODE, WEB, ("web/kind", "")]);
    let none = stays(&[EE, EE_CODE, WEB]);
    let both = || vec![lost("build/ee", "in ee"), lost("build/web", "in web")];
    let mut wrong = Vec::new();
    for (what, projects, now, expected) in [
        ("one beside it keeps it", &beside, "", ee()),
        ("one beside it, all off", &beside, OFF, {
            // The one beside it is where it was, and named as any check that is turned off.
            let mut all = ee();
            all.push("weakens build/web: it is gone".to_owned());
            all
        }),
        ("no project has the file", &none, "", both()),
        ("no project has the file, off", &none, OFF, both()),
        (
            "the root, with one below",
            &stays(&[("mark", ""), ("main", "code\n"), ("web/kind", "")]),
            "",
            vec![lost("build", "at the root")],
        ),
        (
            "one above has the file, off",
            &stays(&[("a/b/mark", ""), ("a/kind", "")]),
            "[check.\"build/a\"]\noff = true",
            vec![lost("build/a/b", "in a/b")],
        ),
    ] {
        let found = weakened_from(projects, &each("mark", ""), &each("kind", now));
        if found != expected {
            wrong.push(format!("{what}: {found:#?}, not {expected:#?}"));
        }
    }
    // The root had a check of its own beside it, which never ran the other's project.
    let projects = stays(&[
        ("Cargo.toml", ALONE),
        ("ee/Cargo.toml", ALONE),
        ("kind", ""),
    ]);
    let found = weakened_from(&projects, &each("Cargo.toml", ""), &each("kind", ""));
    let expected = "weakens build/ee: it is gone: its project is still in ee, but each names kind now, not Cargo.toml";
    if found != [expected] {
        wrong.push(format!(
            "one above that had its own: {found:#?}, not {expected}"
        ));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Another file for `each` takes no check from a project that has that file too, that one above
/// newly takes in, that went, or that moved to where the check is.
#[test]
fn a_check_whose_each_names_another_file_stays_with_what_it_still_proves() {
    let beside = Projects {
        was: &[EE, EE_CODE, WEB, ("web/kind", "")],
        moves: &[],
        removes: &[],
        writes: &[],
    };
    let mut wrong = Vec::new();
    for (what, projects) in [
        (
            "it has the new file too",
            Projects {
                writes: &[("ee/kind", "")],
                ..beside
            },
        ),
        (
            "its file got the new name",
            Projects {
                moves: &[("ee/mark", "ee/kind")],
                ..beside
            },
        ),
        (
            "one above has the file",
            Projects {
                was: &[("a/b/mark", "b\n"), ("a/b/main", "code\n"), ("a/kind", "")],
                ..beside
            },
        ),
        (
            "removed",
            Projects {
                removes: &["ee"],
                ..beside
            },
        ),
        (
            "removed, and no project has the file",
            Projects {
                was: &[EE, EE_CODE],
                removes: &["ee"],
                ..beside
            },
        ),
        (
            "renamed",
            Projects {
                moves: &[("ee", "app")],
                writes: &[("app/kind", "")],
                ..beside
            },
        ),
    ] {
        let found = weakened_from(&projects, &each("mark", ""), &each("kind", ""));
        if !found.is_empty() {
            wrong.push(format!("{what}: {found:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn narrowing_or_dropping_the_inputs_weakens_nothing() {
    for inputs in ["inputs = [\"src/other/**\"]\n", ""] {
        let repo = branch_with_change();
        with_checks(
            &repo,
            &CHECKS.replace(
                "inputs = [\"src/**\"]\n\n[check.e2e]",
                &format!("{inputs}\n[check.e2e]"),
            ),
        );
        let out = ci(&repo);
        assert!(out.ok, "{inputs}: {}", out.stdout);
        assert!(!out.stdout.contains("weakens"), "{inputs}: {}", out.stdout);
    }
}

#[test]
fn changing_the_command_is_red_and_named() {
    let repo = branch_with_change();
    with_checks(&repo, &CHECKS.replace("test ! -e src/broken", "true"));
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it runs another command"),
        "{}",
        out.stdout
    );
}

#[test]
fn moving_a_check_to_a_later_stage_is_red_and_named() {
    let repo = branch_with_change();
    with_checks(
        &repo,
        &CHECKS.replacen("stage = \"working\"", "stage = \"look\"", 1),
    );
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it moves to a later stage"),
        "{}",
        out.stdout
    );
}

#[test]
fn putting_a_check_on_a_schedule_is_red_and_named() {
    let repo = branch_with_change();
    with_checks(
        &repo,
        &CHECKS.replacen(
            "stage = \"working\"",
            "stage = \"working\"\nschedule = true",
            1,
        ),
    );
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it runs on a schedule instead of for each change"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_new_scheduled_check_is_fine() {
    let repo = branch_with_change();
    with_checks(
        &repo,
        &format!("{CHECKS}\n[check.full]\nrun = \"true\"\nstage = \"working\"\nschedule = true\n"),
    );
    let out = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);
}

#[test]
fn adding_a_check_or_widening_its_inputs_is_fine() {
    let repo = branch_with_change();
    let more = CHECKS.replacen(
        "inputs = [\"src/**\"]",
        "inputs = [\"src/**\", \"lib/**\"]",
        1,
    );
    with_checks(
        &repo,
        &format!(
            "{more}\n[check.extra]\nrun = \"true\"\nstage = \"working\"\ninputs = [\"src/**\"]\n"
        ),
    );
    let out = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);
}

#[test]
fn the_fix_line_names_the_admin_bypass() {
    let repo = branch_with_change();
    with_checks(&repo, &CHECKS.replace("test ! -e src/broken", "true"));
    let out = ci(&repo);
    assert!(out.stdout.contains("admin"), "{}", out.stdout);
}

// Lints, rules and env are part of the floor

/// A findings check with lint levels, an env list, and two rules.
const LINTED: &str = r#"
[check.lint]
run = "touch \"$FEARLEZZ_OUT/findings.jsonl\""
stage = "working"
inputs = ["src/**"]
env = ["HOME"]
findings = { read = "jsonl", on = "everywhere", lints = ["ruff"] }

[lints.ruff]
E501 = "gate"
F401 = "flag"

[rule.no-secrets]
level = "gate"
message = "keep secrets out"
files = ["src/**"]
skip = ["src/vendor/**"]
changed = ["secrets/**"]

[rule.snake]
level = "flag"
files = ["src/**"]
name = "snake_case"
"#;

/// A branch whose config turns `LINTED` into `edit(LINTED)`, with the tool files synced on both
/// sides, and what CI says about it.
fn ci_after(edit: impl Fn(&str) -> String) -> common::Output {
    ci_between(LINTED, &edit(LINTED))
}

/// What CI says about a branch whose `LINTED` part of the config goes from `base` to `head`.
fn ci_between(base: &str, head: &str) -> common::Output {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}{base}"));
    repo.fz(&["setup", "sync"]);
    // Without a table some check reads, there is nothing to sync.
    repo.write("docs/synced.md", "synced\n");
    repo.commit("sync");
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    repo.write("fearlezz.toml", &full(&format!("{NO_PROOF}{CHECKS}{head}")));
    repo.fz(&["setup", "sync"]);
    repo.commit("config");
    ci(&repo)
}

fn assert_weakens(out: &common::Output, line: &str) {
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(line), "{}\n{}", out.stdout, out.stderr);
}

#[test]
fn lowering_a_lint_is_red_and_named() {
    let out = ci_after(|c| c.replace("E501 = \"gate\"", "E501 = \"flag\""));
    assert_weakens(&out, "weakens lints.ruff.E501: it goes from gate to flag");
}

#[test]
fn calling_more_pictures_flaky_is_red_and_named() {
    let out = ci_after(|c| c.replace("env = [\"HOME\"]", "env = [\"HOME\"]\nflaky = [\"home\"]"));
    assert_weakens(&out, "weakens lint: it calls more pictures flaky (+home)");
}

#[test]
fn dropping_a_flaky_negation_is_red_and_adding_one_is_fine() {
    let flaky = |list: &str| {
        LINTED.replace(
            "env = [\"HOME\"]",
            &format!("env = [\"HOME\"]\nflaky = {list}"),
        )
    };
    let out = ci_between(&flaky(r#"["*", "!home"]"#), &flaky(r#"["*"]"#));
    assert_weakens(&out, "weakens lint: it calls more pictures flaky (-!home)");

    for (base, head) in [
        (r#"["*"]"#, r#"["*", "!home"]"#),
        (r#"["home", "about"]"#, r#"["home", "!home/x", "about"]"#),
        (r#"["home", "about"]"#, r#"["about"]"#),
    ] {
        let out = ci_between(&flaky(base), &flaky(head));
        assert!(out.ok, "{base} to {head}: {}\n{}", out.stdout, out.stderr);
        assert!(
            !out.stdout.contains("flaky"),
            "{base} to {head}: {}",
            out.stdout
        );
    }
}

#[test]
fn reordering_flaky_so_a_negation_no_longer_holds_is_red() {
    let flaky = |list: &str| {
        LINTED.replace(
            "env = [\"HOME\"]",
            &format!("env = [\"HOME\"]\nflaky = {list}"),
        )
    };
    let out = ci_between(&flaky(r#"["*", "!home"]"#), &flaky(r#"["!home", "*"]"#));
    assert_weakens(
        &out,
        "weakens lint: it calls more pictures flaky (reordered)",
    );
}

#[test]
fn unsetting_a_lint_is_red_and_named() {
    let out = ci_after(|c| c.replace("F401 = \"flag\"\n", ""));
    assert_weakens(&out, "weakens lints.ruff.F401: it is no longer set");
}

#[test]
fn a_check_that_drops_its_lints_table_is_red() {
    let out = ci_after(|c| c.replace(", lints = [\"ruff\"]", ""));
    assert_weakens(
        &out,
        "weakens lint: its findings no longer get the levels of [lints.ruff]",
    );
}

#[test]
fn findings_that_count_only_on_changed_lines_again_are_red() {
    let out = ci_after(|c| c.replace("on = \"everywhere\", ", ""));
    assert_weakens(
        &out,
        "weakens lint: its findings count only on changed lines",
    );
}

#[test]
fn a_check_that_no_longer_reports_findings_is_red() {
    let out = ci_after(|c| {
        c.replace(
            "findings = { read = \"jsonl\", on = \"everywhere\", lints = [\"ruff\"] }\n",
            "",
        )
    });
    assert_weakens(&out, "weakens lint: it no longer reports findings");
}

#[test]
fn reading_findings_another_way_is_red() {
    let out = ci_after(|c| c.replace("read = \"jsonl\"", "read = \"sarif\""));
    assert_weakens(
        &out,
        "weakens lint: its findings are read another way (jsonl, now sarif)",
    );
}

/// `LINTED` with every finding of its check at `level`, or none when it is empty.
fn findings_at(level: &str) -> String {
    let set = if level.is_empty() {
        String::new()
    } else {
        format!(", level = \"{level}\"")
    };
    LINTED.replace(
        "lints = [\"ruff\"] }",
        &format!("lints = [\"ruff\"]{set} }}"),
    )
}

#[test]
fn lowering_the_findings_level_is_red_and_named() {
    // A secret scan's findings carry no level of their own: `level = "gate"` is what blocks.
    for (from, to) in [("gate", "flag"), ("gate", "hint"), ("flag", "hint")] {
        let out = ci_between(&findings_at(from), &findings_at(to));
        assert_weakens(
            &out,
            &format!("weakens lint: its findings level goes from {from} to {to}"),
        );
    }
}

#[test]
fn unsetting_the_findings_level_is_red_and_named() {
    let out = ci_between(&findings_at("gate"), &findings_at(""));
    assert_weakens(
        &out,
        "weakens lint: its findings no longer all get one level (was gate)",
    );
}

#[test]
fn raising_or_setting_the_findings_level_is_fine() {
    for (from, to) in [("flag", "gate"), ("", "gate")] {
        let out = ci_between(&findings_at(from), &findings_at(to));
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert!(!out.stdout.contains("weakens"), "{}", out.stdout);
    }
}

#[test]
fn a_first_findings_level_below_what_the_tool_may_say_is_red() {
    for level in ["flag", "hint"] {
        let out = ci_between(&findings_at(""), &findings_at(level));
        assert_weakens(
            &out,
            &format!("weakens lint: its findings newly all get one level below gate ({level})"),
        );
    }
}

/// `LINTED` with ESLint's rules in place of Ruff's: ESLint also runs what the project's own
/// config turns on.
fn eslint(rules: &str) -> String {
    LINTED
        .replace("lints = [\"ruff\"]", "lints = [\"eslint\"]")
        .replace(
            "[lints.ruff]\nE501 = \"gate\"\nF401 = \"flag\"\n",
            &format!("[lints.eslint]\neqeqeq = \"flag\"\n{rules}"),
        )
}

#[test]
fn a_new_lint_exception_is_red_and_named() {
    for level in ["off", "hint", "flag"] {
        let out = ci_between(
            &eslint(""),
            &eslint(&format!("no-debugger = \"{level}\"\n")),
        );
        assert_weakens(
            &out,
            &format!(
                "weakens lints.eslint.no-debugger: it is added at {level}, and without it a \
                 finding may be a gate"
            ),
        );
    }
    // The table selects a whole family, and the new entry takes one out.
    let family = |rules: &str| LINTED.replace("E501 = \"gate\"\n", rules);
    let out = ci_between(
        &family("E = \"gate\"\n"),
        &family("E = \"gate\"\nE501 = \"off\"\n"),
    );
    assert_weakens(&out, "weakens lints.ruff.E501: it is added at off");
    // The settings turn it on beside the table.
    let selected = format!("{LINTED}\n[settings.ruff.lint]\nextend-select = [\"B\"]\n");
    let out = ci_between(
        &selected,
        &selected.replace("[lints.ruff]\n", "[lints.ruff]\nB006 = \"off\"\n"),
    );
    assert_weakens(&out, "weakens lints.ruff.B006: it is added at off");
    let golangci = |c: &str| {
        c.replace("ruff", "golangci")
            .replace("E501", "errcheck")
            .replace("F401", "govet")
    };
    let formats = golangci(LINTED) + "\n[settings.golangci.formatters]\nenable = [\"gofumpt\"]\n";
    let out = ci_between(
        &formats,
        &formats.replace(
            "[lints.golangci]\n",
            "[lints.golangci]\ngofumpt = \"off\"\n",
        ),
    );
    assert_weakens(&out, "weakens lints.golangci.gofumpt: it is added at off");
    // It was there, but a table read before it said more.
    let both = |tools: &str| {
        LINTED.replace("lints = [\"ruff\"]", tools).replace(
            "[lints.ruff]",
            "[lints.golangci]\nE501 = \"off\"\n\n[lints.ruff]",
        )
    };
    let out = ci_between(
        &both("lints = [\"ruff\", \"golangci\"]"),
        &both("lints = [\"golangci\", \"ruff\"]"),
    );
    assert_weakens(
        &out,
        "weakens lints.golangci.E501: it now decides at off, before the table that said gate",
    );
    // Ruff says this without being asked to.
    let out = ci_after(|c| c.replace("[lints.ruff]\n", "[lints.ruff]\ninvalid-syntax = \"off\"\n"));
    assert_weakens(
        &out,
        "weakens lints.ruff.invalid-syntax: it is added at off",
    );
}

#[test]
fn a_lints_table_new_to_a_check_that_lowers_its_findings_is_red() {
    let without = LINTED.replace(", lints = [\"ruff\"]", "");
    let out = ci_between(&without, LINTED);
    assert_weakens(
        &out,
        "weakens lint: its findings newly get levels from [lints.ruff] that may be below their \
         own (flag: F401)",
    );
    // One read before the table it had decides in its place.
    let out = ci_after(|c| {
        c.replace("lints = [\"ruff\"]", "lints = [\"golangci\", \"ruff\"]")
            .replace(
                "[lints.ruff]",
                "[lints.golangci]\nE501 = \"off\"\n\n[lints.ruff]",
            )
    });
    assert_weakens(&out, "(off: E501)");
}

/// `LINTED` read by `tool`, whose rules name their group, with `rules` in its table and its
/// `settings`.
fn grouped(tool: &str, rules: &str, settings: &str) -> String {
    let c = LINTED
        .replace("ruff", tool)
        .replace("E501 =", "\"correctness/noUnusedVariables\" =")
        .replace("F401 =", "\"style/useConst\" =")
        .replace(
            &format!("[lints.{tool}]\n"),
            &format!("[lints.{tool}]\n{rules}"),
        );
    format!("{c}\n{settings}\n")
}

#[test]
fn a_new_entry_counts_when_the_settings_turn_its_rule_on() {
    let rule = "\"correctness/useHookAtTopLevel\" = \"off\"\n";
    for (tool, settings, weakens) in [
        (
            "biome",
            "[settings.biome.linter.domains]\nreact = \"all\"",
            true,
        ),
        (
            "biome",
            "[settings.biome.linter.rules.correctness]\nrecommended = true",
            true,
        ),
        (
            "biome",
            "[settings.biome.linter.rules.correctness]\nuseHookAtTopLevel = \"error\"",
            true,
        ),
        (
            "biome",
            "[settings.biome.linter.rules.correctness]\nnoUnusedVariables = \"error\"",
            false,
        ),
        (
            "biome",
            "[[settings.biome.overrides]]\nincludes = [\"**/*.test.ts\"]\nlinter = { enabled = false }",
            false,
        ),
        (
            "oxlint",
            "[settings.oxlint.categories]\ncorrectness = \"error\"",
            true,
        ),
        (
            "oxlint",
            "[[settings.oxlint.overrides]]\nfiles = [\"a.js\"]\nrules = { \"correctness/useHookAtTopLevel\" = \"off\" }",
            false,
        ),
        (
            "oxlint",
            "[[settings.oxlint.overrides]]\nfiles = [\"a.js\"]\nrules = { useHookAtTopLevel = [\"error\", {}] }",
            true,
        ),
    ] {
        let out = ci_between(&grouped(tool, "", settings), &grouped(tool, rule, settings));
        let line =
            format!("weakens lints.{tool}.correctness/useHookAtTopLevel: it is added at off");
        assert_eq!(
            out.stdout.contains(&line),
            weakens,
            "{settings}: {}\n{}",
            out.stdout,
            out.stderr
        );
        assert_eq!(
            out.stdout.contains("weakens"),
            weakens,
            "{settings}: {}",
            out.stdout
        );
    }
}

#[test]
fn a_lint_that_only_adds_to_the_proof_is_fine() {
    let more =
        |c: &str, rules: &str| c.replace("[lints.ruff]\n", &format!("[lints.ruff]\n{rules}"));
    for (base, head) in [
        // Ruff runs only the rules the table turns on.
        (
            LINTED.to_string(),
            more(LINTED, "B006 = \"flag\"\nC901 = \"hint\"\nD100 = \"off\"\n"),
        ),
        // A family of one letter is not another linter whose name starts with it.
        (
            more(LINTED, "F = \"gate\"\n") + "\n[settings.ruff.lint]\nextend-select = [\"B\"]\n",
            more(
                LINTED,
                "F = \"gate\"\nFBT001 = \"flag\"\nBLE001 = \"flag\"\n",
            ) + "\n[settings.ruff.lint]\nextend-select = [\"B\"]\n",
        ),
        (eslint(""), eslint("no-debugger = \"gate\"\n")),
        // As mild as every finding was.
        (
            findings_at("flag")
                .replace("ruff", "eslint")
                .replace("E501", "eqeqeq")
                .replace("F401", "no-var"),
            findings_at("flag")
                .replace("ruff", "eslint")
                .replace("E501", "eqeqeq")
                .replace("F401", "no-var")
                .replace(
                    "[lints.eslint]\n",
                    "[lints.eslint]\nno-debugger = \"flag\"\n",
                ),
        ),
        (
            LINTED
                .replace(", lints = [\"ruff\"]", "")
                .replace("F401 = \"flag\"\n", ""),
            LINTED.replace("F401 = \"flag\"\n", ""),
        ),
    ] {
        let out = ci_between(&base, &head);
        assert!(out.ok, "{head}: {}\n{}", out.stdout, out.stderr);
        assert!(!out.stdout.contains("weakens"), "{head}: {}", out.stdout);
    }
}

#[test]
fn no_longer_needing_what_its_tests_run_against_is_red() {
    let needing = |needs: &str| {
        let env =
            "[env]\nup = \"true\"\ndown = \"true\"\npreview = \"echo https://a.example.dev\"\n";
        let needs = LINTED.replace(
            "env = [\"HOME\"]",
            &format!("env = [\"HOME\"]\nneeds = {needs}"),
        );
        format!("{env}{needs}")
    };
    for (need, how) in [
        ("services", "it no longer gets the services of [env]"),
        ("envtest", "it no longer gets the envtest binaries"),
        ("preview", "it no longer gets the preview"),
    ] {
        let out = ci_between(&needing(&format!("[\"{need}\"]")), &needing("[]"));
        assert_weakens(&out, &format!("weakens lint: {how}"));
    }
    let out = ci_between(&needing("[]"), &needing("[\"services\"]"));
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

#[test]
fn adding_an_env_variable_is_red() {
    let out = ci_after(|c| c.replace("env = [\"HOME\"]", "env = [\"HOME\", \"SKIP_SLOW\"]"));
    assert_weakens(
        &out,
        "weakens lint: it sees other environment variables (+SKIP_SLOW)",
    );
}

#[test]
fn removing_an_env_variable_is_red() {
    let out = ci_after(|c| c.replace("env = [\"HOME\"]", "env = []"));
    assert_weakens(
        &out,
        "weakens lint: it sees other environment variables (-HOME)",
    );
}

#[test]
fn giving_a_check_other_secrets_is_red() {
    let out = ci_after(|c| c.replace("env = [\"HOME\"]", "env = [\"HOME\"]\nsecrets = [\"KEY\"]"));
    assert_weakens(&out, "weakens lint: it gets other secrets (+KEY)");
}

#[test]
fn turning_a_rule_off_is_red() {
    let out = ci_after(|c| c.replace("[rule.no-secrets]\n", "[rule.no-secrets]\noff = true\n"));
    assert_weakens(&out, "weakens rule.no-secrets: it is gone");
}

#[test]
fn lowering_a_rule_is_red() {
    let out = ci_after(|c| c.replacen("level = \"gate\"", "level = \"hint\"", 1));
    assert_weakens(
        &out,
        "weakens rule.no-secrets: its level goes from gate to hint",
    );
}

#[test]
fn a_rule_covering_fewer_files_is_red() {
    let out = ci_after(|c| c.replace("skip = [\"src/vendor/**\"]", "skip = [\"src/**\"]"));
    assert_weakens(
        &out,
        "weakens rule.no-secrets: it no longer covers src/lib.rs",
    );
}

#[test]
fn a_rule_that_checks_something_else_is_red() {
    let out = ci_after(|c| c.replace("changed = [\"secrets/**\"]", "changed = [\"keys/**\"]"));
    assert_weakens(&out, "weakens rule.no-secrets: it checks something else");
}

#[test]
fn raising_levels_and_rewording_a_rule_is_fine() {
    let out = ci_after(|c| {
        c.replace("F401 = \"flag\"", "F401 = \"gate\"")
            .replace("keep secrets out", "never commit secrets")
            .replace("level = \"flag\"", "level = \"gate\"")
    });
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);
}

// Settings and the environment are part of the floor

/// Tool settings, agent settings, and an environment.
const TUNED: &str = r#"
[env]
prepare = "true"
inputs = ["env.nix"]
up = "true"
down = "true"
env = ["HOME"]

[settings.clippy]
allow-unwrap-in-tests = false

[settings.ruff]
line-length = 100

[settings.claude]
permissions = { allow = ["Bash(ls)"] }
"#;

/// A branch whose config turns `TUNED` into `edit(TUNED)`, with the tool files synced on both
/// sides, and what CI says about it.
fn ci_after_tuning(edit: impl Fn(&str) -> String) -> common::Output {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}{TUNED}"));
    repo.fz(&["setup", "sync"]);
    repo.commit("sync");
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    repo.write(
        "fearlezz.toml",
        &full(&format!("{NO_PROOF}{CHECKS}{}", edit(TUNED))),
    );
    repo.fz(&["setup", "sync"]);
    repo.commit("tune");
    ci(&repo)
}

/// A synced repository with `TUNED`, and a branch whose only change is `fearlezz.toml` turned
/// into `edit(TUNED)`, left unsynced.
fn config_only_branch(edit: impl Fn(&str) -> String) -> Repo {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}{TUNED}"));
    repo.fz(&["setup", "sync"]);
    repo.commit("sync");
    repo.branch("feat/x");
    repo.write(
        "fearlezz.toml",
        &full(&format!("{NO_PROOF}{CHECKS}{}", edit(TUNED))),
    );
    repo.commit("tune");
    repo
}

#[test]
fn settings_changed_without_a_sync_are_caught() {
    let repo = config_only_branch(|c| c.replace("Bash(ls)", "Bash(eza)"));
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("differs from the settings in fearlezz.toml"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_change_to_the_config_alone_runs_every_check() {
    let repo = config_only_branch(|c| {
        format!("{c}\n[check.extra]\nrun = \"true\"\nstage = \"working\"\ninputs = [\"lib/**\"]\n")
    });
    let out = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    for check in ["tests", "e2e", "docs"] {
        assert_eq!(
            runs(&repo.path(&format!(".runs/{check}"))),
            1,
            "{check}: {}",
            out.stdout
        );
    }
    assert!(out.stdout.contains("passed extra"), "{}", out.stdout);
}

#[test]
fn adding_a_tool_setting_is_red_and_named() {
    let out = ci_after_tuning(|c| c.replace("line-length = 100", "line-length = 100\nfix = true"));
    assert_weakens(&out, "weakens settings.ruff.fix: it is added (true)");
}

#[test]
fn changing_a_tool_setting_is_red_and_named() {
    let out = ci_after_tuning(|c| {
        c.replace(
            "allow-unwrap-in-tests = false",
            "allow-unwrap-in-tests = true",
        )
    });
    assert_weakens(
        &out,
        "weakens settings.clippy.allow-unwrap-in-tests: it changes from false to true",
    );
}

#[test]
fn removing_a_tool_setting_is_red_and_named() {
    let out = ci_after_tuning(|c| c.replace("line-length = 100\n", ""));
    assert_weakens(
        &out,
        "weakens settings.ruff.line-length: it is removed (was 100)",
    );
}

/// A synced repository whose config uses `base`, and a synced branch that turns it into
/// `head`, and what CI says about it. Each is the `use` line and then tables; the pieces'
/// checks are off, so only the floor can fail.
fn ci_from_to(base: (&str, &str), head: (&str, &str)) -> common::Output {
    let config = |(pieces, tables): (&str, &str)| format!("{pieces}{NO_PROOF}{CHECKS}{tables}");
    let repo = repo_with(&config(base));
    repo.fz(&["setup", "sync"]);
    repo.commit("sync");
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    repo.write("fearlezz.toml", &full(&config(head)));
    repo.fz(&["setup", "sync"]);
    repo.commit("tune");
    ci(&repo)
}

const TYPESCRIPT: (&str, &str) = ("use = [\"typescript\"]\n", "[check.tsc]\noff = true\n");

const BIOME: (&str, &str) = (
    "use = [\"typescript\", \"biome\"]\n",
    "[check.tsc]\noff = true\n\n[check.biome-lint]\noff = true\n\n[check.biome-format]\noff = true\n",
);

#[test]
fn adding_a_tool_with_its_settings_is_fine() {
    let out = ci_from_to(TYPESCRIPT, BIOME);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);
}

#[test]
fn adding_a_setting_to_a_tool_the_base_has_is_red_and_named() {
    let wider = format!("{}\n[settings.biome.formatter]\nlineWidth = 120\n", BIOME.1);
    let out = ci_from_to(BIOME, (BIOME.0, &wider));
    assert_weakens(
        &out,
        "weakens settings.biome.formatter.lineWidth: it is added (120)",
    );
}

/// A base that runs Biome through a check of its own, reading Biome's findings, with no Biome
/// settings: settings the change gives Biome still count.
#[test]
fn a_setting_for_a_tool_the_base_reads_the_findings_of_is_red_and_named() {
    let own = "[check.tsc]\noff = true\n\n[check.lint]\nrun = \"true\"\nstage = \"working\"\nfindings = { read = \"sarif\", lints = [\"biome\"] }\n";
    let off = format!("{own}\n[settings.biome.linter]\nenabled = false\n");
    let out = ci_from_to((TYPESCRIPT.0, own), (TYPESCRIPT.0, &off));
    assert_weakens(
        &out,
        "weakens settings.biome.linter.enabled: it is added (false)",
    );
}

#[test]
fn agent_settings_may_change() {
    let out = ci_after_tuning(|c| c.replace("Bash(ls)", "Bash(eza)"));
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("weakens"), "{}", out.stdout);
}

#[test]
fn changing_an_env_command_is_red_and_named() {
    let out = ci_after_tuning(|c| c.replace("prepare = \"true\"", "prepare = \"echo skip\""));
    assert_weakens(
        &out,
        "weakens env.prepare: it changes from true to echo skip",
    );
}

#[test]
fn adding_a_shell_is_red_and_named() {
    let out =
        ci_after_tuning(|c| c.replace("prepare = \"true\"", "prepare = \"true\"\nshell = \"env\""));
    assert_weakens(&out, "weakens env.shell: it is added (env)");
}

#[test]
fn removing_a_service_command_is_red_and_named() {
    let out = ci_after_tuning(|c| c.replace("down = \"true\"\n", ""));
    assert_weakens(&out, "weakens env.down: it is removed (was true)");
}

#[test]
fn changing_the_env_variables_is_red_and_named() {
    let out = ci_after_tuning(|c| c.replace("env = [\"HOME\"]", "env = [\"CI\"]"));
    assert_weakens(&out, "weakens env.env: it changes (+CI, -HOME)");
}

#[test]
fn changing_the_env_inputs_weakens_nothing() {
    for inputs in ["inputs = []", "inputs = [\"env.nix\", \"env.lock\"]"] {
        let out = ci_after_tuning(|c| c.replace("inputs = [\"env.nix\"]", inputs));
        assert!(out.ok, "{inputs}: {}", out.stdout);
        assert!(!out.stdout.contains("weakens"), "{inputs}: {}", out.stdout);
    }
}

// Proof is about behaviour, not files

#[test]
fn a_changed_file_no_check_lists_in_its_inputs_blocks_nothing() {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("README.md", "changed\n");
    repo.commit("readme");
    let out = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("unproven"), "{}", out.stdout);
}

#[test]
fn a_file_the_base_declares_as_needing_no_proof_is_fine() {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("docs/readme.md", "changed\n");
    repo.commit("docs");
    let out = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
}

#[test]
fn dropping_a_negation_from_no_proof_weakens_it_and_adding_one_does_not() {
    let narrowed = "no_proof = [\"docs/**\", \"!docs/api/**\"]\n";
    let repo = repo_with(&format!("{narrowed}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("fearlezz.toml", &full(&format!("{NO_PROOF}{CHECKS}")));
    repo.commit("drop the negation");
    let out = ci(&repo);
    assert!(
        out.stdout.contains(
            "weakens no_proof: it no longer takes docs/api/** back from needing no proof"
        ),
        "{}",
        out.stdout
    );

    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("fearlezz.toml", &full(&format!("{narrowed}{CHECKS}")));
    repo.commit("add a negation");
    let out = ci(&repo);
    assert!(!out.stdout.contains("weakens no_proof"), "{}", out.stdout);
}

#[test]
fn reordering_no_proof_so_a_negation_no_longer_holds_weakens_it() {
    let narrowed = "no_proof = [\"docs/**\", \"!docs/api/**\"]\n";
    let reordered = "no_proof = [\"!docs/api/**\", \"docs/**\"]\n";
    let repo = repo_with(&format!("{narrowed}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("fearlezz.toml", &full(&format!("{reordered}{CHECKS}")));
    repo.commit("reorder");
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens no_proof: it reorders its globs so more files need no proof"),
        "{}",
        out.stdout
    );

    // A `!` glob put in anywhere only narrows, and so does dropping a positive glob.
    for (base, head) in [
        (
            r#"["docs/**", "*.md"]"#,
            r#"["docs/**", "!docs/api/**", "*.md"]"#,
        ),
        (r#"["docs/**", "*.md"]"#, r#"["*.md", "!docs/api/**"]"#),
        (
            r#"["!a/**", "docs/**", "*.md"]"#,
            r#"["!a/**", "*.md", "!b/**", "docs/**"]"#,
        ),
    ] {
        let repo = repo_with(&format!("no_proof = {base}\n{CHECKS}"));
        repo.branch("feat/x");
        repo.write(
            "fearlezz.toml",
            &full(&format!("no_proof = {head}\n{CHECKS}")),
        );
        repo.commit("narrow");
        let out = ci(&repo);
        assert!(
            !out.stdout.contains("weakens no_proof"),
            "{base} to {head}: {}",
            out.stdout
        );
    }

    // Positive globs side by side mean the same in any order.
    let both = "no_proof = [\"docs/**\", \"*.md\"]\n";
    let swapped = "no_proof = [\"*.md\", \"docs/**\"]\n";
    let repo = repo_with(&format!("{both}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("fearlezz.toml", &full(&format!("{swapped}{CHECKS}")));
    repo.commit("swap");
    let out = ci(&repo);
    assert!(!out.stdout.contains("weakens no_proof"), "{}", out.stdout);
}

#[test]
fn the_change_cannot_declare_its_own_files_as_needing_no_proof() {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("README.md", "changed\n");
    repo.write(
        "fearlezz.toml",
        &full(&format!("no_proof = [\"docs/**\", \"*.md\"]\n{CHECKS}")),
    );
    repo.commit("readme");
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens no_proof: it newly says *.md needs no proof"),
        "{}",
        out.stdout
    );
}

// The proof is what CI ran, not what the change says about itself

#[test]
fn a_code_change_needs_no_goal_or_claims() {
    let repo = repo_with(&format!("{NO_PROOF}{CHECKS}"));
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    let out = ci(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("claim"), "{}", out.stdout);
}

// The agent finds out at its own final run

#[test]
fn the_final_run_of_the_work_reports_a_weakening_too() {
    let repo = branch_with_change();
    with_checks(&repo, &CHECKS.replace("test ! -e src/broken", "true"));
    let out = repo.fz(&["run", "--stage", "merge", "--reason", "done"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("weakens tests"), "{}", out.stdout);
    assert!(!out.stdout.contains("ready to merge"), "{}", out.stdout);
}

#[test]
fn the_job_summary_names_the_pull_requests_head_not_the_merge_commit() {
    let repo = branch_with_change();
    let head = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    let short = repo
        .git(&["rev-parse", "--short", "HEAD"])
        .trim()
        .to_string();
    // GitHub checks out a merge of the head into the base branch.
    repo.git(&["checkout", "-q", "--detach", "main"]);
    repo.write("src/other.rs", "fn c() {}\n");
    repo.commit("base moved on");
    repo.git(&["merge", "-q", "--no-ff", "--no-edit", "feat/x"]);
    let merge = repo
        .git(&["rev-parse", "--short", "HEAD"])
        .trim()
        .to_string();
    let event = repo.path(".runs/event.json");
    std::fs::write(
        &event,
        format!(r#"{{"pull_request": {{"head": {{"sha": "{head}"}}}}}}"#),
    )
    .unwrap();
    let (_, text) = summary_with(&repo, &[("GITHUB_EVENT_PATH", event.to_str().unwrap())]);
    assert!(
        text.contains(&format!("commit {short} (merged with main as {merge})")),
        "{text}"
    );
}

// Changed looks on the pull request

/// Records two stills, `home` in the color `src/color.txt` names and `about` in white.
const RECORD: &str = r#"set -e
still() {
  ffmpeg -v error -nostdin -f lavfi -i "color=c=$2:s=64x48" -frames:v 1 "$FEARLEZZ_OUT/$1.png"
  echo "{\"kind\":\"still\",\"file\":\"$1.png\"}" >> "$FEARLEZZ_OUT/proof.jsonl"
}
still home "$(cat src/color.txt)"
still about white
"#;

const SCREENS: &str = r#"
[check.screens]
run = "sh record.sh"
stage = "look"
inputs = ["src/**", "record.sh"]
"#;

/// A branch whose `home` still turns from red to `color`.
fn screens_branch(color: &str) -> Repo {
    let repo = screens_main();
    repo.write("src/color.txt", color);
    repo.commit("color");
    repo
}

/// The stills on `main`, and a branch `feat/look` off it with nothing changed yet.
fn screens_main() -> Repo {
    let repo = Repo::new(
        SCREENS,
        &[
            (".gitignore", ".runs/\n"),
            ("record.sh", RECORD),
            ("src/color.txt", "red"),
            ("src/other.txt", "a"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/look");
    repo
}

#[test]
fn changed_pictures_are_listed_and_neither_block_nor_wait() {
    let repo = screens_branch("blue");
    let (out, text) = summary(&repo);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(text.contains("**Proven**"), "{text}");
    assert!(text.contains("#### Changed looks"), "{text}");
    assert!(
        text.contains("A person reviews these pictures and texts on the pull request."),
        "{text}"
    );
    assert!(!text.contains("/fearlezz"), "{text}");
    assert!(!text.contains("<!--"), "{text}");
    assert!(
        out.stdout.contains("look screens: 1 changed, 1 same"),
        "{}",
        out.stdout
    );
}

#[test]
fn the_job_summary_lists_the_changed_pictures() {
    let repo = screens_branch("blue");
    let (out, text) = summary(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(!text.contains("<img"), "nothing serves them: {text}");
    assert!(text.contains("**home.png** changed"), "{text}");
    assert!(!text.contains("**about.png**"), "{text}");
}

#[test]
fn the_job_summary_marks_flaky_pictures() {
    let record = RECORD.replace("still about white", "still about \"$(cat src/about.txt)\"");
    let repo = Repo::new(
        &format!("{SCREENS}flaky = [\"about.png\"]\n"),
        &[
            (".gitignore", ".runs/\n"),
            ("record.sh", &record),
            ("src/color.txt", "red"),
            ("src/about.txt", "white"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/look");
    repo.write("src/color.txt", "blue");
    repo.write("src/about.txt", "black");
    repo.commit("colors");
    let (out, text) = summary(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(text.contains("**home.png** changed:"), "{text}");
    assert!(text.contains("**about.png** changed (flaky)"), "{text}");
}

#[test]
fn markdown_in_names_cannot_break_the_tables() {
    let repo = branch_with_change();
    with_checks(
        &repo,
        &CHECKS.replace(
            "[check.tests]\nrun = \"",
            "[check.tests]\nrun = \"echo '<b>|x' >/dev/null; ",
        ),
    );
    // A new command weakens the check, which is beside the point here.
    let (_, text) = summary(&repo);
    assert!(text.contains("| `echo '<b>\\|x' >/dev/null; "), "{text}");
}

#[test]
fn pictures_that_stay_the_same_leave_the_commit_proven() {
    let repo = screens_main();
    repo.write("src/other.txt", "b");
    repo.commit("other");
    let (out, text) = summary(&repo);
    assert!(out.ok, "{}", out.stdout);
    assert!(text.contains("**Proven**"), "{text}");
    assert!(!text.contains("Changed looks"), "{text}");
}

#[test]
fn a_failing_check_stays_not_proven_with_changed_pictures() {
    let repo = screens_branch("blue");
    repo.write(
        "fearlezz.toml",
        &full(&format!(
            "{SCREENS}\n[check.unit]\nrun = \"false\"\nstage = \"working\"\ninputs = [\"src/**\"]\n"
        )),
    );
    repo.commit("unit");
    let (out, text) = summary(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(!text.contains("**Proven**:"), "{text}");
    assert!(text.contains("**home.png** changed"), "{text}");
}

#[test]
fn the_hidden_setup_needs_command_is_gone() {
    let repo = screens_branch("blue");
    assert!(!repo.fz(&["setup", "needs"]).ok);
    assert!(!repo.fz(&["run", "--ci", "--pictures", "x"]).ok);
}

// On GitHub Actions: CI proves and writes nothing to GitHub

/// A workflow's run of `fearlezz run --ci` for `event` (written to the event file), in `dir`,
/// with a workflow token and the fake API, and the job summary it wrote.
fn on_actions(
    gh: &FakeGitHub,
    dir: &std::path::Path,
    name: &str,
    event: &serde_json::Value,
) -> (common::Output, String) {
    on_actions_env(gh, dir, name, event, &[])
}

/// [`on_actions`], with `extra` set too.
fn on_actions_env(
    gh: &FakeGitHub,
    dir: &std::path::Path,
    name: &str,
    event: &serde_json::Value,
    extra: &[(&str, &str)],
) -> (common::Output, String) {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("event.json");
    std::fs::write(&file, event.to_string()).unwrap();
    let summary = temp.path().join("summary.md");
    let temp_dir = temp.path().to_str().unwrap();
    let graphql = format!("{}/graphql", gh.url);
    let mut env = vec![
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_EVENT_NAME", name),
        ("GITHUB_EVENT_PATH", file.to_str().unwrap()),
        ("GITHUB_TOKEN", "token"),
        ("GITHUB_API_URL", &gh.url),
        ("GITHUB_GRAPHQL_URL", &graphql),
        ("GITHUB_SERVER_URL", "https://github.com"),
        ("GITHUB_REPOSITORY", "owner/repo"),
        ("GITHUB_RUN_ID", "42"),
        ("GITHUB_RUN_ATTEMPT", "1"),
        ("GITHUB_STEP_SUMMARY", summary.to_str().unwrap()),
        ("RUNNER_TEMP", temp_dir),
    ];
    env.extend_from_slice(extra);
    let out = common::fz_at_env(dir, &["run", "--ci"], &env);
    let text = std::fs::read_to_string(&summary).unwrap_or_default();
    (out, text)
}

/// The event of pull request 7 at `head`, opened from `from` (this repository or a fork).
fn pull_request(head: &str, from: &str) -> serde_json::Value {
    serde_json::json!({
        "action": "synchronize",
        "number": 7,
        "pull_request": {
            "number": 7,
            "title": "feat: a change",
            "head": { "sha": head, "repo": { "full_name": from } },
        },
        "repository": { "full_name": "owner/repo" },
    })
}

fn head_of(repo: &Repo) -> String {
    repo.git(&["rev-parse", "HEAD"]).trim().to_string()
}

#[test]
fn on_a_pull_request_ci_proves_and_writes_nothing_to_github() {
    let gh = FakeGitHub::start();
    let repo = screens_branch("blue");
    let event = pull_request(&head_of(&repo), "owner/repo");
    let (out, text) = on_actions(&gh, &repo.root, "pull_request", &event);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(text.contains("**Proven**"), "{text}");
    assert!(text.contains("**home.png** changed"), "{text}");
    assert!(gh.writes().is_empty(), "{:?}", gh.writes());
}

#[test]
fn a_weakening_fails_a_pull_request_and_writes_nothing_to_github() {
    for from in ["owner/repo", "someone/repo"] {
        let gh = FakeGitHub::start();
        let repo = branch_with_change();
        with_checks(&repo, &CHECKS.replace("test ! -e src/broken", "true"));
        let event = pull_request(&head_of(&repo), from);
        let (out, text) = on_actions(&gh, &repo.root, "pull_request", &event);
        assert!(!out.ok, "{from}: {}\n{}", out.stdout, out.stderr);
        assert!(
            out.stdout
                .contains("weakens tests: it runs another command"),
            "{from}: {}",
            out.stdout
        );
        assert!(text.contains("**Not proven**"), "{from}: {text}");
        assert!(text.contains("check `tests` is weaker"), "{from}: {text}");
        assert!(gh.writes().is_empty(), "{from}: {:?}", gh.writes());
    }
}

// A weakened proof fails everywhere

#[test]
fn a_weakening_still_fails_a_ci_run_outside_a_pull_request() {
    let repo = branch_with_change();
    with_checks(&repo, &CHECKS.replace("test ! -e src/broken", "true"));
    let (out, text) = summary(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(text.contains("merges past the required check"), "{text}");
}

// ffmpeg on the runner

/// A push to `main` proven on the fake, with no pull request.
fn pushed(repo: &Repo) -> common::Output {
    pushed_env(repo, &[])
}

/// [`pushed`], with `extra` set too.
fn pushed_env(repo: &Repo, extra: &[(&str, &str)]) -> common::Output {
    let gh = FakeGitHub::start();
    let event = serde_json::json!({ "ref": "refs/heads/main" });
    let (out, _) = on_actions_env(&gh, &repo.root, "push", &event, extra);
    assert!(gh.writes().is_empty(), "{:?}", gh.writes());
    out
}

/// In CI the pull request title decides whether a change is a fix, so the proof runs again
/// when the title changes.
#[test]
fn the_proof_workflows_run_again_when_the_title_changes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let types = "pull_request:\n    types: [opened, synchronize, reopened, edited]";
    let own = std::fs::read_to_string(root.join(".github/workflows/proof.yml")).unwrap();
    assert!(own.contains(&format!("  {types}")), "{own}");
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let shown = readme
        .split("# .github/workflows/proof.yml")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .unwrap();
    assert!(shown.contains(&format!("  {types}")), "{shown}");
    // A job skipped by a condition counts as passed for a required check, so an edit never
    // skips the proof: a description edit must not unblock a red pull request.
    // A new description waits for the proof that runs instead of throwing it away. A new title or
    // base cancels it, since it would end green on what it never judged.
    for workflow in [own.as_str(), shown] {
        let cancel = workflow
            .lines()
            .find(|l| l.trim_start().starts_with("cancel-in-progress:"))
            .unwrap();
        assert!(
            cancel.contains(
                "github.event.action != 'edited' || github.event.changes.title != null || \
                 github.event.changes.base != null"
            ),
            "{cancel}"
        );
        assert_eq!(workflow.matches("event.changes").count(), 2, "{workflow}");
    }
}

/// GitHub lets a job with `always()` finish in a run that was cancelled, so a gate would turn
/// green on the title or commit that is no longer there. With `!cancelled()` it ends cancelled,
/// which is no pass, and it still judges a run in which only a leg was cancelled.
#[test]
fn the_gate_of_a_cancelled_run_never_passes() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in [
        ".github/workflows/proof.yml",
        ".github/workflows/prove.yml",
        "README.md",
    ] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let gates: Vec<&str> = text
            .split("needs: [plan, leg]\n")
            .skip(1)
            .filter_map(|after| after.lines().next())
            .map(str::trim)
            .collect();
        assert_eq!(gates, ["if: ${{ !cancelled() }}"], "{file}");
    }
}

#[test]
fn checks_that_record_pictures_get_ffmpeg_on_the_runner() {
    for field in [
        "films = \"films/*.webm\"",
        "record = { film = \"home\", seconds = 1 }",
    ] {
        let repo = Repo::new(
            &format!("[check.ui]\nrun = \"true\"\nstage = \"working\"\n{field}\n"),
            &[],
        );
        let out = pushed(&repo);
        assert!(
            out.stdout.contains("ffmpeg for the pictures"),
            "{field}: {}",
            out.stdout
        );
    }
    let plain = Repo::new("[check.unit]\nrun = \"true\"\nstage = \"working\"\n", &[]);
    let out = pushed(&plain);
    assert!(!out.stdout.contains("ffmpeg"), "{}", out.stdout);
}

/// A folder holding ffmpeg and ffprobe that do nothing.
fn fake_ffmpeg(dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    for name in ["ffmpeg", "ffprobe"] {
        let path = dir.join(name);
        executable(&path, "#!/bin/sh\nexit 0\n");
    }
}

/// The pinned ffmpeg is the runner's last resort: the project's shell comes first, then PATH.
#[test]
fn the_pinned_ffmpeg_is_used_only_when_the_shell_and_path_have_none() {
    let cache = tempfile::tempdir().unwrap();
    // Already in the tool cache, so it is never downloaded here.
    fake_ffmpeg(&cache.path().join("fearlezz-ffmpeg/b6.1.1"));
    let cache = cache.path().to_str().unwrap();
    let bare = common::bare_path(&["sh", "git", "env", "curl", "true"]);
    let bare = bare.path().to_str().unwrap();
    let check = "[check.ui]\nrun = \"true\"\nstage = \"working\"\nfilms = \"films/*.webm\"\n";

    let shell = tempfile::tempdir().unwrap();
    fake_ffmpeg(shell.path());
    let config = format!(
        "{check}[env]\nshell = 'env \"PATH={}:$PATH\"'\n",
        shell.path().display()
    );
    let out = pushed_env(
        &Repo::new(&config, &[]),
        &[("RUNNER_TOOL_CACHE", cache), ("PATH", bare)],
    );
    assert!(
        out.stdout
            .contains("ffmpeg for the pictures: the project's shell"),
        "{}",
        out.stdout
    );

    let path = tempfile::tempdir().unwrap();
    fake_ffmpeg(path.path());
    let with_ffmpeg = format!("{}:{bare}", path.path().display());
    // Without a shell of its own the project runs with Fearlezz's PATH.
    let repo = Repo::new(check, &[]);
    let out = pushed_env(
        &repo,
        &[("RUNNER_TOOL_CACHE", cache), ("PATH", &with_ffmpeg)],
    );
    assert!(
        out.stdout
            .contains("ffmpeg for the pictures: the one on PATH"),
        "{}",
        out.stdout
    );

    let out = pushed_env(&repo, &[("RUNNER_TOOL_CACHE", cache), ("PATH", bare)]);
    if cfg!(target_os = "linux") {
        assert!(
            out.stdout.contains(&format!(
                "ffmpeg for the pictures: 7.0.2, installed into {cache}"
            )),
            "{}",
            out.stdout
        );
    } else {
        // There is no pinned build for this system.
        assert!(
            out.stdout.contains("::warning::Fearlezz needs ffmpeg"),
            "{}",
            out.stdout
        );
    }
}

/// GitHub evaluates an expression anywhere in an action's metadata, so one in a description
/// fails every job that loads the action.
#[test]
fn the_actions_descriptions_hold_no_expression() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let action = std::fs::read_to_string(root.join("action.yml")).unwrap();
    let inputs = action.split("\nruns:").next().unwrap();
    let expressions: Vec<&str> = inputs
        .lines()
        .filter(|l| l.contains("${{") && !l.trim_start().starts_with("value:"))
        .collect();
    assert_eq!(expressions, Vec::<&str>::new(), "{inputs}");
}

#[test]
fn a_scheduled_check_keeps_its_floor() {
    let scheduled = CHECKS.replacen(
        "stage = \"working\"",
        "stage = \"working\"\nschedule = true",
        1,
    );
    let repo = repo_with(&format!("{NO_PROOF}{scheduled}"));
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.write(
        "fearlezz.toml",
        &full(&format!(
            "{NO_PROOF}{}",
            scheduled.replace("test ! -e src/broken", "true")
        )),
    );
    repo.commit("change");
    let out = ci(&repo);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("weakens tests: it runs another command"),
        "{}",
        out.stdout
    );
}
