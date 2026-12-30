//! Proving a commit in several CI jobs: checks bound to platforms, a plan of the legs a
//! matrix runs, each leg running its own checks, and a gate that combines their proofs into
//! one, the required check.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Repo, executable, runs};
use fearlezz_proof::Proof;
use fearlezz_proof::events::{Run, RunCheck, RunState, Source};
use fearlezz_proof::review::{self, Verdict};
use serde_json::Value;

/// An OS that is never this machine's, so a platform on it is never local.
fn elsewhere() -> &'static str {
    if std::env::consts::OS == "linux" {
        "windows"
    } else {
        "linux"
    }
}

/// Two platforms; `fmt` runs on the default one, `tests` on both, `ui` in a job of its own on
/// macos. Each check appends a line to `.runs/<name>`; `tests` fails while `src/broken` exists.
const CONFIG: &str = r#"
no_proof = ["docs/**"]

[platform.linux]
runs-on = "ubuntu-latest"
default = true

[platform.mac]
runs-on = "macos-latest"
matrix = { xcode = "16" }

[check.fmt]
run = "echo run >> .runs/fmt"
stage = "working"
inputs = ["src/**"]
timeout = "5m"

[check.tests]
run = "echo run >> .runs/tests; test ! -e src/broken"
stage = "working"
on = ["linux", "mac"]
inputs = ["src/**"]
timeout = "20m"

[check.ui]
run = "echo run >> .runs/ui"
stage = "merge"
on = ["mac"]
job = "ui"
inputs = ["ui/**"]
"#;

fn repo_with(config: &str) -> Repo {
    let repo = Repo::new(
        config,
        &[
            (".gitignore", ".runs/\nlegs/\nout/\nbase/\n"),
            ("src/lib.rs", "fn a() {}\n"),
            ("ui/app.rs", "fn ui() {}\n"),
            ("docs/readme.md", "docs\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo
}

/// A branch off `main` with a change the checks read.
fn branch() -> Repo {
    let repo = repo_with(CONFIG);
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    repo
}

fn plan(repo: &Repo, extra: &[&str], env: &[(&str, &str)]) -> Vec<Value> {
    let mut args = vec!["run", "--ci", "--plan"];
    args.extend_from_slice(extra);
    let out = repo.fz_env(&args, env);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let legs: Value =
        serde_json::from_str(out.stdout.trim()).unwrap_or_else(|e| panic!("{e}: {}", out.stdout));
    legs.as_array().unwrap().clone()
}

fn leg<'a>(legs: &'a [Value], id: &str) -> &'a Value {
    legs.iter()
        .find(|l| l["leg"] == id)
        .unwrap_or_else(|| panic!("no leg {id} in {legs:?}"))
}

/// Runs leg `id` with its bundle in `legs/<id>`.
fn run_leg(repo: &Repo, id: &str, checks: &[&str], env: &[(&str, &str)]) -> common::Output {
    let dir = repo.path(&format!("legs/{}", id.replace('/', "-")));
    let mut args = vec!["run", "--ci", "--leg", id, "--proof", dir.to_str().unwrap()];
    args.extend_from_slice(checks);
    repo.fz_env(&args, env)
}

/// The gate over `legs/`, its job summary and its combined proof.
fn gate(repo: &Repo, extra: &[&str], env: &[(&str, &str)]) -> (common::Output, String, Value) {
    let summary = repo.path(".runs/summary.md");
    if summary.exists() {
        std::fs::remove_file(&summary).unwrap();
    }
    let legs = repo.path("legs");
    std::fs::create_dir_all(&legs).unwrap();
    let out_dir = repo.path("out");
    let mut all = vec![("GITHUB_STEP_SUMMARY", summary.to_str().unwrap())];
    all.extend_from_slice(env);
    let mut args = vec![
        "run",
        "--ci",
        "--gate",
        legs.to_str().unwrap(),
        "--proof",
        out_dir.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    let out = repo.fz_env(&args, &all);
    let text = std::fs::read_to_string(&summary)
        .unwrap_or_else(|_| panic!("{}\n{}", out.stdout, out.stderr));
    let proof = std::fs::read(out_dir.join("proof.json"))
        .map(|b| serde_json::from_slice(&b).unwrap())
        .unwrap_or(Value::Null);
    (out, text, proof)
}

fn assert_ok(out: &common::Output) {
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

// Platforms in fearlezz.toml

#[test]
fn a_check_on_an_unknown_platform_is_an_error() {
    let repo = repo_with(&CONFIG.replace(r#"on = ["mac"]"#, r#"on = ["windows"]"#));
    let out = repo.fz(&["run", "--ci", "--plan"]);
    assert!(!out.ok);
    assert!(
        out.stderr
            .contains("check ui: no platform \"windows\"; platforms are linux, mac"),
        "{}",
        out.stderr
    );
}

#[test]
fn several_platforms_need_a_default() {
    let repo = repo_with(&CONFIG.replace("default = true\n", ""));
    let out = repo.fz(&["run", "--ci", "--plan"]);
    assert!(!out.ok);
    assert!(
        out.stderr
            .contains("mark the one a check without `on` runs on with default = true"),
        "{}",
        out.stderr
    );
}

// The plan

#[test]
fn the_plan_has_one_leg_per_platform_and_job() {
    let repo = branch();
    let legs = plan(&repo, &[], &[]);
    assert_eq!(legs.len(), 3, "{legs:?}");
    let linux = leg(&legs, "linux");
    assert_eq!(linux["platform"], "linux");
    assert_eq!(linux["runs-on"], "ubuntu-latest");
    assert_eq!(linux["checks"], "fmt tests");
    // The budgets of its checks, and time to set the job up.
    assert_eq!(linux["timeout-minutes"], 25 + 15);
    let mac = leg(&legs, "mac");
    assert_eq!(mac["checks"], "tests");
    assert_eq!(mac["runs-on"], "macos-latest");
    assert_eq!(mac["xcode"], "16");
    let ui = leg(&legs, "mac/ui");
    assert_eq!(ui["checks"], "ui");
    // A check without a budget leaves the job GitHub's own limit.
    assert_eq!(ui["timeout-minutes"], 360);
}

#[test]
fn a_project_without_platforms_plans_one_leg() {
    let repo = repo_with("[check.a]\nrun = \"true\"\nstage = \"working\"\n");
    let legs = plan(&repo, &[], &[]);
    assert_eq!(legs.len(), 1, "{legs:?}");
    assert_eq!(legs[0]["leg"], "proof");
    assert_eq!(legs[0]["runs-on"], "ubuntu-latest");
    assert_eq!(legs[0]["checks"], "a");
}

// A leg

#[test]
fn a_leg_runs_only_its_checks_and_names_its_platform() {
    let repo = branch();
    let out = run_leg(&repo, "mac", &[], &[]);
    assert_ok(&out);
    assert_eq!(runs(&repo.path(".runs/tests")), 1);
    assert_eq!(runs(&repo.path(".runs/fmt")), 0);
    assert_eq!(runs(&repo.path(".runs/ui")), 0);
    let proof: Value =
        serde_json::from_slice(&std::fs::read(repo.path("legs/mac/proof.json")).unwrap()).unwrap();
    assert_eq!(proof["leg"], "mac");
    assert_eq!(proof["checks"][0]["id"], "tests");
    assert_eq!(proof["checks"][0]["platform"], "mac");
}

#[test]
fn a_leg_runs_the_checks_the_plan_named() {
    let repo = branch();
    let out = run_leg(&repo, "linux", &["tests"], &[]);
    assert_ok(&out);
    assert_eq!(runs(&repo.path(".runs/tests")), 1);
    assert_eq!(runs(&repo.path(".runs/fmt")), 0);
}

#[test]
fn a_leg_refuses_a_check_it_does_not_hold() {
    let repo = branch();
    let out = run_leg(&repo, "linux", &["ui"], &[]);
    assert!(!out.ok);
    assert!(
        out.stderr
            .contains("check ui is not in leg linux; its legs are mac/ui"),
        "{}",
        out.stderr
    );
    let out = run_leg(&repo, "windows", &[], &[]);
    assert!(!out.ok);
    assert!(
        out.stderr
            .contains("no leg \"windows\"; legs are linux, mac, mac/ui"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_leg_leaves_what_the_change_weakens_to_the_gate() {
    let repo = branch();
    repo.write(
        "fearlezz.toml",
        &std::fs::read_to_string(repo.path("fearlezz.toml"))
            .unwrap()
            .replace(r#"on = ["linux", "mac"]"#, r#"on = ["linux"]"#),
    );
    repo.commit("drop mac");
    let out = run_leg(&repo, "linux", &[], &[]);
    assert_ok(&out);
    assert!(
        out.stdout
            .contains("the gate judges what the change weakens"),
        "{}",
        out.stdout
    );
}

// The gate

#[test]
fn the_gate_combines_the_legs_into_one_proof() {
    let repo = branch();
    for id in ["linux", "mac", "mac/ui"] {
        assert_ok(&run_leg(&repo, id, &[], &[]));
    }
    let (out, text, proof) = gate(&repo, &[], &[]);
    assert_ok(&out);
    assert!(text.contains("**Proven**"), "{text}");
    assert!(text.contains("| tests on linux | passed |"), "{text}");
    assert!(text.contains("| tests on mac | passed |"), "{text}");
    assert!(text.contains("| ui on mac | passed |"), "{text}");
    assert_eq!(proof["checks"].as_array().unwrap().len(), 4, "{proof}");
    assert!(proof.get("leg").is_none(), "{proof}");
    assert_eq!(
        out.last_line(),
        "next: this proved the commit, not the work; fearlezz shows where the work stands"
    );
}

#[test]
fn the_gate_fails_when_a_leg_did_not_finish() {
    let repo = branch();
    assert_ok(&run_leg(&repo, "linux", &[], &[]));
    assert_ok(&run_leg(&repo, "mac/ui", &[], &[]));
    let (out, text, _) = gate(&repo, &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(text.contains("check `tests` on mac did not run"), "{text}");
    assert!(text.contains("its leg mac did not finish"), "{text}");
}

#[test]
fn the_gate_fails_when_a_leg_failed() {
    let repo = branch();
    repo.write("src/broken", "x\n");
    repo.commit("break");
    for id in ["linux", "mac", "mac/ui"] {
        run_leg(&repo, id, &[], &[]);
    }
    let (out, text, _) = gate(&repo, &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("| tests on mac | failed |"), "{text}");
}

#[test]
fn the_gate_fails_when_a_check_could_not_run_in_its_leg() {
    // A screen this machine never has: its leg cannot run the check, so it fails, and the
    // bundle it uploads must hold the gate too.
    let screen = if cfg!(target_os = "macos") {
        "linux"
    } else {
        "ios"
    };
    let repo = repo_with(&format!(
        "[platform.anywhere]\nruns-on = \"ubuntu-latest\"\ndefault = true\n\n\
         [check.unit]\nrun = \"true\"\nstage = \"working\"\n\n\
         [check.app-look]\nrun = \"true\"\nstage = \"look\"\nneeds = [\"{screen}\"]\n"
    ));
    let out = run_leg(&repo, "anywhere", &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    let (out, text, proof) = gate(&repo, &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(text.contains("check `app-look` could not run"), "{text}");
    let look = proof["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "app-look")
        .unwrap_or_else(|| panic!("{proof}"));
    assert!(look["failure"].is_object(), "{proof}");
}

// Red before green over the legs

/// `tests` runs on linux and passes whatever its test files say, like a test only another OS
/// runs; `device` runs on mac and runs every test file. Both read `tests/**` as tests.
const RED: &str = r#"
[platform.linux]
runs-on = "ubuntu-latest"
default = true

[platform.mac]
runs-on = "macos-latest"

[check.tests]
run = "test -e src/value"
stage = "working"
inputs = ["src/**", "tests/**"]
test_files = ["tests/**"]

[check.device]
run = "for t in tests/*.sh; do sh \"$t\" || exit 1; done"
stage = "working"
on = ["mac"]
inputs = ["src/**", "tests/**"]
test_files = ["tests/**"]
"#;

/// A `fix:` branch whose `src/value` goes from 1 to 2 with a new test, `test`.
fn fix_branch(test: &str) -> Repo {
    let repo = Repo::new(
        RED,
        &[
            (".gitignore", ".runs/\nlegs/\nout/\n"),
            ("src/value", "1\n"),
            ("tests/old.sh", "test -e src/value\n"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("fix/value");
    repo.write("src/value", "2\n");
    repo.write("tests/new.sh", test);
    repo.commit("fix: the value is two");
    repo
}

#[test]
fn a_leg_whose_tests_pass_on_the_base_leaves_red_before_green_to_the_gate() {
    let repo = fix_branch("test \"$(cat src/value)\" = 2\n");
    let out = run_leg(&repo, "linux", &[], &[]);
    assert_ok(&out);
    assert!(
        out.stdout.contains(
            "not red before green tests: tests/new.sh passes on the base commit too, so it \
             does not show the fix"
        ),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains("the gate judges red before green over every leg"),
        "{}",
        out.stdout
    );
    let leg: Value =
        serde_json::from_slice(&std::fs::read(repo.path("legs/linux/proof.json")).unwrap())
            .unwrap();
    let tests = &leg["checks"][0];
    assert_eq!(tests["red"]["verdict"], "not_red", "{leg}");
    assert!(tests["red"].get("blocks").is_none(), "{leg}");
}

#[test]
fn the_gate_proves_a_fix_whose_tests_fail_on_the_base_on_any_leg() {
    let repo = fix_branch("test \"$(cat src/value)\" = 2\n");
    for id in ["linux", "mac"] {
        assert_ok(&run_leg(&repo, id, &[], &[]));
    }
    let (out, text, proof) = gate(&repo, &[], &[]);
    assert_ok(&out);
    assert!(text.contains("**Proven**"), "{text}");
    assert!(
        text.contains("Red before green: `device` fails on the base commit"),
        "{text}"
    );
    assert!(
        text.contains("Not red before green: `tests` passes on the base commit"),
        "{text}"
    );
    let blocks = proof["checks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["red"].get("blocks").is_some());
    assert!(!blocks, "{proof}");
}

#[test]
fn only_the_gate_says_what_a_split_proof_does_not_show() {
    let head = "What this proof does not show";
    for (test, shown) in [
        ("test -e src/value\n", false),
        ("test \"$(cat src/value)\" = 2\n", true),
    ] {
        let repo = fix_branch(test);
        repo.git(&["commit", "-q", "--amend", "-m", "feat: the value is two"]);
        for id in ["linux", "mac"] {
            let out = run_leg(&repo, id, &[], &[]);
            assert_ok(&out);
            assert!(!out.stdout.contains(head), "{}", out.stdout);
        }
        let (out, text, proof) = gate(&repo, &[], &[]);
        assert_ok(&out);
        assert_eq!(proof["claim"], "feature", "{proof}");
        assert_eq!(!text.contains(head), shown, "{text}");
        assert_eq!(!out.stdout.contains(head), shown, "{}", out.stdout);
        if !shown {
            // Said once, naming both checks.
            for check in ["tests on linux", "device on mac"] {
                let said = format!("the changed tests of `{check}` pass on the base commit too");
                assert_eq!(text.matches(&said).count(), 1, "{text}");
            }
            assert!(!text.contains("Not red before green"), "{text}");
        }
    }
}

#[test]
fn only_the_gate_says_a_split_change_has_no_test() {
    let repo = fix_branch("");
    repo.git(&["rm", "-q", "tests/new.sh"]);
    repo.write("src/more.sh", "true\n");
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "--amend", "-m", "fix: the value is two"]);
    for id in ["linux", "mac"] {
        let out = run_leg(&repo, id, &[], &[]);
        assert_ok(&out);
        assert!(!out.stdout.contains("no test shows"), "{}", out.stdout);
        let leg = std::fs::read_to_string(repo.path(&format!("legs/{id}/proof.json"))).unwrap();
        assert!(!leg.contains("untested"), "{leg}");
    }
    let (out, text, proof) = gate(&repo, &[], &[]);
    assert_ok(&out);
    assert_eq!(proof["untested"][0], "src/more.sh", "{proof}");
    assert_eq!(text.matches("no test shows the fix").count(), 1, "{text}");
}

#[test]
fn the_gate_holds_a_fix_whose_tests_pass_on_the_base_on_every_leg() {
    let repo = fix_branch("test -e src/value\n");
    for id in ["linux", "mac"] {
        assert_ok(&run_leg(&repo, id, &[], &[]));
    }
    let (out, text, _) = gate(&repo, &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("**Not proven**"), "{text}");
    assert!(
        text.contains("| the tests of `tests` do not show the fix |"),
        "{text}"
    );
    assert!(
        text.contains("| the tests of `device` do not show the fix |"),
        "{text}"
    );
    assert!(
        out.stdout
            .contains("blocked: the tests of `device` do not show the fix"),
        "{}",
        out.stdout
    );
}

#[test]
fn dropping_a_platform_from_a_check_weakens_it_at_the_gate() {
    let repo = branch();
    repo.write(
        "fearlezz.toml",
        &std::fs::read_to_string(repo.path("fearlezz.toml"))
            .unwrap()
            .replace(r#"on = ["linux", "mac"]"#, r#"on = ["linux"]"#),
    );
    repo.commit("drop mac");
    for id in ["linux", "mac/ui"] {
        assert_ok(&run_leg(&repo, id, &[], &[]));
    }
    let (out, text, _) = gate(&repo, &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("it no longer runs on mac"), "{text}");
}

#[test]
fn moving_a_platform_to_another_machine_weakens_it_at_the_gate() {
    let repo = branch();
    repo.write(
        "fearlezz.toml",
        &std::fs::read_to_string(repo.path("fearlezz.toml"))
            .unwrap()
            .replace(
                r#"matrix = { xcode = "16" }"#,
                r#"matrix = { xcode = "15" }"#,
            ),
    );
    repo.commit("older xcode");
    for id in ["linux", "mac", "mac/ui"] {
        assert_ok(&run_leg(&repo, id, &[], &[]));
    }
    let (out, text, _) = gate(&repo, &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("it runs on another machine"), "{text}");
}

/// A push that proves everything fresh is what catches a check whose inputs leave a file out.
#[test]
fn keeping_passes_on_a_push_weakens_the_platform_at_the_gate() {
    let repo = branch();
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let keeps = config.replace(
        "runs-on = \"macos-latest\"",
        "runs-on = \"macos-latest\"\nreuse-on-push = true",
    );
    repo.write("fearlezz.toml", &keeps);
    repo.commit("keep the mac's passes");
    for id in ["linux", "mac", "mac/ui"] {
        assert_ok(&run_leg(&repo, id, &[], &[]));
    }
    let (out, text, _) = gate(&repo, &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(text.contains("no longer always proves it fresh"), "{text}");
}

// Time budgets

#[test]
fn a_check_over_its_budget_is_stopped_and_fails() {
    let repo =
        repo_with("[check.slow]\nrun = \"sleep 30\"\nstage = \"working\"\ntimeout = \"1s\"\n");
    let clock = std::time::Instant::now();
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok);
    assert!(clock.elapsed().as_secs() < 20, "it waited for the command");
    assert!(
        out.stdout.contains("exceeded its 1s budget"),
        "{}",
        out.stdout
    );
}

// Locally

#[test]
fn locally_a_missing_test_is_left_to_ci_when_pictures_are() {
    for (texts, told) in [("texts = \"*.txt\"\n", false), ("", true)] {
        let config = format!(
            "[platform.here]\nruns-on = \"ubuntu-latest\"\ndefault = true\n\n\
             [platform.there]\nruns-on = \"windows-latest\"\nos = \"{}\"\n\n\
             [check.a]\nrun = \"true\"\nstage = \"working\"\ntest_files = [\"tests/**\"]\n\n\
             [check.b]\nrun = \"true\"\nstage = \"working\"\non = [\"there\"]\n{texts}",
            elsewhere()
        );
        let repo = repo_with(&config);
        repo.write("tests/old.sh", "true\n");
        repo.commit("a test");
        repo.branch("feat/x");
        repo.write("src/more.sh", "true\n");
        repo.commit("feat: more");
        let out = repo.fz(&["run", "--stage", "merge"]);
        assert_ok(&out);
        assert_eq!(out.stdout.contains("no test shows"), told, "{}", out.stdout);
    }
}

#[test]
fn locally_a_check_no_platform_fits_is_left_to_ci() {
    let config = format!(
        "[platform.here]\nruns-on = \"ubuntu-latest\"\ndefault = true\n\n\
         [platform.there]\nruns-on = \"windows-latest\"\nos = \"{}\"\n\n\
         [check.a]\nrun = \"echo run >> .runs/a\"\nstage = \"working\"\n\n\
         [check.b]\nrun = \"echo run >> .runs/b\"\nstage = \"working\"\non = [\"there\"]\n",
        elsewhere()
    );
    let repo = repo_with(&config);
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    let out = repo.fz(&["run", "--stage", "working"]);
    assert_ok(&out);
    assert_eq!(runs(&repo.path(".runs/a")), 1, "{}", out.stdout);
    assert_eq!(runs(&repo.path(".runs/b")), 0);
    assert!(
        out.stdout.contains("left to CI b: runs on there"),
        "{}",
        out.stdout
    );
    let out = repo.fz(&["run", "--stage", "merge"]);
    assert_ok(&out);
    assert_eq!(
        out.last_line(),
        "next: all proof is in: ready to merge",
        "{}",
        out.stdout
    );
}

// Reusing a pass the base commit's CI saw

/// The event file of a pull request, so the run reads as one.
fn pull_request(repo: &Repo) -> std::path::PathBuf {
    let path = repo.path(".runs/event.json");
    std::fs::write(
        &path,
        r#"{"pull_request":{"number":7,"title":"feat: x","head":{"sha":"abc","ref":"feat/x"}}}"#,
    )
    .unwrap();
    path
}

/// The base commit's CI: every leg on `main`, combined by the gate into `base/`.
fn base_proof(repo: &Repo) {
    repo.git(&["checkout", "-q", "main"]);
    for id in ["linux", "mac", "mac/ui"] {
        assert_ok(&run_leg(repo, id, &[], &[]));
    }
    let (out, _, _) = gate(repo, &[], &[]);
    assert_ok(&out);
    std::fs::rename(repo.path("out"), repo.path("base")).unwrap();
    std::fs::remove_dir_all(repo.path("legs")).unwrap();
    repo.git(&["checkout", "-q", "feat/x"]);
}

#[test]
fn a_pull_request_reuses_a_pass_its_base_proof_shows_for_the_same_inputs() {
    let repo = branch();
    base_proof(&repo);
    let event = pull_request(&repo);
    let base = repo.path("base");
    let env = [("GITHUB_EVENT_PATH", event.to_str().unwrap())];
    let reuse = ["--reuse", base.to_str().unwrap()];
    // The change touches src/, which ui does not read, so its pass on main still holds.
    let legs = plan(&repo, &reuse, &env);
    assert!(legs.iter().all(|l| l["leg"] != "mac/ui"), "{legs:?}");
    for l in &legs {
        let id = l["leg"].as_str().unwrap();
        let checks: Vec<&str> = l["checks"].as_str().unwrap().split(' ').collect();
        assert_ok(&run_leg(&repo, id, &checks, &env));
    }
    let (out, text, _) = gate(&repo, &reuse, &env);
    assert_ok(&out);
    assert!(text.contains("| ui on mac | reused |"), "{text}");
}

/// `tests` on both platforms and `ui`, each naming the tests in a file of its own.
const NAMED: &str = r#"
[platform.linux]
runs-on = "ubuntu-latest"
default = true

[platform.mac]
runs-on = "macos-latest"

[check.tests]
run = "cat src/list.txt; ! grep -q BROKEN src/list.txt"
stage = "working"
on = ["linux", "mac"]
inputs = ["src/**"]
tests = { count = '(?m)^ok ', passed = '(?m)^ok (.+)$' }

[check.ui]
run = "cat ui/list.txt"
stage = "merge"
on = ["mac"]
job = "ui"
inputs = ["ui/**"]
tests = { count = '(?m)^ok ', passed = '(?m)^ok (.+)$' }
"#;

/// A pull request whose tests become `after`, which loses `adds`, against main's proof as `edit`
/// left it.
fn lost_a_test(after: &str, edit: impl FnOnce(&mut Value)) -> Repo {
    let repo = repo_with(NAMED);
    repo.write("src/list.txt", "ok adds\nok parses\n");
    repo.write("ui/list.txt", "ok draws\n");
    repo.commit("tests");
    repo.branch("feat/x");
    repo.write("src/list.txt", after);
    repo.commit("change");
    base_proof(&repo);
    edit_base(&repo, edit);
    repo
}

/// Its gate over `legs`.
fn gate_after_loss(
    legs: &[&str],
    edit: impl FnOnce(&mut Value),
) -> (common::Output, String, Value) {
    let repo = lost_a_test("ok parses\n", edit);
    let event = pull_request(&repo);
    let env = [("GITHUB_EVENT_PATH", event.to_str().unwrap())];
    for id in legs {
        let out = run_leg(&repo, id, &[], &env);
        assert_ok(&out);
        assert!(!out.stdout.contains("no longer run"), "{}", out.stdout);
    }
    let base = repo.path("base");
    let result = gate(&repo, &["--reuse", base.to_str().unwrap()], &env);
    assert_ok(&result.0);
    result
}

#[test]
fn the_gate_says_which_tests_of_main_no_longer_run_on_each_platform() {
    let (out, text, proof) = gate_after_loss(&["linux", "mac"], |_| {});
    for said in [&out.stdout, &text] {
        for on in ["linux", "mac"] {
            let line = format!("1 test of `tests on {on}` no longer runs");
            assert_eq!(said.matches(&line).count(), 1, "{said}");
        }
        // Its pass was reused, so it ran nothing here and lost nothing.
        assert!(!said.contains("draws"), "{said}");
    }
    assert!(text.contains("**Proven**"), "{text}");
    assert!(proof["checks"][0]["gone"]["lost"][0] == "adds", "{proof}");
}

/// A runner that stopped early names few of its tests.
#[test]
fn the_gate_says_nothing_of_lost_tests_of_a_check_that_failed() {
    let repo = lost_a_test("ok parses\nBROKEN\n", |_| {});
    let event = pull_request(&repo);
    let env = [("GITHUB_EVENT_PATH", event.to_str().unwrap())];
    for id in ["linux", "mac"] {
        assert!(!run_leg(&repo, id, &[], &env).ok);
    }
    let base = repo.path("base");
    let (out, text, proof) = gate(&repo, &["--reuse", base.to_str().unwrap()], &env);
    assert!(!out.ok, "{}", out.stdout);
    assert!(proof["checks"][0]["cases"].is_array(), "{proof}");
    assert!(!text.contains("no longer run"), "{text}");
}

#[test]
fn tests_that_ran_on_another_platform_or_other_inputs_are_not_compared() {
    let mac_only = |proof: &mut Value| {
        for c in proof["checks"].as_array_mut().unwrap() {
            if c["platform"] == "linux" {
                c["cases"] = Value::Array(Vec::new());
            }
        }
    };
    let (_, text, _) = gate_after_loss(&["linux", "mac"], mac_only);
    assert!(text.contains("`tests on mac` no longer runs"), "{text}");
    assert!(!text.contains("`tests on linux` no longer runs"), "{text}");
    let other = |proof: &mut Value| {
        for c in proof["checks"].as_array_mut().unwrap() {
            c["key"] = "of other files".into();
        }
    };
    let (_, text, _) = gate_after_loss(&["linux", "mac", "mac/ui"], other);
    assert!(!text.contains("no longer run"), "{text}");
}

/// The proof may come from a commit before the base. A change that takes a file back to what it
/// was there reads the inputs that proof saw, but not the base's: what it changes must show.
#[test]
fn a_pull_request_that_reverts_its_base_reuses_no_older_pass() {
    let repo = branch();
    base_proof(&repo);
    repo.git(&["checkout", "-q", "main"]);
    repo.write("ui/app.rs", "fn other() {}\n");
    repo.commit("another ui");
    repo.git(&["checkout", "-q", "-b", "feat/revert"]);
    repo.write("ui/app.rs", "fn ui() {}\n");
    repo.commit("the first ui again");
    let event = pull_request(&repo);
    let base = repo.path("base");
    let env = [("GITHUB_EVENT_PATH", event.to_str().unwrap())];
    let reuse = ["--reuse", base.to_str().unwrap()];
    let legs = plan(&repo, &reuse, &env);
    // Nothing touched src/ since the proof, so its passes hold; ui differs from the base.
    let ids: Vec<&str> = legs.iter().filter_map(|l| l["leg"].as_str()).collect();
    assert_eq!(ids, ["mac/ui"], "{legs:?}");
    // The gate judges by the same rule: it never fills in the pass the plan refused.
    let (out, _, _) = gate(&repo, &reuse, &env);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("check `ui` on mac did not run"),
        "{}",
        out.stdout
    );
}

/// The run whose proof the action's step `name` takes, with the folder it puts the proof in,
/// when `gh`, asked with `asked`, lists `runs`, and only those in `KEPT` still have their proof;
/// empty when it takes none.
fn step_taken(repo: &Repo, name: &str, asked: &str, runs: &str, env: &[(&str, &str)]) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let action = std::fs::read_to_string(root.join("action.yml")).unwrap();
    let (_, step) = action.split_once(&format!("- name: {name}\n")).unwrap();
    let (_, run) = step.split_once("run: |\n").unwrap();
    let script = run
        .lines()
        .take_while(|l| l.starts_with("        ") || l.is_empty())
        .fold(String::new(), |script, l| {
            script + l.trim_start_matches("        ") + "\n"
        });
    let bin = repo.path(".runs/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(repo.path(".runs/list"), runs).unwrap();
    let taken = repo.path(".runs/taken");
    std::fs::write(&taken, "").unwrap();
    executable(
        &bin.join("gh"),
        r#"#!/bin/sh
all="$*"
case "$all" in "api "*/jobs*)
  of=${all%%/jobs*}
  cat "$JOBS/${of##*/}" 2>/dev/null; exit ;;
esac
case "$1 $2" in
  "run list" | "api "*)
    case "$*" in *"$ASKED"*) cat "$LIST" ;; *) exit 2 ;; esac ;;
  "run download")
    case " $KEPT " in *" $3 "*) ;; *) exit 1 ;; esac
    for into; do :; done
    if [ -e "$JOBS/$3.json" ]; then mkdir -p "$into"; cp "$JOBS/$3.json" "$into/proof.json"; fi
    printf %s "$3 in ${into#"$RUNNER_TEMP/"}" > "$TAKEN" ;;
esac
"#,
    );
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = std::process::Command::new("bash")
        .args(["-eo", "pipefail", "-c", &script])
        .current_dir(&repo.root)
        .env("PATH", path)
        .env("LIST", repo.path(".runs/list"))
        .env("TAKEN", &taken)
        .env("ASKED", asked)
        .env("GITHUB_REPOSITORY", "owner/repo")
        .env(
            "WORKFLOW_REF",
            "owner/repo/.github/workflows/proof.yml@refs/pull/7/merge",
        )
        .env("RUNNER_TEMP", repo.path(".runs"))
        .env("JOBS", repo.path(".runs/jobs"))
        .env("GITHUB_RUN_ATTEMPT", "1")
        .envs(env.iter().copied())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(taken).unwrap()
}

/// What the action takes for a pull request on `base`, when `gh` lists `runs` (a run's id and its
/// commit, newest first) as the ended proof runs of the base branch's pushes.
fn run_taken(repo: &Repo, base: &str, runs: &[(u32, &str)], kept: &[u32]) -> String {
    let list = runs.iter().fold(String::new(), |list, (id, sha)| {
        list + &format!("{id} {sha}\n")
    });
    let kept: Vec<String> = kept.iter().map(u32::to_string).collect();
    step_taken(
        repo,
        "The base's newest proof",
        // Only a push's proof counts: never a pull request's, nor a scheduled run's.
        "--branch main --event push",
        &list,
        &[
            ("KEPT", &kept.join(" ")),
            ("BASE_SHA", base),
            ("BASE_REF", "main"),
            ("DEFAULT_BRANCH", "main"),
        ],
    )
}

/// A base branch needs a while to prove a commit, so a pull request opened meanwhile takes the
/// newest proof of a commit its base holds, and never one of a commit it does not.
#[test]
fn the_action_takes_the_newest_proof_the_base_holds() {
    let repo = repo_with(CONFIG);
    let head = || repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    let first = head();
    let commit = |name: &str| {
        repo.write("src/lib.rs", &format!("fn {name}() {{}}\n"));
        repo.commit(name);
        head()
    };
    let second = commit("second");
    let base = commit("base");
    let later = commit("later");
    let runs = [
        (4, later.as_str()),
        (3, base.as_str()),
        (2, second.as_str()),
        (1, first.as_str()),
    ];
    assert_eq!(
        run_taken(&repo, &base, &runs, &[1, 2, 3, 4]),
        "3 in fearlezz-base"
    );
    // Apart from the base's own, so a Fearlezz that cannot tell it is older never reads it.
    assert_eq!(
        run_taken(&repo, &base, &runs, &[1, 2, 4]),
        "2 in fearlezz-base/older"
    );
    assert_eq!(run_taken(&repo, &base, &runs, &[4]), "");
    assert_eq!(run_taken(&repo, &base, &[], &[]), "");
}

/// Changes the base's proof in `base/`, as another run could have left it.
fn edit_base(repo: &Repo, edit: impl FnOnce(&mut Value)) {
    let path = repo.path("base/proof.json");
    let mut proof: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    edit(&mut proof);
    std::fs::write(&path, serde_json::to_vec(&proof).unwrap()).unwrap();
}

/// The ids of the legs a pull request plans against the proof in `base/`.
fn planned(repo: &Repo) -> Vec<String> {
    let event = pull_request(repo);
    let base = repo.path("base");
    plan(
        repo,
        &["--reuse", base.to_str().unwrap()],
        &[("GITHUB_EVENT_PATH", event.to_str().unwrap())],
    )
    .iter()
    .map(|l| l["leg"].as_str().unwrap().to_string())
    .collect()
}

fn ui(proof: &mut Value) -> &mut Value {
    proof["checks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|c| c["id"] == "ui")
        .unwrap()
}

#[test]
fn a_failed_or_unstable_result_of_the_base_is_never_reused() {
    let repo = branch();
    base_proof(&repo);
    assert!(!planned(&repo).contains(&"mac/ui".into()));
    edit_base(&repo, |p| ui(p)["unstable"] = true.into());
    assert!(planned(&repo).contains(&"mac/ui".into()));
    edit_base(&repo, |p| {
        ui(p)["unstable"] = false.into();
        ui(p)["outcome"] = "failed".into();
    });
    assert!(planned(&repo).contains(&"mac/ui".into()));
}

/// Main's own proof fails on a picture nobody could read, so no change stands on it.
#[test]
fn a_broken_proof_line_on_the_base_is_never_reused() {
    let listing = |line: &str| {
        let run = format!("echo '{line}' > \\\"$FEARLEZZ_OUT/proof.jsonl\\\"");
        let repo = repo_with(&CONFIG.replace("echo run >> .runs/ui", &run));
        for id in ["linux", "mac", "mac/ui"] {
            run_leg(&repo, id, &[], &[]);
        }
        gate(&repo, &[], &[]);
        std::fs::rename(repo.path("out"), repo.path("base")).unwrap();
        repo.branch("feat/x");
        repo.write("src/lib.rs", "fn b() {}\n");
        repo.commit("change");
        planned(&repo)
    };
    let whole = listing(r#"{\"kind\":\"trace\"}"#);
    assert!(!whole.contains(&"mac/ui".into()), "{whole:?}");
    let broken = listing(r#"{\"kind\":\"still"#);
    assert!(broken.contains(&"mac/ui".into()), "{broken:?}");
}

/// Leaves every pass of `proof` as a Fearlezz did that passed one whose picture could not be
/// read: without the word that its pictures were.
fn by_an_older_fearlezz(proof: &mut Value) {
    for check in proof["checks"].as_array_mut().unwrap() {
        check.as_object_mut().unwrap().remove("proofs_read");
        check.as_object_mut().unwrap().remove("readers");
    }
}

/// `proof` with a look of `ui`, as a run leaves one that could read some of its pictures.
fn shows_ui(proof: &mut Value) {
    proof["looks"] = serde_json::json!([{
        "check": "ui", "base_commit": "abc", "base_result": "passed", "items": [],
    }]);
}

/// Each way the config says that `ui` leaves something an older Fearlezz passed though it could
/// not read it: pictures or texts, findings, a JUnit report or coverage.
fn reporting_configs() -> [(&'static str, String); 7] {
    let ui = "run = \"echo run >> .runs/ui\"\nstage = \"merge\"";
    let as_ = |to: &str| {
        assert!(CONFIG.contains(ui));
        CONFIG.replace(ui, to)
    };
    [
        (
            "a glob",
            as_(
                "run = \"cp ui/app.rs $FEARLEZZ_OUT/ui.txt\"\nstage = \"merge\"\ntexts = \"*.txt\"",
            ),
        ),
        (
            "the look stage",
            as_("run = \"echo run >> .runs/ui\"\nstage = \"look\""),
        ),
        (
            "proof.jsonl in its command",
            as_("run = \"touch $FEARLEZZ_OUT/proof.jsonl\"\nstage = \"merge\""),
        ),
        (
            "findings",
            as_("run = \"echo run >> .runs/ui\"\nstage = \"merge\"\nfindings = \"jsonl\""),
        ),
        (
            "junit",
            as_(
                "run = \"echo '<testsuite><testcase/></testsuite>' > $FEARLEZZ_OUT/junit.xml\"\nstage = \"merge\"\ntests = \"junit\"",
            ),
        ),
        (
            "coverage",
            as_(
                "run = \"echo TN: > $FEARLEZZ_OUT/lcov.info\"\nstage = \"merge\"\ncoverage = \"lcov\"",
            ),
        ),
        (
            "texts and findings",
            as_(
                "run = \"cp ui/app.rs $FEARLEZZ_OUT/ui.txt\"\nstage = \"merge\"\ntexts = \"*.txt\"\nfindings = \"jsonl\"",
            ),
        ),
    ]
}

/// An older Fearlezz passed a check whose picture lines or findings nobody could read, and its
/// proof does not say so: such a pass runs once more, and only of a check that has either.
#[test]
fn a_pass_of_the_base_from_an_older_fearlezz_that_may_hide_an_unread_report_runs_once_more() {
    for (how, config) in reporting_configs() {
        let repo = repo_with(&config);
        repo.branch("feat/x");
        repo.write("src/lib.rs", "fn b() {}\n");
        repo.commit("change");
        base_proof(&repo);
        assert_eq!(planned(&repo), ["linux", "mac"], "{how}");
        edit_base(&repo, by_an_older_fearlezz);
        assert_eq!(planned(&repo), ["linux", "mac", "mac/ui"], "{how}");
    }
    let repo = branch();
    base_proof(&repo);
    edit_base(&repo, shows_ui);
    assert_eq!(planned(&repo), ["linux", "mac"]);
    edit_base(&repo, by_an_older_fearlezz);
    assert_eq!(planned(&repo), ["linux", "mac", "mac/ui"]);
    // One nothing says takes pictures or reports findings stands, whoever proved it.
    edit_base(&repo, |p| p["looks"] = serde_json::json!([]));
    assert_eq!(planned(&repo), ["linux", "mac"]);
}

/// Only the pass of a check whose tool always leaves a report runs once more for not saying it
/// did, whether a pull request, an edit of one or a push would keep it.
#[test]
fn a_pass_that_does_not_say_its_tool_left_a_report_runs_once_more() {
    let silent = |proof: &mut Value| {
        for check in proof["checks"].as_array_mut().unwrap() {
            check.as_object_mut().unwrap().remove("report_left");
        }
    };
    let ui = "run = \"echo run >> .runs/ui\"";
    let eslint = CONFIG.replace(ui, "run = \"echo '[]'\"\nfindings = \"eslint\"");
    let jsonl = CONFIG.replace(ui, &format!("{ui}\nfindings = \"jsonl\""));
    for (config, again) in [(eslint, true), (jsonl, false), (CONFIG.to_string(), false)] {
        let change = || {
            let repo = repo_with(&config);
            repo.branch("feat/x");
            repo.write("src/lib.rs", "fn b() {}\n");
            repo.commit("change");
            repo
        };
        let runs = |planned: Vec<String>| planned.contains(&"mac/ui".into());
        let repo = change();
        base_proof(&repo);
        assert!(!runs(planned(&repo)), "{config}");
        edit_base(&repo, silent);
        assert_eq!(runs(planned(&repo)), again, "{config}");

        let repo = pushed_with(&config);
        assert!(!runs(planned_push(&repo)), "{config}");
        edit_base(&repo, silent);
        assert_eq!(runs(planned_push(&repo)), again, "{config}");

        let repo = change();
        Edit::new(&repo, "feat: x", OWN).proved();
        let edit = Edit::new(&repo, "feat: x, said better", OWN);
        assert!(edit.plan().is_empty(), "{config}: {:?}", edit.plan());
        edit_same(&repo, silent);
        assert_eq!(!edit.plan().is_empty(), again, "{config}");
    }
}

/// A Fearlezz that could read every report still passed a joined command that never ran, when
/// an old finding explained the exit: only a pass that ended so, of a check that joins commands,
/// runs once more.
#[test]
fn a_pass_of_the_base_that_may_hide_a_joined_command_that_never_ran_runs_once_more() {
    let reports = "{ echo 'ui/app.rs:1:1: [warning] old (r)'; exit 1; }";
    let judged_before = |p: &mut Value| {
        ui(p).as_object_mut().unwrap().remove("joined_judged");
    };
    let plan = |run: &str, edit: &dyn Fn(&mut Value)| {
        let findings = format!("run = \"\"\"{run}\"\"\"\nfindings = \"yamllint\"");
        let config = CONFIG.replace("run = \"echo run >> .runs/ui\"", &findings);
        assert_ne!(config, CONFIG);
        let repo = repo_with(&config);
        repo.branch("feat/x");
        repo.write("src/lib.rs", "fn b() {}\n");
        repo.commit("change");
        base_proof(&repo);
        edit_base(&repo, |p| {
            assert_eq!(ui(p)["outcome"], "passed", "{run}");
            edit(p);
        });
        planned(&repo)
    };
    let joined = format!("cd ui && {reports}");
    assert_eq!(plan(&joined, &|_| ()), ["linux", "mac"]);
    assert_eq!(plan(&joined, &judged_before), ["linux", "mac", "mac/ui"]);
    for run in [reports, "cd ui && test -e app.rs"] {
        assert_eq!(plan(run, &judged_before), ["linux", "mac"], "{run}");
    }

    // One before Fearlezz read an `|| exit 1` after them did not say so either.
    let before_exit = |p: &mut Value| {
        ui(p).as_object_mut().unwrap().remove("joined_judged");
        ui(p)["readers"] = 4.into();
    };
    let reports_then = "{ echo 'ui/app.rs:1:1: [warning] old (r)'; false; }";
    let exits = format!("cd ui && {reports_then} || exit 1");
    assert_eq!(plan(&exits, &|_| ()), ["linux", "mac"]);
    assert_eq!(plan(&exits, &before_exit), ["linux", "mac", "mac/ui"]);
    // In a group it did, of the whole group.
    let group = format!("cd ui && {{ test -e app.rs && {reports_then} || exit 1; }}");
    assert_eq!(plan(&group, &|_| ()), ["linux", "mac"]);
    let older = |p: &mut Value| ui(p)["readers"] = 4.into();
    assert_eq!(plan(&group, &older), ["linux", "mac", "mac/ui"]);
    for run in [reports, "cd ui && test -e app.rs || exit 1"] {
        assert_eq!(plan(run, &before_exit), ["linux", "mac"], "{run}");
    }
}

/// An older Fearlezz passed a build script that failed beside an old lint: only a pass of cargo's
/// findings that ended badly runs once more.
#[test]
fn a_pass_of_the_base_that_may_hide_a_failed_build_script_runs_once_more() {
    let old = r#"{"reason":"compiler-message","manifest_path":"Cargo.toml","target":{"kind":["bin"]},"message":{"level":"error","message":"old","code":{"code":"clippy::unwrap_used"},"spans":[{"is_primary":true,"file_name":"ui/app.rs","line_start":1,"line_end":1}],"children":[]}}"#;
    let ended = |built: bool, exit: u8| {
        format!(
            "echo '{old}'; echo '{{\"reason\":\"build-finished\",\"success\":{built}}}'; exit {exit}"
        )
    };
    let warned = ended(true, 0).replace("\"error\"", "\"warning\"");
    let tested = "echo '<testsuite><testcase name=\"a\"/></testsuite>' > $FEARLEZZ_OUT/junit.xml; ";
    let cargo = "findings = \"cargo\"";
    for (run, read, again) in [
        (ended(false, 101), cargo, true),
        (warned, cargo, false),
        (tested.to_owned(), "tests = \"junit\"", false),
        (
            format!("{tested}{}", ended(false, 101)),
            "findings = \"cargo\"\ntests = \"junit\"",
            true,
        ),
    ] {
        let findings = format!("run = '''{run}'''\n{read}");
        let config = CONFIG.replace("run = \"echo run >> .runs/ui\"", &findings);
        assert_ne!(config, CONFIG);
        let repo = repo_with(&config);
        repo.branch("feat/x");
        repo.write("src/lib.rs", "fn b() {}\n");
        repo.commit("change");
        base_proof(&repo);
        assert_eq!(planned(&repo), ["linux", "mac"], "{run}");
        edit_base(&repo, |p| {
            assert_eq!(ui(p)["outcome"], "passed", "{run}");
            assert_eq!(ui(p)["readers"], 6, "{run}");
            ui(p)["readers"] = 3.into();
        });
        assert_eq!(planned(&repo).contains(&"mac/ui".into()), again, "{run}");
    }
}

/// A pass of cargo's findings before an exit needs the reader that finds the joined command, also
/// one that says its cargo build and its joined commands were judged; cargo's alone does not.
#[test]
fn a_pass_of_the_base_of_cargo_before_an_exit_needs_the_newer_reader() {
    let old = r#"{"reason":"compiler-message","manifest_path":"Cargo.toml","target":{"kind":["bin"]},"message":{"level":"error","message":"old","code":{"code":"clippy::unwrap_used"},"spans":[{"is_primary":true,"file_name":"ui/app.rs","line_start":1,"line_end":1}],"children":[]}}"#;
    let cargo = format!(
        "{{ echo '{old}'; echo '{{\"reason\":\"build-finished\",\"success\":false}}'; (exit 101); }}"
    );
    let joined = format!("test -e ui/app.rs && {cargo}");
    let exits = format!("{joined} || exit $?");
    for (run, judged, readers, stands) in [
        (&exits, true, 4, false),
        (&exits, true, 5, true),
        (&joined, true, 4, true),
        (&cargo, false, 4, true),
        (&cargo, false, 3, false),
    ] {
        let findings = format!("run = '''{run}'''\nfindings = \"cargo\"");
        let config = CONFIG.replace("run = \"echo run >> .runs/ui\"", &findings);
        assert_ne!(config, CONFIG);
        let repo = repo_with(&config);
        repo.branch("feat/x");
        repo.write("src/lib.rs", "fn b() {}\n");
        repo.commit("change");
        base_proof(&repo);
        edit_base(&repo, |p| {
            assert_eq!(ui(p)["outcome"], "passed", "{run}");
            assert_eq!(ui(p)["exit_code"], 101, "{run}");
            assert_eq!(ui(p)["joined_judged"] == true, judged, "{run}");
            assert_eq!(ui(p)["readers"], 6, "{run}");
            ui(p)["readers"] = readers.into();
        });
        let again = planned(&repo).contains(&"mac/ui".into());
        assert_eq!(again, !stands, "{run} {readers}");
    }
}

/// An older Fearlezz counted a SARIF result without a file among those on other lines, or dropped it
/// beside a path that is no file: only a pass of SARIF that left any out or has such a path runs once
/// more, whether a pull request, an edit of one or a push would
/// keep it. One that also needs an older reader for something else still does.
#[test]
fn a_pass_that_may_hide_a_sarif_result_without_a_file_runs_once_more() {
    let old = r#"{"file":"ui/app.rs","line":1,"level":"gate","message":"old"}"#;
    let jsonl = format!("run = '''echo '{old}' > $FEARLEZZ_OUT/findings.jsonl'''");
    let sarif =
        |results: &str| format!("run = '''echo '{{\"runs\":[{{\"results\":[{results}]}}]}}''''");
    let result = r#"{"level":"error","message":{"text":"old"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"ui/app.rs"},"region":{"startLine":1}}}]}"#;
    // A base folder that is no file, of a rule the lint table makes a gate: a flag of the check.
    let folder = r#"run = '''echo '{"runs":[{"originalUriBaseIds":{"UI":{"uri":"file://'"$PWD"'/ui/"}},"results":[{"ruleId":"uncovered","level":"error","message":{"text":"x"},"locations":[{"physicalLocation":{"artifactLocation":{"uriBaseId":"UI"}}}]}]}]}''''"#;
    let raised = r#"{ read = "sarif", level = "flag", lints = ["coverage"] }"#;
    // What a tool says itself in another format is no path Fearlezz lost.
    let told = jsonl.replace(
        old,
        r#"{"file":"","line":0,"level":"flag","message":"x","anywhere":true}"#,
    );
    let gone = sarif(&result.replace("ui/app.rs", "ui/gone.rs"));
    let flag = r#"{ read = "sarif", level = "flag" }"#;
    let warned = sarif(r#"{"level":"warning","message":{"text":"x"}}"#);
    let everywhere = r#"{ read = "sarif", on = "everywhere" }"#;
    let (sarif_, jsonl_) = (r#""sarif""#, r#""jsonl""#);
    let tested = "run = \"echo '<testsuite><testcase/></testsuite>' > $FEARLEZZ_OUT/junit.xml; echo '{}'\"\ntests = \"junit\""
        .replace("{}", r#"{\"runs\":[{\"results\":[]}]}"#);
    for (run, read, readers, elsewhere, again) in [
        (sarif(result), sarif_, 5, 1, true),
        (sarif(result), sarif_, 6, 1, false),
        (sarif(""), sarif_, 5, 0, false),
        (sarif(""), sarif_, 0, 0, false),
        (jsonl, jsonl_, 5, 1, false),
        (folder.to_owned(), raised, 5, 0, true),
        (folder.to_owned(), raised, 6, 0, false),
        (gone, flag, 5, 0, true),
        (warned, everywhere, 5, 0, false),
        (told, jsonl_, 5, 0, false),
        // Its test report asks for no less because its findings ask for nothing.
        (tested.clone(), sarif_, 2, 0, true),
        (tested, sarif_, 3, 0, false),
    ] {
        let config = CONFIG.replace(
            "run = \"echo run >> .runs/ui\"",
            &format!("{run}\nfindings = {read}"),
        ) + "\n[lints.coverage]\nuncovered = \"gate\"\n";
        assert!(config.contains(read));
        let change = || {
            let repo = repo_with(&config);
            repo.branch("feat/x");
            repo.write("src/lib.rs", "fn b() {}\n");
            repo.commit("change");
            repo
        };
        let before = |p: &mut Value| {
            assert_eq!(ui(p)["outcome"], "passed", "{run}");
            assert_eq!(ui(p)["readers"], 6, "{run}");
            let left_out = ui(p)["findings_elsewhere"].as_u64().unwrap_or(0);
            assert_eq!(left_out, elsewhere, "{run}");
            ui(p)["readers"] = readers.into();
        };
        let runs = |planned: Vec<String>| planned.contains(&"mac/ui".into());
        let repo = change();
        base_proof(&repo);
        assert!(!runs(planned(&repo)), "{run}");
        edit_base(&repo, before);
        assert_eq!(runs(planned(&repo)), again, "{run} {readers}");

        let repo = pushed_with(&config);
        assert!(!runs(planned_push(&repo)), "{run}");
        edit_base(&repo, before);
        assert_eq!(runs(planned_push(&repo)), again, "{run} {readers}");

        let repo = change();
        Edit::new(&repo, "feat: x", OWN).proved();
        let edit = Edit::new(&repo, "feat: x, said better", OWN);
        assert!(edit.plan().is_empty(), "{run}: {:?}", edit.plan());
        edit_same(&repo, before);
        assert_eq!(!edit.plan().is_empty(), again, "{run} {readers}");
    }
}

/// Of a check that joins commands, counts its tests and whose tool always leaves a findings report,
/// a pass has to say all four were judged: none of them speaks for another.
#[test]
fn a_pass_that_leaves_out_any_one_judgement_runs_once_more() {
    let run = "echo '<testsuite><testcase/></testsuite>' > $FEARLEZZ_OUT/junit.xml && { echo '{\"file\": \"ui/app.rs\", \"line\": 1, \"level\": \"flag\", \"message\": \"old\"}' > $FEARLEZZ_OUT/findings.jsonl; exit 1; }";
    let findings = "{ read = \"jsonl\", silent = false, exits = [1] }";
    let config = CONFIG.replace(
        "run = \"echo run >> .runs/ui\"",
        &format!("run = \"\"\"{run}\"\"\"\nfindings = {findings}\ntests = \"junit\""),
    );
    assert_ne!(config, CONFIG);
    for unsaid in [
        None,
        Some("joined_judged"),
        Some("readers"),
        Some("proofs_read"),
        Some("report_left"),
    ] {
        let repo = repo_with(&config);
        repo.branch("feat/x");
        repo.write("src/lib.rs", "fn b() {}\n");
        repo.commit("change");
        base_proof(&repo);
        edit_base(&repo, |p| {
            assert_eq!(ui(p)["outcome"], "passed");
            if let Some(unsaid) = unsaid {
                let said = ui(p).as_object_mut().unwrap().remove(unsaid);
                assert!(said.is_some(), "{unsaid}");
            }
        });
        let again = planned(&repo).contains(&"mac/ui".into());
        assert_eq!(again, unsaid.is_some(), "{unsaid:?}");
    }
}

/// A Fearlezz that already failed unread findings and pictures did not yet fail a JUnit or
/// coverage report cut short, so only passes that stand on one of those run once more.
#[test]
fn a_pass_that_does_not_say_its_test_reports_were_whole_runs_once_more() {
    for (how, config) in reporting_configs() {
        let repo = repo_with(&config);
        repo.branch("feat/x");
        repo.write("src/lib.rs", "fn b() {}\n");
        repo.commit("change");
        base_proof(&repo);
        // One after it did, but let a test case a test printed in a JUnit report end that test.
        edit_base(&repo, |p| {
            for check in p["checks"].as_array_mut().unwrap() {
                check["readers"] = 1.into();
            }
        });
        let again = planned(&repo).contains(&"mac/ui".into());
        assert_eq!(again, how == "junit", "{how}");
        edit_base(&repo, |p| {
            for check in p["checks"].as_array_mut().unwrap() {
                check.as_object_mut().unwrap().remove("readers");
            }
        });
        let again = planned(&repo).contains(&"mac/ui".into());
        assert_eq!(again, ["junit", "coverage"].contains(&how), "{how}");
    }
}

/// A pass that stands in for a run says no more than the run it stands in for.
#[test]
fn a_pass_kept_from_an_older_fearlezz_never_says_its_pictures_were_read() {
    let repo = branch();
    base_proof(&repo);
    edit_base(&repo, by_an_older_fearlezz);
    let event = pull_request(&repo);
    let env = [("GITHUB_EVENT_PATH", event.to_str().unwrap())];
    for id in ["linux", "mac"] {
        assert_ok(&run_leg(&repo, id, &[], &env));
    }
    let base = repo.path("base");
    let (out, _, mut proof) = gate(&repo, &["--reuse", base.to_str().unwrap()], &env);
    assert_ok(&out);
    assert!(ui(&mut proof)["reused"].is_string());
    assert!(ui(&mut proof)["proofs_read"].is_null());
    assert!(proof["checks"][0]["proofs_read"].is_u64(), "{proof}");
}

/// Its pictures say nothing of its tests, which are still compared with this change's.
#[test]
fn a_picture_pass_from_an_older_fearlezz_still_says_which_tests_are_lost() {
    let (_, text, _) = gate_after_loss(&["linux", "mac", "mac/ui"], |p| {
        shows_ui(p);
        p["looks"][0]["check"] = "tests".into();
        by_an_older_fearlezz(p);
    });
    assert!(text.contains("`tests on mac` no longer runs"), "{text}");
}

#[test]
fn a_push_keeps_no_pass_from_an_older_fearlezz_that_may_hide_an_unread_report() {
    for (how, config) in reporting_configs() {
        // One that names its texts is never kept, whoever proved it.
        if how.contains("texts") || how == "a glob" {
            continue;
        }
        let repo = pushed_with(&config);
        assert_eq!(planned_push(&repo), ["linux"], "{how}");
        edit_base(&repo, by_an_older_fearlezz);
        assert_eq!(planned_push(&repo), ["linux", "mac/ui"], "{how}");
    }
    assert!(keeps_ui(by_an_older_fearlezz));
}

#[test]
fn an_edit_keeps_no_pass_from_an_older_fearlezz_that_may_hide_an_unread_report() {
    for (how, config) in reporting_configs() {
        let repo = repo_with(&config);
        repo.branch("feat/x");
        repo.write("src/lib.rs", "fn b() {}\n");
        repo.commit("change");
        Edit::new(&repo, "feat: x", OWN).proved();
        let edit = Edit::new(&repo, "feat: x, said better", OWN);
        assert!(edit.plan().is_empty(), "{how}: {:?}", edit.plan());
        edit_same(&repo, by_an_older_fearlezz);
        assert_eq!(edit.plan(), ["mac/ui: ui"], "{how}");
        edit.legs();
        let (out, _, mut proof) = edit.gate();
        assert_ok(&out);
        assert!(ui(&mut proof)["proofs_read"].is_u64(), "{how}");
    }
}

/// What `bundle`, the gate's, holds of `ui`, as the run `id` of the leg `mac/ui` the proof host
/// keeps, where a review finds pictures: each keyed by what its file holds. `nth` counts the
/// workflow runs.
fn on_the_host(id: &str, nth: u64, bundle: &std::path::Path) -> (Run, Option<Proof>) {
    let proof = std::fs::read(bundle.join("proof.json")).unwrap();
    let mut proof: Proof = serde_json::from_slice(&proof).unwrap();
    proof.checks.retain(|c| c.id == "ui");
    let content = |path: &str| std::fs::read_to_string(bundle.join(path)).ok();
    let checks = proof.checks.iter().map(|entry| {
        let look = proof.looks.iter().find(|l| l.check == entry.id);
        let items = look.iter().flat_map(|l| &l.items);
        RunCheck {
            id: entry.id.clone(),
            started: Some(1.0),
            entry: Some(entry.clone()),
            look: look.cloned(),
            keys: items
                .filter_map(|i| Some((i.name.clone(), review::key(i, content)?)))
                .collect(),
            since: review::Since::new(),
        }
    });
    let run = Run {
        id: id.into(),
        head: proof.head.clone(),
        base: proof.base.clone(),
        source: Source::Ci {
            job: "leg mac/ui".into(),
            run_url: None,
            run_id: nth,
            run_attempt: 1,
            runner_name: "runner".into(),
            leg: Some("mac/ui".into()),
            planned: Vec::new(),
            workflow: None,
            gate: false,
            turn: None,
        },
        state: RunState::Done,
        opened: 1.0,
        checks: checks.collect(),
        unshown: Vec::new(),
    };
    (run, Some(proof))
}

/// A check with pictures or texts and findings runs once more over an older Fearlezz's pass, on
/// the same inputs: what a person said of a picture holds, also when it is recorded a little
/// differently, by the rule that holds for every check.
#[test]
fn a_looks_right_holds_when_a_check_with_findings_runs_once_more() {
    let ui = "run = \"echo run >> .runs/ui\"\nstage = \"merge\"";
    assert!(CONFIG.contains(ui));
    let repo = repo_with(&CONFIG.replace(
        ui,
        "run = \"(cat ui/app.rs; od -An -N8 -tx1 /dev/urandom) > $FEARLEZZ_OUT/ui.txt\"\nstage = \"merge\"\ntexts = \"*.txt\"\nfindings = \"jsonl\"",
    ));
    repo.branch("feat/x");
    repo.write("ui/app.rs", "fn drawn() {}\n");
    repo.commit("change");
    Edit::new(&repo, "feat: x", OWN).proved();
    edit_same(&repo, by_an_older_fearlezz);
    let before = on_the_host("before", 1, &repo.path("base/same"));
    let head = before.0.head.clone();
    let shown = |run: &Run| {
        let ui = run.checks.iter().find(|c| c.id == "ui").unwrap();
        ui.keys
            .first_key_value()
            .map(|(n, k)| (n.clone(), k.clone()))
    };
    let (picture, key) = shown(&before.0).unwrap();
    let said = [Verdict {
        check: "ui".into(),
        picture,
        key: key.clone(),
        by: "writer".into(),
        at: 5.0,
        run: "before".into(),
        head: head.clone(),
    }];

    let edit = Edit::new(&repo, "feat: x, said better", OWN);
    assert_eq!(edit.plan(), ["mac/ui: ui"]);
    edit.legs();
    assert_ok(&edit.gate().0);
    let now = on_the_host("now", 2, &repo.path("out"));
    assert_ne!(shown(&now.0).unwrap().1, key, "it did not run again");

    let judged = |runs: &[(Run, Option<Proof>)]| {
        review::review(
            &head,
            runs,
            &review::Actions::default(),
            &said,
            &[],
            &[],
            None,
        )
    };
    let held = judged(&[now.clone(), before.clone()]);
    assert_eq!(held.state, review::State::Approved, "{held:?}");
    assert_eq!(held.pictures.len(), 1, "{held:?}");
    assert!(held.pictures[0].unstable, "{held:?}");

    // On other inputs the same picture waits for a look, as before.
    let (mut run, proof) = now;
    let ui = run.checks.iter_mut().find(|c| c.id == "ui").unwrap();
    ui.entry.as_mut().unwrap().key = Some("of other files".into());
    let waits = judged(&[(run, proof), before]);
    assert_eq!(waits.state, review::State::Waits, "{waits:?}");
}

/// A pull request that leaves what a check reads alone shows no look of it, though main's does.
#[test]
fn an_edit_learns_from_the_base_that_a_check_takes_pictures() {
    let repo = branch();
    base_proof(&repo);
    Edit::new(&repo, "feat: x", OWN).proved();
    edit_base(&repo, |p| {
        by_an_older_fearlezz(p);
        shows_ui(p);
    });
    edit_same(&repo, by_an_older_fearlezz);
    let edit = Edit::new(&repo, "feat: x, said better", OWN);
    assert_eq!(edit.plan(), ["mac/ui: ui"]);
    edit_base(&repo, |p| p["looks"] = serde_json::json!([]));
    assert!(edit.plan().is_empty(), "{:?}", edit.plan());
}

#[test]
fn a_proof_of_an_older_commit_is_read_from_its_own_folder() {
    let repo = branch();
    base_proof(&repo);
    std::fs::create_dir_all(repo.path("base/older")).unwrap();
    std::fs::rename(
        repo.path("base/proof.json"),
        repo.path("base/older/proof.json"),
    )
    .unwrap();
    assert!(!planned(&repo).contains(&"mac/ui".into()));
}

#[test]
fn a_proof_that_cannot_be_read_reuses_nothing() {
    let repo = branch();
    base_proof(&repo);
    std::fs::write(repo.path("base/proof.json"), "{\"schema\": 1, ").unwrap();
    assert!(planned(&repo).contains(&"mac/ui".into()));
}

/// The gate reads the proof the plan kept, not whatever is newest by then.
#[test]
fn the_action_hands_the_plans_proof_to_the_gate() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let action = std::fs::read_to_string(root.join("action.yml")).unwrap();
    let step = |name: &str| {
        let (_, rest) = action.split_once(&format!("- name: {name}\n")).unwrap();
        rest.split("\n    - ").next().unwrap().to_string()
    };
    let found = step("The base's newest proof");
    assert!(found.contains("if: inputs.plan == 'true' &&"), "{found}");
    let kept = step("Keep the base's proof for the gate");
    assert!(kept.contains("name: fearlezz-base\n"), "{kept}");
    // Always there, so a plan run again without a proof leaves none of an earlier one.
    assert!(kept.contains("/fearlezz-base/looked\n"), "{kept}");
    let used = step("The base's proof the plan used");
    assert!(used.contains("if: inputs.gate == 'true'\n"), "{used}");
    assert!(used.contains("pattern: fearlezz-base\n"), "{used}");
}

#[test]
fn a_proof_of_a_pull_request_is_never_reused() {
    let repo = branch();
    base_proof(&repo);
    edit_base(&repo, |p| {
        p["pull"] = serde_json::json!({ "number": 3, "title": "feat: y" });
    });
    assert!(planned(&repo).contains(&"mac/ui".into()));
}

/// The base's push never ran a scheduled check, so a change that takes it off its schedule
/// runs it.
#[test]
fn a_scheduled_check_of_the_base_is_never_reused() {
    let scheduled = CONFIG.replace("job = \"ui\"", "job = \"ui\"\nschedule = true");
    let repo = repo_with(&scheduled);
    for id in ["linux", "mac"] {
        assert_ok(&run_leg(&repo, id, &[], &[]));
    }
    assert_ok(&gate(&repo, &[], &[]).0);
    std::fs::rename(repo.path("out"), repo.path("base")).unwrap();
    repo.branch("feat/x");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write("fearlezz.toml", &config.replace("schedule = true\n", ""));
    repo.commit("prove ui on every change");
    assert_eq!(planned(&repo), ["mac/ui"]);
}

#[test]
fn a_push_reuses_nothing_unless_its_platform_says_so() {
    let repo = branch();
    base_proof(&repo);
    looked(&repo, "0h");
    repo.git(&["checkout", "-q", "main"]);
    assert_eq!(planned_push(&repo), ["linux", "mac", "mac/ui"]);
}

// A push to the default branch keeps its own passes on a platform that says so

/// A repository whose `mac` platform keeps passes on a push to main, main's newest proof in
/// `base/`, and a push after it that no check reads.
fn pushed() -> Repo {
    pushed_with(CONFIG)
}

fn pushed_with(config: &str) -> Repo {
    let repo = repo_with(&config.replace(
        "runs-on = \"macos-latest\"",
        "runs-on = \"macos-latest\"\nreuse-on-push = true",
    ));
    let push = Push::new(&repo);
    for id in ["linux", "mac", "mac/ui"] {
        assert_ok(&run_leg(&repo, id, &[], &push.env("push")));
    }
    push.gate_kept();
    repo.write("notes.txt", "read by no check\n");
    repo.commit("notes");
    looked(&repo, "0h");
    repo
}

/// Writes when the plan looked for the proof, `ago` before now.
fn looked(repo: &Repo, ago: &str) {
    std::fs::write(repo.path("base/looked"), before_now(ago)).unwrap();
}

/// The moment `ago` before now, such as `23h` or `-1h` for one still to come.
fn before_now(ago: &str) -> String {
    let ago: jiff::SignedDuration = ago.parse().unwrap();
    (jiff::Timestamp::now() - ago).to_string()
}

/// A run on main.
struct Push<'a> {
    repo: &'a Repo,
    event: String,
    base: String,
}

impl<'a> Push<'a> {
    fn new(repo: &'a Repo) -> Push<'a> {
        let path = repo.path(".runs/push.json");
        std::fs::write(&path, r#"{"repository":{"default_branch":"main"}}"#).unwrap();
        Push {
            repo,
            event: path.to_str().unwrap().into(),
            base: repo.path("base").to_str().unwrap().into(),
        }
    }

    fn env<'b>(&'b self, event: &'b str) -> [(&'b str, &'b str); 4] {
        [
            ("GITHUB_EVENT_NAME", event),
            ("GITHUB_EVENT_PATH", &self.event),
            ("GITHUB_REF", "refs/heads/main"),
            ("GITHUB_REPOSITORY", OWN),
        ]
    }

    fn planned_by(&self, event: &str) -> Vec<String> {
        plan(self.repo, &["--reuse", &self.base], &self.env(event))
            .iter()
            .map(|l| l["leg"].as_str().unwrap().to_string())
            .collect()
    }

    fn gate(&self) -> (common::Output, String, Value) {
        gate(self.repo, &["--reuse", &self.base], &self.env("push"))
    }

    /// Proves the push with the legs that ran, and leaves the gate's bundle in `base/`, as the
    /// action hands it to the next one.
    fn gate_kept(&self) -> (String, Value) {
        let (out, text, proof) = self.gate();
        assert_ok(&out);
        let base = self.repo.path("base");
        if base.exists() {
            std::fs::remove_dir_all(&base).unwrap();
        }
        std::fs::rename(self.repo.path("out"), base).unwrap();
        std::fs::remove_dir_all(self.repo.path("legs")).unwrap();
        (text, proof)
    }
}

/// The legs a push to main plans against `base/`.
fn planned_push(repo: &Repo) -> Vec<String> {
    Push::new(repo).planned_by("push")
}

/// Whether a push keeps the pass of `ui` on the mac once `edit` changed main's proof.
fn keeps_ui(edit: impl FnOnce(&mut Value)) -> bool {
    let repo = pushed();
    edit_base(&repo, edit);
    let legs = planned_push(&repo);
    assert!(legs.contains(&"linux".into()), "{legs:?}");
    !legs.contains(&"mac/ui".into())
}

#[test]
fn a_push_keeps_its_own_pass_on_a_platform_that_says_so() {
    let repo = pushed();
    let push = Push::new(&repo);
    // Linux never keeps one.
    assert_eq!(planned_push(&repo), ["linux"]);
    assert_ok(&run_leg(&repo, "linux", &[], &push.env("push")));
    let first = push.repo.path("base/proof.json");
    let mut first: Value = serde_json::from_slice(&std::fs::read(first).unwrap()).unwrap();
    let at = ui(&mut first)["on_main"]["at"].clone();
    let (text, mut proof) = push.gate_kept();
    assert!(text.contains("| ui on mac | reused |"), "{text}");
    let said = format!(
        "ui on mac did not run again: it passed on the same inputs at {}",
        at.as_str().unwrap()
    );
    assert!(text.contains(&said), "{text}");
    // A pass kept twice is as old as its run, not as the proof it was kept in.
    assert_eq!(ui(&mut proof)["on_main"]["at"], at);
    looked(&repo, "0h");
    assert_eq!(planned_push(&repo), ["linux"]);
}

#[test]
fn a_push_runs_what_reads_a_changed_file() {
    let repo = pushed();
    repo.write("ui/app.rs", "fn other() {}\n");
    repo.commit("another ui");
    assert_eq!(planned_push(&repo), ["linux", "mac/ui"]);
}

#[test]
fn a_push_runs_each_platform_at_least_once_a_day() {
    let ran = |ago: &str| {
        let at = before_now(ago);
        keeps_ui(|p| ui(p)["on_main"]["at"] = at.into())
    };
    assert!(ran("23h"));
    assert!(!ran("24h"));
    assert!(!ran("-1h"), "a run still to come");
}

/// The gate counts from the plan's moment: a pass that turned a day old while the legs ran would
/// otherwise be missing from the proof, though no leg was to run it.
#[test]
fn the_gate_keeps_what_the_plan_kept() {
    let repo = pushed();
    looked(&repo, "3h");
    edit_base(&repo, |p| {
        for check in p["checks"].as_array_mut().unwrap() {
            if check["platform"] == "mac" {
                check["on_main"]["at"] = before_now("26h").into();
            }
        }
    });
    let push = Push::new(&repo);
    assert_ok(&run_leg(&repo, "linux", &[], &push.env("push")));
    assert_ok(&push.gate().0);
}

#[test]
fn a_push_never_keeps_a_failed_or_unstable_result() {
    assert!(keeps_ui(|_| {}));
    assert!(!keeps_ui(|p| ui(p)["outcome"] = "failed".into()));
    assert!(!keeps_ui(|p| ui(p)["outcome"] = "not_run".into()));
    assert!(!keeps_ui(|p| ui(p)["unstable"] = true.into()));
}

#[test]
fn a_push_keeps_nothing_it_is_not_sure_of() {
    assert!(!keeps_ui(|p| ui(p)["on_main"] = Value::Null));
    assert!(!keeps_ui(|p| ui(p)["on_main"]["at"] = "yesterday".into()));
    assert!(!keeps_ui(|p| ui(p)["key"] = Value::Null));
    assert!(!keeps_ui(|p| p["repository"] = Value::Null));
    assert!(!keeps_ui(|p| p["repository"] = "else/repo".into()));
    assert!(!keeps_ui(|p| p["leg"] = "mac/ui".into()));
    let all = ["linux", "mac", "mac/ui"];
    // Neither the run nor the proof names its repository.
    let repo = pushed();
    edit_base(&repo, |p| p["repository"] = Value::Null);
    let push = Push::new(&repo);
    let nameless = &push.env("push")[..3];
    assert_eq!(plan(&repo, &["--reuse", &push.base], nameless).len(), 3);
    let repo = pushed();
    std::fs::write(repo.path("base/looked"), "Tue Dec 22").unwrap();
    assert_eq!(planned_push(&repo), all);
    std::fs::remove_file(repo.path("base/looked")).unwrap();
    assert_eq!(planned_push(&repo), all);
    looked(&repo, "0h");
    std::fs::write(repo.path("base/proof.json"), "{\"schema\": 1, ").unwrap();
    assert_eq!(planned_push(&repo), all);
    std::fs::remove_file(repo.path("base/proof.json")).unwrap();
    assert_eq!(planned_push(&repo), all);
}

#[test]
fn a_push_keeps_no_pass_of_another_machine() {
    let repo = pushed();
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    for (from, to) in [("macos-latest", "macos-15"), ("\"16\"", "\"17\"")] {
        repo.write("fearlezz.toml", &config.replace(from, to));
        assert_eq!(planned_push(&repo), ["linux", "mac", "mac/ui"], "{to}");
    }
}

/// Main's page shows the pictures of its newest run, so a check that takes some runs.
#[test]
fn a_push_runs_a_check_that_shows_pictures() {
    assert!(!keeps_ui(|p| {
        p["looks"] = serde_json::json!([{
            "check": "ui", "base_commit": "abc", "base_result": "passed", "items": [],
        }]);
    }));
}

/// Only what a push to main ran says so in the proof, so nothing else can pass for it.
#[test]
fn a_push_keeps_only_what_a_push_ran() {
    assert!(!keeps_ui(|p| {
        p["pull"] = serde_json::json!({ "number": 3, "title": "feat: y" });
    }));
    let repo = pushed();
    let push = Push::new(&repo);
    for event in ["schedule", "workflow_dispatch"] {
        assert_eq!(
            push.planned_by(event),
            ["linux", "mac", "mac/ui"],
            "{event}"
        );
        std::fs::remove_dir_all(repo.path("base")).unwrap();
        for id in ["linux", "mac", "mac/ui"] {
            assert_ok(&run_leg(&repo, id, &[], &push.env(event)));
        }
        push.gate_kept();
        looked(&repo, "0h");
        assert_eq!(planned_push(&repo), ["linux", "mac", "mac/ui"], "{event}");
    }
}

#[test]
fn a_push_to_another_branch_keeps_nothing() {
    let repo = pushed();
    let push = Push::new(&repo);
    let mut env = push.env("push");
    env[2].1 = "refs/heads/next";
    assert_eq!(plan(&repo, &["--reuse", &push.base], &env).len(), 3);
}

/// The run a push to main takes its proof from. Each run is its id, how it ended and its jobs
/// over all attempts (attempt, runner, how it ended, name); the newest comes first, and those in `kept` still have a proof.
fn push_taken(attempt: &str, runs: &[(u32, &str, &str)], kept: &str) -> String {
    let repo = repo_with(CONFIG);
    let head = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    std::fs::create_dir_all(repo.path(".runs/jobs")).unwrap();
    let mut list = String::new();
    for (id, ended, jobs) in runs {
        list.extend([&id.to_string(), " ", &head, " ", ended, "\n"]);
        if *jobs != UNSAID {
            std::fs::write(repo.path(&format!(".runs/jobs/{id}")), jobs).unwrap();
        }
        // The proof of each run keeps the pass of run 1, which really ran it.
        let proof = r#"{"checks":[{"id":"tests"},{"on_main":{},"reused":"https://github.com/o/r/actions/runs/1"}]}"#;
        std::fs::write(repo.path(&format!(".runs/jobs/{id}.json")), proof).unwrap();
    }
    let kept_proof = repo.path(".runs/fearlezz-base/proof.json");
    let taken = step_taken(
        &repo,
        "The base's newest proof",
        "--branch main --event push",
        &list,
        &[
            ("KEPT", kept),
            ("BASE_SHA", &head),
            ("BASE_REF", "main"),
            ("DEFAULT_BRANCH", "main"),
            ("PUSH", "true"),
            ("GITHUB_RUN_ATTEMPT", attempt),
        ],
    );
    if kept_proof.exists() {
        taken
    } else {
        String::new()
    }
}

/// The jobs of a run GitHub gives no answer about.
const UNSAID: &str = "unsaid";

/// A newer push cancels the proof of the one before, which then leaves no proof, though its Mac
/// may have failed; an older pass must not hide that.
#[test]
fn a_failed_leg_of_main_is_never_passed_over() {
    let taken =
        |ended: &str, jobs: &str| push_taken("1", &[(2, ended, jobs), (1, "success", GREEN)], "1");
    let cancelled = "1 5 success plan\n1 6 cancelled leg linux\n1 7 success leg mac\n";
    assert_eq!(taken("cancelled", cancelled), "1 in fearlezz-base");
    let failed = "1 5 success plan\n1 6 cancelled leg linux\n1 7 failure leg mac\n";
    assert_eq!(taken("cancelled", failed), "");
    // Called through the reusable workflow.
    let called = "1 5 success proof / plan\n1 7 failure proof / leg mac\n";
    assert_eq!(taken("cancelled", called), "");
    // Cancelled before anything ran.
    assert_eq!(taken("cancelled", ""), "1 in fearlezz-base");
    // GitHub does not say, or its proof should be there and is not.
    assert_eq!(taken("cancelled", UNSAID), "");
    assert_eq!(taken("success", GREEN), "");
}

const GREEN: &str =
    "1 5 success plan\n1 6 success leg linux\n1 7 success leg mac\n1 8 success proof\n";

#[test]
fn a_pass_on_a_rerun_of_main_is_not_kept() {
    let taken = |jobs: &str| push_taken("1", &[(1, "success", jobs)], "1");
    assert_eq!(taken(GREEN), "1 in fearlezz-base");
    let rerun = "1 7 failure leg mac\n1 8 failure proof\n2 9 success leg mac\n2 10 success proof\n";
    assert_eq!(taken(rerun), "");
    // One that only waited for a machine failed nothing, though its gate did.
    let waited =
        "1 0 cancelled leg mac\n1 8 failure proof\n2 9 success leg mac\n2 10 success proof\n";
    assert_eq!(taken(waited), "1 in fearlezz-base");
    // A rerun someone stopped halfway: what it had seen by then is not known.
    let stopped = "1 7 success leg mac\n1 8 success proof\n2 9 cancelled leg mac\n";
    assert_eq!(taken(stopped), "");
    // Jobs named another way cannot be told.
    assert_eq!(taken("1 7 success mac\n1 8 success gate\n"), "");
    assert_eq!(push_taken("2", &[(1, "success", GREEN)], "1"), "");
}

/// A pass that was kept before is as sure as the run that really proved it.
#[test]
fn a_kept_pass_goes_when_its_own_run_failed_later() {
    let taken =
        |first: &str| push_taken("1", &[(2, "success", GREEN), (1, "success", first)], "1 2");
    assert_eq!(taken(GREEN), "2 in fearlezz-base");
    let failed_later = "1 7 success leg mac\n1 8 success proof\n2 9 failure leg mac\n";
    assert_eq!(taken(failed_later), "");
}

/// The action looks for main's own proof on a push to it, and says when it looked in the form
/// Fearlezz reads.
#[test]
fn the_action_takes_the_newest_proof_of_main_for_a_push_to_it() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let action = std::fs::read_to_string(root.join("action.yml")).unwrap();
    let (_, step) = action
        .split_once("- name: The base's newest proof\n")
        .unwrap();
    let step = step.split("\n    - ").next().unwrap();
    for part in [
        "github.event_name == 'push' && github.ref == format('refs/heads/{0}', github.event.repository.default_branch)",
        "BASE_SHA: ${{ github.event.pull_request.base.sha || github.sha }}",
        "BASE_REF: ${{ github.event.pull_request.base.ref || github.ref_name }}",
    ] {
        assert!(step.contains(part), "{part} in {step}");
    }
    let repo = repo_with(CONFIG);
    let head = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    run_taken(&repo, &head, &[], &[]);
    let looked = std::fs::read_to_string(repo.path(".runs/fearlezz-base/looked")).unwrap();
    looked.trim().parse::<jiff::Timestamp>().unwrap();
}

#[test]
fn a_plan_without_a_base_proof_prints_only_its_json() {
    let repo = branch();
    let event = pull_request(&repo);
    let missing = repo.path("base");
    // `plan` parses the whole of stdout as JSON.
    let legs = plan(
        &repo,
        &["--reuse", missing.to_str().unwrap()],
        &[("GITHUB_EVENT_PATH", event.to_str().unwrap())],
    );
    assert_eq!(legs.len(), 3, "{legs:?}");
}

// An edited pull request keeps what the same commit already proved

/// The event file of pull request 7 titled `title`, its branch in `from`.
fn edited(repo: &Repo, title: &str, from: &str) -> String {
    let path = repo.path(".runs/edited.json");
    let event = serde_json::json!({
        "action": "edited",
        "pull_request": {
            "number": 7,
            "title": title,
            "head": { "sha": "abc", "ref": "feat/x", "repo": { "full_name": from } },
        },
    });
    std::fs::write(&path, event.to_string()).unwrap();
    path.to_str().unwrap().to_string()
}

const OWN: &str = "owner/repo";

/// The plan and the gate of pull request 7 titled `title`, its branch in `from`, given what
/// `base/` holds.
struct Edit<'a> {
    repo: &'a Repo,
    event: String,
    base: String,
}

impl<'a> Edit<'a> {
    fn new(repo: &'a Repo, title: &str, from: &str) -> Edit<'a> {
        std::fs::create_dir_all(repo.path("base")).unwrap();
        Edit {
            repo,
            event: edited(repo, title, from),
            base: repo.path("base").to_str().unwrap().to_string(),
        }
    }

    fn env(&self) -> [(&str, &str); 2] {
        [
            ("GITHUB_EVENT_PATH", &self.event),
            ("GITHUB_REPOSITORY", OWN),
        ]
    }

    /// Each leg of the plan with its checks, such as `linux: fmt tests`.
    fn plan(&self) -> Vec<String> {
        plan(self.repo, &["--reuse", &self.base], &self.env())
            .iter()
            .map(|l| {
                format!(
                    "{}: {}",
                    l["leg"].as_str().unwrap(),
                    l["checks"].as_str().unwrap()
                )
            })
            .collect()
    }

    /// Runs what it plans.
    fn legs(&self) {
        for planned in self.plan() {
            let (id, checks) = planned.split_once(": ").unwrap();
            let checks: Vec<&str> = checks.split(' ').collect();
            run_leg(self.repo, id, &checks, &self.env());
        }
    }

    fn gate(&self) -> (common::Output, String, Value) {
        gate(self.repo, &["--reuse", &self.base], &self.env())
    }

    /// Proves the pull request in full and leaves the gate's bundle where the action puts the
    /// proof an earlier run of the same pull request kept.
    fn proved(&self) {
        self.legs();
        self.gate();
        std::fs::remove_dir_all(self.repo.path("legs")).unwrap();
        std::fs::rename(self.repo.path("out"), self.repo.path("base/same")).unwrap();
    }
}

/// Changes the earlier proof in `base/same`, as another run could have left it.
fn edit_same(repo: &Repo, edit: impl FnOnce(&mut Value)) {
    let path = repo.path("base/same/proof.json");
    let mut proof: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    edit(&mut proof);
    std::fs::write(&path, serde_json::to_vec(&proof).unwrap()).unwrap();
}

#[test]
fn an_edit_runs_nothing_the_same_commit_already_proved() {
    let repo = branch();
    Edit::new(&repo, "feat: x", OWN).proved();
    let ran = runs(&repo.path(".runs/tests"));
    let edit = Edit::new(&repo, "feat: x, said better", OWN);
    assert!(edit.plan().is_empty(), "{:?}", edit.plan());
    let (out, text, proof) = edit.gate();
    assert_ok(&out);
    assert!(text.contains("**Proven**"), "{text}");
    assert_eq!(proof["checks"].as_array().unwrap().len(), 4, "{proof}");
    assert_eq!(runs(&repo.path(".runs/tests")), ran);
    // Said, since no leg of this run shows it.
    assert!(
        out.stdout
            .contains("4 checks kept from an earlier run of this same commit"),
        "{}",
        out.stdout
    );
    assert!(
        text.contains("4 checks kept from an earlier run of this same commit (fmt on linux, tests on linux, tests on mac, ui on mac)"),
        "{text}"
    );
}

/// The passes an edit keeps are this change's own, so what they lost is still lost.
#[test]
fn an_edit_still_says_which_tests_no_longer_run() {
    let repo = lost_a_test("ok parses\n", |_| {});
    Edit::new(&repo, "feat: x", OWN).proved();
    let edit = Edit::new(&repo, "feat: x, said better", OWN);
    assert!(edit.plan().is_empty(), "{:?}", edit.plan());
    let (out, text, _) = edit.gate();
    assert_ok(&out);
    for on in ["linux", "mac"] {
        let line = format!("1 test of `tests on {on}` no longer runs");
        assert_eq!(text.matches(&line).count(), 1, "{text}");
    }
}

#[test]
fn only_a_pull_request_of_this_repository_keeps_its_earlier_proof() {
    let repo = branch();
    Edit::new(&repo, "feat: x", OWN).proved();
    let fork = Edit::new(&repo, "feat: x", "someone/repo");
    assert_eq!(fork.plan().len(), 3, "{:?}", fork.plan());
    let (out, ..) = fork.gate();
    assert!(!out.ok, "{}", out.stdout);
}

#[test]
fn a_proof_of_another_commit_or_pull_request_is_not_kept() {
    let repo = branch();
    Edit::new(&repo, "feat: x", OWN).proved();
    let edit = Edit::new(&repo, "feat: x", OWN);
    edit_same(&repo, |p| p["pull"]["number"] = 8.into());
    assert_eq!(edit.plan().len(), 3, "{:?}", edit.plan());
    edit_same(&repo, |p| p["pull"]["number"] = 7.into());
    for (field, other) in [("head", "def"), ("repository", "someone/repo")] {
        let mut was = Value::Null;
        edit_same(&repo, |p| {
            was = std::mem::replace(&mut p[field], other.into());
        });
        assert_eq!(edit.plan().len(), 3, "{field}: {:?}", edit.plan());
        edit_same(&repo, |p| p[field] = was);
    }
    assert!(edit.plan().is_empty(), "{:?}", edit.plan());
    // Another merge of the same head: the base branch moved.
    repo.write("docs/readme.md", "other docs\n");
    repo.commit("the base moved");
    assert_eq!(edit.plan().len(), 3, "{:?}", edit.plan());
}

#[test]
fn an_edit_runs_again_what_failed_or_is_unstable() {
    let repo = branch();
    Edit::new(&repo, "feat: x", OWN).proved();
    let edit = Edit::new(&repo, "feat: x", OWN);
    edit_same(&repo, |p| ui(p)["unstable"] = true.into());
    assert_eq!(edit.plan(), ["mac/ui: ui"]);
    edit_same(&repo, |p| {
        ui(p)["unstable"] = false.into();
        ui(p)["outcome"] = "failed".into();
    });
    assert_eq!(edit.plan(), ["mac/ui: ui"]);
    // Its leg did not finish, so the pass or failure from before does not stand in for it.
    let (out, ..) = edit.gate();
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("check `ui` on mac did not run"),
        "{}",
        out.stdout
    );
}

/// `render` keeps texts for a person to look at, in one leg with the check that reads the title.
const TITLED: &str = r#"
use = ["commits"]

[platform.linux]
runs-on = "ubuntu-latest"
default = true

[platform.mac]
runs-on = "macos-latest"

[check.fmt]
run = "true"
stage = "working"
inputs = ["src/**"]

[check.render]
run = "cp src/lib.rs \"$FEARLEZZ_OUT/shown.txt\""
stage = "look"
inputs = ["src/**"]
texts = "*.txt"

[check.tests]
run = "true"
stage = "working"
on = ["mac"]
inputs = ["src/**"]
"#;

/// The host keeps a leg's pictures on the leg's newest run, so a leg that runs again takes them
/// again: else the review would lose them.
#[test]
fn a_new_title_runs_the_check_that_reads_it_and_its_legs_pictures() {
    let repo = repo_with(TITLED);
    repo.branch("feat/x");
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("feat: b");
    Edit::new(&repo, "feat: x", OWN).proved();
    let same = Edit::new(&repo, "feat: x", OWN);
    assert!(same.plan().is_empty(), "{:?}", same.plan());
    let (out, _, proof) = same.gate();
    assert_ok(&out);
    let looks = proof["looks"].as_array().unwrap();
    assert_eq!(looks.len(), 1, "{proof}");
    let after = looks[0]["items"][0]["after"].as_str().unwrap();
    assert!(repo.path("out").join(after).is_file(), "{proof}");

    let edit = Edit::new(&repo, "feat: y", OWN);
    let planned = edit.plan();
    assert_eq!(planned.len(), 1, "{planned:?}");
    assert!(planned[0].starts_with("linux: "), "{planned:?}");
    for (check, runs) in [("commits", true), ("render", true), ("fmt", false)] {
        assert_eq!(planned[0].contains(check), runs, "{check}: {planned:?}");
    }
    edit.legs();
    let (out, _, proof) = edit.gate();
    assert_ok(&out);
    assert_eq!(proof["looks"].as_array().unwrap().len(), 1, "{proof}");
}

#[test]
fn a_title_edited_to_a_fix_is_judged_with_what_the_tests_showed() {
    let repo = fix_branch("test -e src/value\n");
    let feature = Edit::new(&repo, "feat: the value is two", OWN);
    feature.proved();
    let (out, ..) = feature.gate();
    assert_ok(&out);
    let fix = Edit::new(&repo, "fix: the value is two", OWN);
    assert!(fix.plan().is_empty(), "{:?}", fix.plan());
    let (out, text, _) = fix.gate();
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        text.contains("| the tests of `tests` do not show the fix |"),
        "{text}"
    );
}

/// A fix is judged by what the base commit showed, so an edit tries again where nothing came.
#[test]
fn an_edit_runs_again_what_could_not_run_on_the_base() {
    let repo = fix_branch("test -e src/value\n");
    Edit::new(&repo, "feat: the value is two", OWN).proved();
    edit_same(&repo, |p| {
        let checks = p["checks"].as_array_mut().unwrap();
        let device = checks.iter_mut().find(|c| c["id"] == "device").unwrap();
        assert!(device["red"].is_object(), "{device}");
        device["red"]["verdict"] = "did_not_run".into();
    });
    let fix = Edit::new(&repo, "fix: the value is two", OWN);
    assert_eq!(fix.plan(), ["mac: device"]);
}

/// The run whose proof the action takes for an edit, when `gh` lists `runs` (newest first) as
/// the ended runs of the same head and only those in `kept` still have their proof.
#[test]
fn the_action_takes_the_newest_earlier_proof_of_an_edited_pull_request() {
    let repo = repo_with(CONFIG);
    let taken = |runs: &str, kept: &str| {
        step_taken(
            &repo,
            "The same commit's earlier proof",
            "head_sha=abc&event=pull_request&status=completed",
            runs,
            &[("KEPT", kept), ("HEAD_SHA", "abc"), ("GITHUB_RUN_ID", "9")],
        )
    };
    assert_eq!(taken("9\n4\n3\n", "3 4 9"), "4 in fearlezz-base/same");
    assert_eq!(taken("4\n3\n", "3"), "3 in fearlezz-base/same");
    assert_eq!(taken("4\n", ""), "");
    assert_eq!(taken("", ""), "");
    let action = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../action.yml"),
    )
    .unwrap();
    let step = |name: &str| {
        let (_, rest) = action.split_once(&format!("- name: {name}\n")).unwrap();
        rest.split("\n    - ").next().unwrap().to_string()
    };
    let found = step("The same commit's earlier proof");
    assert!(
        found.contains("if: inputs.plan == 'true' && github.event.action == 'edited'\n"),
        "{found}"
    );
    // A fork's pull request can have the same head, and its run could claim to be this one's.
    assert!(
        found.contains("select(.head_repository.full_name == $ENV.GITHUB_REPOSITORY)"),
        "{found}"
    );
    // With its pictures and logs, which the gate's proof holds again.
    let kept = step("Keep the base's proof for the gate");
    assert!(kept.contains("/fearlezz-base/same/**\n"), "{kept}");
}

#[test]
fn ci_without_a_leg_does_not_prove_a_check_this_machine_cannot_run() {
    let config = format!(
        "[platform.here]\nruns-on = \"ubuntu-latest\"\ndefault = true\n\n\
         [platform.there]\nruns-on = \"windows-latest\"\nos = \"{}\"\n\n\
         [check.b]\nrun = \"true\"\nstage = \"working\"\non = [\"there\"]\n",
        elsewhere()
    );
    let repo = repo_with(&config);
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("check `b` on there did not run"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_leg_refuses_a_machine_without_its_platforms_os() {
    let config = format!(
        "[platform.there]\nruns-on = \"windows-latest\"\nos = \"{}\"\n\n\
         [check.b]\nrun = \"true\"\nstage = \"working\"\n",
        elsewhere()
    );
    let repo = repo_with(&config);
    let out = run_leg(&repo, "there", &[], &[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stderr
            .contains(&format!("leg there needs {}", elsewhere())),
        "{}",
        out.stderr
    );
}

#[test]
fn a_job_name_has_no_slash() {
    let repo = repo_with(&CONFIG.replace(r#"job = "ui""#, r#"job = "u/i""#));
    let out = repo.fz(&["run", "--ci", "--plan"]);
    assert!(!out.ok);
    assert!(
        out.stderr
            .contains("check ui: a job's name has no / or space"),
        "{}",
        out.stderr
    );
}
