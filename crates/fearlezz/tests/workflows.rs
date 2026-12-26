//! This repository's own workflows: what they tell a person when a deploy or a release fails,
//! which release merges itself, which run starts again because GitHub had no Mac for it, what the
//! Mac checks say they read, and which devenv a job installs.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::executable;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs `standing-issue.sh` for the outcome with a `gh` that has these open issues (as `gh
/// issue list --json number,title` prints them), started by `actor`. Returns the writes it asked
/// of GitHub.
fn told(outcome: &str, open: &str, actor: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let gh = dir.path().join("gh");
    executable(
        &gh,
        r#"#!/usr/bin/env bash
set -eu
if [ "$1 $2" = "issue list" ]; then
  while [ "$1" != "--jq" ]; do shift; done
  jq -r "$2" <<< "$OPEN"
  exit
fi
if [[ "$*" == *"--assignee nobody"* ]]; then echo "no such user" >&2; exit 1; fi
echo "$*" >> "$WRITES"
"#,
    );
    let writes = dir.path().join("writes");
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    let out = Command::new("bash")
        .arg(root().join(".github/scripts/standing-issue.sh"))
        .env("PATH", path)
        .env("OPEN", open)
        .env("WRITES", &writes)
        .env("GITHUB_REPOSITORY", "acme/widget")
        .env("GITHUB_ACTOR", actor)
        .env("ASSIGNEE", "lead")
        .env("TITLE", "Release failed")
        .env("OUTCOME", outcome)
        .env("SAYS", "v1.2.0: https://run")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(writes)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

const OTHER: &str = r#"[{"number": 3, "title": "Release failed once, a note"}]"#;
const OPEN: &str = r#"[{"number": 3, "title": "Other"}, {"number": 7, "title": "Release failed"}]"#;

#[test]
fn a_failure_opens_one_issue_and_tells_who_started_it() {
    assert_eq!(
        told("failed", OTHER, "dev"),
        [
            "issue create --repo acme/widget --title Release failed --body v1.2.0: https://run --assignee dev"
        ]
    );
    // GitHub assigns no issue to a bot, so a release that merged itself tells the maintainer.
    assert_eq!(
        told("failed", "[]", "releaser[bot]"),
        [
            "issue create --repo acme/widget --title Release failed --body v1.2.0: https://run --assignee lead"
        ]
    );
}

#[test]
fn an_issue_opens_though_nobody_can_be_assigned() {
    assert_eq!(
        told("failed", "[]", "nobody"),
        ["issue create --repo acme/widget --title Release failed --body v1.2.0: https://run"]
    );
}

#[test]
fn a_later_failure_comments_on_the_open_issue() {
    assert_eq!(
        told("failed", OPEN, "dev"),
        ["issue comment 7 --repo acme/widget --body v1.2.0: https://run"]
    );
}

#[test]
fn the_issue_closes_when_it_works_again() {
    assert_eq!(
        told("works", OPEN, "dev"),
        ["issue close 7 --repo acme/widget --comment It works again. v1.2.0: https://run"]
    );
    assert_eq!(told("works", OTHER, "dev"), Vec::<String>::new());
}

/// Runs `release-auto-merge.sh` in `mode` against a GitHub whose open release pull request, if
/// there is one, says `body` and merges itself already when `merging`. Returns what it said and what it wrote.
fn auto_merge(mode: &str, body: Option<&str>, merging: bool) -> (String, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let gh = dir.path().join("gh");
    executable(
        &gh,
        r#"#!/usr/bin/env bash
set -eu
if [ "$1 $2" = "pr list" ]; then
  # By its branch: asked by label, GitHub answers from its search index, which lags and does
  # not know a pull request that was just opened.
  [[ "$*" == *"--state open --base main --head release-please--branches--main--components--fearlezz "* ]] || exit 3
  [[ "$*" != *"--label"* ]] || exit 3
  echo "$PULLS"
  exit
fi
echo "$*" >> "$WRITES"
"#,
    );
    let pulls: Vec<_> = body
        .iter()
        .map(|body| {
            let auto = merging.then(|| serde_json::json!({ "mergeMethod": "SQUASH" }));
            serde_json::json!({ "number": 9, "body": body, "autoMergeRequest": auto })
        })
        .collect();
    let writes = dir.path().join("writes");
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    let out = Command::new("bash")
        .arg(root().join(".github/scripts/release-auto-merge.sh"))
        .arg(mode)
        .env("PATH", path)
        .env("PULLS", serde_json::to_string(&pulls).unwrap())
        .env("WRITES", &writes)
        .env("GITHUB_REPOSITORY", "acme/widget")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let wrote = std::fs::read_to_string(writes)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect();
    (said, wrote)
}

const FIX: &str = "## 1.2.1\n\n### Bug Fixes\n\n* it works";

#[test]
fn a_release_with_a_fix_merges_itself_once_green() {
    let (_, wrote) = auto_merge("on", Some(FIX), false);
    assert_eq!(wrote, ["pr merge 9 --repo acme/widget --squash --auto"]);
}

#[test]
fn a_release_that_waits_for_a_person_never_merges_itself() {
    for (body, why) in [
        (None, "no release pull request is open"),
        (Some("### Features\n\n* more"), "holds no fix"),
        (
            Some("### ⚠ BREAKING CHANGES\n\n* gone\n\n### Bug Fixes\n\n* it works"),
            "breaks something",
        ),
    ] {
        let (said, wrote) = auto_merge("on", body, false);
        assert!(said.contains(why), "{why}: {said}");
        assert_eq!(wrote, Vec::<String>::new(), "{why}");
        // One set to merge by a run that knew less is held again.
        if body.is_some() {
            let (_, wrote) = auto_merge("on", body, true);
            assert_eq!(
                wrote,
                ["pr merge 9 --repo acme/widget --disable-auto"],
                "{why}"
            );
        }
    }
}

/// While release-please brings its pull request up to date with a push, it says less than main
/// holds, so it never merges then, nor after a run that failed.
#[test]
fn a_release_is_held_until_its_pull_request_is_up_to_date() {
    let (_, wrote) = auto_merge("off", Some(FIX), true);
    assert_eq!(wrote, ["pr merge 9 --repo acme/widget --disable-auto"]);
    for (body, merging) in [(Some(FIX), false), (None, false)] {
        assert_eq!(auto_merge("off", body, merging).1, Vec::<String>::new());
    }
}

fn path_with(dir: &Path) -> String {
    format!("{}:{}", dir.display(), std::env::var("PATH").unwrap())
}

/// A YAML file of this repository, as JSON.
fn yaml(path: &str) -> serde_json::Value {
    let out = Command::new("yq")
        .args(["-o=json", "."])
        .arg(root().join(path))
        .output()
        .unwrap();
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
}

/// The release workflow, as JSON.
fn release_workflow() -> serde_json::Value {
    yaml(".github/workflows/release.yml")
}

/// The position and the command of the one step of `job` whose command holds `text`.
fn step(workflow: &serde_json::Value, job: &str, text: &str) -> (usize, String) {
    let steps = workflow["jobs"][job]["steps"].as_array().unwrap();
    let mut found = steps.iter().enumerate().filter_map(|(at, step)| {
        let run = step["run"].as_str()?;
        run.contains(text).then(|| (at, run.to_string()))
    });
    let one = found
        .next()
        .unwrap_or_else(|| panic!("no step runs {text}"));
    assert!(found.next().is_none(), "two steps run {text}");
    one
}

/// Fearlezz releases itself: it fills the hidden release, makes it public, then moves the major
/// version tag and the tap (`fearlezz_releases_itself_to_every_place`).
#[test]
fn a_release_starts_hidden_and_fearlezz_publishes_it() {
    let config: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("release-please-config.json")).unwrap(),
    )
    .unwrap();
    // GitHub makes no tag for a hidden release, and the build checks the tag out.
    assert_eq!(config["draft"], true);
    assert_eq!(config["force-tag-creation"], true);

    let workflow = release_workflow();
    let publish = &workflow["jobs"]["publish"];
    let runs = publish["if"].as_str().unwrap();
    assert!(runs.contains("needs.build.result == 'success'"), "{runs}");
    // Two at once could each find itself the newest, and the older have the last word.
    assert_eq!(publish["concurrency"]["group"], "publish");
    assert_eq!(publish["concurrency"]["cancel-in-progress"], false);
    // The version and the places are the release's own, not what main has since.
    let checkout = &publish["steps"][0];
    assert_eq!(checkout["uses"], "actions/checkout@v5");
    assert_eq!(checkout["with"]["ref"], "${{ env.TAG }}");
    // Its token stays in the checkout, for the push of the major version tag.
    assert!(checkout["with"]["persist-credentials"].is_null());
    assert_eq!(publish["permissions"]["contents"], "write");
    let uses = |action: &str| {
        let steps = publish["steps"].as_array().unwrap();
        steps
            .iter()
            .position(|s| s["uses"].as_str().is_some_and(|u| u.starts_with(action)))
            .unwrap_or_else(|| panic!("no step uses {action}"))
    };
    let (shell, files) = (
        uses("./.github/actions/devenv"),
        uses("actions/download-artifact"),
    );
    assert_eq!(publish["steps"][files]["with"]["path"], "dist");
    let (at, run) = step(&workflow, "publish", "run --release");
    assert!(shell < at && files < at);
    let env = &publish["steps"][at]["env"];
    assert_eq!(env["GH_TOKEN"], "${{ github.token }}");
    assert_eq!(
        env["HOMEBREW_TAP_DEPLOY_KEY"],
        "${{ secrets.HOMEBREW_TAP_DEPLOY_KEY }}"
    );

    // The binary that was just built does it.
    let dir = tempfile::tempdir().unwrap();
    let name = "fearlezz-x86_64-unknown-linux-musl";
    std::fs::create_dir_all(dir.path().join("dist")).unwrap();
    std::fs::create_dir(dir.path().join(name)).unwrap();
    executable(
        &dir.path().join(name).join("fearlezz"),
        "#!/usr/bin/env bash\necho \"fearlezz $*\"\n",
    );
    let packed = Command::new("tar")
        .args(["-czf", &format!("dist/{name}.tar.gz"), name])
        .current_dir(dir.path())
        .status()
        .unwrap();
    assert!(packed.success());
    let temp = dir.path().join("temp");
    std::fs::create_dir(&temp).unwrap();
    let out = Command::new("bash")
        .args(["-e", "-c", &run])
        .env("RUNNER_TEMP", &temp)
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "fearlezz run --release\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A release whose own github place leaves it hidden would never be called done, so it is
/// refused before anything is built, and no issue opens that nothing could close.
#[test]
fn a_release_from_before_fearlezz_released_itself_is_refused() {
    let workflow = release_workflow();
    let (_, run) = step(&workflow, "allowed", "cannot be built again");
    let now = std::fs::read_to_string(root().join("crates/fearlezz/presets/github.toml")).unwrap();
    let before = "[release.github]\npublish = \"gh release upload\"\n";
    for (piece, taken) in [
        (Some(now.as_str()), true),
        (Some(before), false),
        (None, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        if let Some(piece) = piece {
            let file = dir.path().join("crates/fearlezz/presets/github.toml");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, piece).unwrap();
        }
        let out = Command::new("bash")
            .args(["-e", "-c", &run])
            .env("TAG", "v0.8.0")
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert_eq!(out.status.success(), taken, "{piece:?}");
    }
    let jobs = &workflow["jobs"];
    assert_eq!(
        jobs["allowed"]["if"],
        "github.event_name == 'workflow_dispatch'"
    );
    let builds = jobs["build"]["if"].as_str().unwrap();
    assert!(
        builds.contains("needs.allowed.result == 'success'"),
        "{builds}"
    );
    let (at, _) = step(&workflow, "tell", "To finish a half done release");
    let tells = jobs["tell"]["steps"][at]["if"].as_str().unwrap();
    assert!(tells.contains("needs.build.result != 'skipped'"), "{tells}");
}

/// GitHub is often out of macOS machines, most of all of Apple Silicon ones, so a release asks for
/// one Intel Mac, and every target `install.sh` may ask for comes out of the build.
#[test]
fn one_mac_builds_both_mac_binaries() {
    let workflow = release_workflow();
    let legs = workflow["jobs"]["build"]["strategy"]["matrix"]["include"]
        .as_array()
        .unwrap();
    let macs: Vec<_> = legs
        .iter()
        .filter_map(|leg| leg["os"].as_str())
        .filter(|os| os.starts_with("macos"))
        .collect();
    assert_eq!(macs, ["macos-26-intel"]);

    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    executable(&bin.join("rustup"), "#!/usr/bin/env bash\n");
    executable(
        &bin.join("cargo"),
        r#"#!/usr/bin/env bash
set -eu
target="${*: -1}"
mkdir -p "target/$target/release"
echo "$target" > "target/$target/release/fearlezz"
"#,
    );
    executable(
        &bin.join("shasum"),
        "#!/usr/bin/env bash\necho \"sum  ${*: -1}\"\n",
    );
    for file in ["LICENSE-MIT", "LICENSE-APACHE", "README.md"] {
        std::fs::write(dir.path().join(file), "").unwrap();
    }
    for leg in legs {
        for text in ["cargo build", "tar -czf"] {
            let (_, run) = step(&workflow, "build", text);
            let out = Command::new("bash")
                .args(["-e", "-c", &run])
                .env("PATH", path_with(&bin))
                .env("TARGETS", leg["targets"].as_str().unwrap())
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
    for target in [
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "aarch64-unknown-linux-musl",
        "x86_64-unknown-linux-musl",
    ] {
        let name = format!("fearlezz-{target}");
        assert!(dir.path().join(format!("{name}.tar.gz.sha256")).is_file());
        let out = Command::new("tar")
            .args([
                "-xzOf",
                &format!("{name}.tar.gz"),
                &format!("{name}/fearlezz"),
            ])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), target);
    }
}

/// Every test file writes its programs with `common::executable`, while other tests start
/// programs of their own, which must not make one "Text file busy". These are long, so that
/// writing one from this process would take long enough to fail.
#[test]
fn a_program_a_test_wrote_runs_while_other_tests_start_programs() {
    let writer = std::thread::spawn(|| {
        let dir = tempfile::tempdir().unwrap();
        let script = format!("#!/bin/sh\nexit 0\n{}", "#\n".repeat(128 * 1024));
        (0..30)
            .filter_map(|n| {
                let program = dir.path().join(n.to_string());
                executable(&program, &script);
                Command::new(program).output().err()
            })
            .collect::<Vec<_>>()
    });
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while !writer.is_finished() {
                    Command::new("true").current_dir("/").output().unwrap();
                }
            });
        }
    });
    let failed = writer.join().unwrap();
    assert!(failed.is_empty(), "{failed:?}");
}

/// What GitHub says of a job it never gave a machine, and of one a newer run cancelled.
const NO_MACHINE: &str =
    "The job was not acquired by Runner of type hosted even after multiple attempts";
const CANCELLED: &str = "Canceling since a higher priority waiting request for proof-7 exists";

/// GitHub as `retry-mac.sh` asks it: one run of a workflow, its jobs with what GitHub noted on
/// each, and what else is on its branch.
struct Ended {
    run: serde_json::Value,
    jobs: Vec<serde_json::Value>,
    notes: Vec<&'static str>,
    /// What GitHub noted on job 3, for a run with two that waited.
    third: Vec<&'static str>,
    /// The other runs of the proof on its branch.
    others: Vec<serde_json::Value>,
    tip: &'static str,
    pulls: serde_json::Value,
}

/// A job that ran on a machine.
fn ran(name: &str, conclusion: &str) -> serde_json::Value {
    serde_json::json!({
        "id": 1, "name": name, "conclusion": conclusion, "runner_id": 1_000,
        "labels": ["ubuntu-latest"], "steps": [{ "name": "Set up job" }],
    })
}

/// A job that ended without a machine.
fn waited(name: &str, label: &str) -> serde_json::Value {
    serde_json::json!({
        "id": 2, "name": name, "conclusion": "cancelled", "runner_id": 0,
        "labels": [label], "steps": [],
    })
}

/// Another run of the proof on the same branch name.
fn other(id: u64, event: &str, repository: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "event": event, "head_repository": { "full_name": repository },
    })
}

impl Ended {
    /// A pull request's proof whose Mac never came, which fails its gate.
    fn proof() -> Ended {
        Ended {
            run: serde_json::json!({
                "id": 70, "status": "completed", "conclusion": "failure", "run_attempt": 1, "event": "pull_request",
                "path": ".github/workflows/proof.yml", "head_branch": "fix/a b", "head_sha": "abc",
                "head_repository": { "full_name": "acme/widget" },
            }),
            jobs: vec![
                ran("plan", "success"),
                ran("leg linux", "success"),
                waited("leg macos", "macos-latest"),
                ran("proof", "failure"),
            ],
            notes: vec![NO_MACHINE, "Due to capacity constraints, jobs may wait."],
            third: vec![],
            others: vec![other(60, "pull_request", "acme/widget")],
            tip: "abc",
            pulls: serde_json::json!([{ "head": { "sha": "abc" } }]),
        }
    }

    /// A release whose Mac build never came.
    fn release() -> Ended {
        let mut release = Ended::proof();
        release.run["path"] = ".github/workflows/release.yml".into();
        release.run["event"] = "push".into();
        release.run["head_branch"] = "main".into();
        release.jobs = vec![
            ran("build (linux-x86_64)", "success"),
            waited("build (macos)", "macos-latest"),
            ran("publish", "skipped"),
            ran("tell", "success"),
        ];
        // Pushes after it start runs of their own, which release nothing.
        release.others = vec![other(90, "push", "acme/widget")];
        release.tip = "def";
        release.pulls = serde_json::json!([]);
        release
    }

    /// Whether the end of its attempt `attempt` starts its failed jobs again, once, and what
    /// it said.
    fn retried_at(&self, attempt: u64) -> (bool, String) {
        let dir = tempfile::tempdir().unwrap();
        let answer = |name: &str, value: serde_json::Value| {
            std::fs::write(dir.path().join(name), value.to_string()).unwrap();
        };
        answer("run", self.run.clone());
        answer("jobs", serde_json::json!({ "jobs": self.jobs }));
        for (file, notes) in [("notes", &self.notes), ("third", &self.third)] {
            let notes: Vec<_> = notes
                .iter()
                .map(|m| serde_json::json!({ "message": m }))
                .collect();
            answer(file, notes.into());
        }
        let mut runs = self.others.clone();
        runs.push(self.run.clone());
        answer("runs", serde_json::json!({ "workflow_runs": runs }));
        answer(
            "branch",
            serde_json::json!({ "commit": { "sha": self.tip } }),
        );
        answer("pulls", self.pulls.clone());
        executable(
            &dir.path().join("gh"),
            r#"#!/usr/bin/env bash
set -eu
[ "$1" = api ] || exit 3
shift
filter=.
method=GET
while [ $# -gt 0 ]; do
  case "$1" in
    --paginate) ;;
    --jq) filter=$2; shift ;;
    --method) method=$2; shift ;;
    *) asked=$1 ;;
  esac
  shift
done
r=repos/acme/widget
case "$method $asked" in
  "POST $r/actions/runs/70/rerun-failed-jobs") echo again >> "$ANSWERS/writes"; exit ;;
esac
[ "$method" = GET ] || exit 3
case "$asked" in
  "$r/actions/runs/70") file=run ;;
  "$r/actions/runs/70/attempts/$ATTEMPT/jobs?per_page=100") file=jobs ;;
  "$r/check-runs/2/annotations?per_page=100") file=notes ;;
  "$r/check-runs/3/annotations?per_page=100") file=third ;;
  "$r/actions/workflows/proof.yml/runs?branch=fix%2Fa%20b&per_page=50") file=runs ;;
  "$r/branches/fix%2Fa%20b") file=branch ;;
  "$r/pulls?state=open&head=acme:fix%2Fa%20b") file=pulls ;;
  *) echo "asked $asked" >&2; exit 3 ;;
esac
jq -r "$filter" "$ANSWERS/$file"
"#,
        );
        let out = Command::new("bash")
            .arg(root().join(".github/scripts/retry-mac.sh"))
            .env("PATH", path_with(dir.path()))
            .env("ANSWERS", dir.path())
            .env("GITHUB_REPOSITORY", "acme/widget")
            .env("RUN_ID", "70")
            .env("ATTEMPT", attempt.to_string())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let writes = std::fs::read_to_string(dir.path().join("writes")).unwrap_or_default();
        assert!(writes.lines().count() <= 1, "{writes}");
        (!writes.is_empty(), said)
    }

    fn retried(&self) -> bool {
        self.retried_at(1).0
    }

    fn with(mut self, change: impl FnOnce(&mut Ended)) -> Ended {
        change(&mut self);
        self
    }
}

#[test]
fn a_run_starts_again_when_github_never_gave_it_a_mac() {
    let (again, said) = Ended::proof().retried_at(1);
    assert!(again, "{said}");
    assert!(said.contains("leg macos"), "it says which job: {said}");
    assert!(Ended::release().retried());
    let push = Ended::proof().with(|e| {
        e.run["event"] = "push".into();
        e.pulls = serde_json::json!([]);
    });
    assert!(push.retried());
}

#[test]
fn a_run_starts_at_most_three_times() {
    let at = |attempt: u64| {
        let ended = Ended::proof().with(|e| e.run["run_attempt"] = attempt.into());
        ended.retried_at(attempt).0
    };
    assert!(at(2));
    assert!(!at(3));
    assert!(!at(9), "restarts by hand count too");
}

#[test]
fn a_run_someone_started_again_is_left_alone() {
    let started = Ended::proof().with(|e| e.run["run_attempt"] = 2.into());
    assert!(!started.retried_at(1).0);
    let going = Ended::proof().with(|e| e.run["status"] = "in_progress".into());
    assert!(!going.retried());
}

#[test]
fn a_job_that_failed_or_was_cancelled_never_starts_again() {
    let mac = |change: fn(&mut serde_json::Value)| {
        Ended::proof().with(|e| change(&mut e.jobs[2])).retried()
    };
    assert!(!mac(|job| job["conclusion"] = "failure".into()));
    assert!(!mac(|job| job["conclusion"] = "timed_out".into()));
    assert!(!mac(|job| job["runner_id"] = 1_000.into()));
    assert!(!mac(|job| job["runner_id"] = serde_json::Value::Null));
    assert!(!mac(
        |job| job["steps"] = serde_json::json!([{ "name": "Set up job" }])
    ));
    assert!(!mac(
        |job| job["labels"] = serde_json::json!(["ubuntu-latest"])
    ));
    // GitHub's own words decide: a cancelled job that was still waiting looks the same.
    let noted = |notes: Vec<&'static str>| Ended::proof().with(|e| e.notes = notes).retried();
    assert!(!noted(vec![CANCELLED]));
    assert!(!noted(vec![NO_MACHINE, CANCELLED]));
    assert!(!noted(vec![]));
}

#[test]
fn a_real_failure_beside_the_missing_mac_keeps_the_run_as_it_is() {
    let linux = |conclusion: &'static str| {
        Ended::proof()
            .with(|e| e.jobs[1] = ran("leg linux", conclusion))
            .retried()
    };
    assert!(!linux("failure"));
    assert!(!linux("cancelled"));
    let gate = Ended::proof().with(|e| e.jobs[3] = ran("proof", "cancelled"));
    assert!(!gate.retried(), "someone cancelled the run");
    let release = Ended::release().with(|e| e.jobs[0] = ran("build (linux-x86_64)", "failure"));
    assert!(!release.retried());
    // Only the proof's gate fails because of the Mac.
    let release = Ended::release().with(|e| e.jobs[2] = ran("proof", "failure"));
    assert!(!release.retried());
    // Each job that waited must have GitHub's word that it had no machine.
    let two = |notes: Vec<&'static str>| {
        let mut second = waited("leg macos/ui", "macos-latest");
        second["id"] = 3.into();
        let ended = Ended::proof().with(|e| {
            e.jobs.push(second);
            e.third = notes;
        });
        ended.retried()
    };
    assert!(two(vec![NO_MACHINE]));
    assert!(!two(vec![CANCELLED]));
    let green = Ended::proof().with(|e| e.jobs.truncate(2));
    assert!(!green.retried());
}

/// A job that always runs still ends well when someone cancels the run at its very end.
#[test]
fn a_cancelled_run_never_starts_again() {
    let cancelled = |ended: Ended| ended.with(|e| e.run["conclusion"] = "cancelled".into());
    assert!(!cancelled(Ended::release()).retried());
    assert!(!cancelled(Ended::proof()).retried());
}

/// Starting an older proof again would cancel the newer one, which shares its concurrency group.
#[test]
fn only_the_newest_proof_of_open_work_starts_again() {
    let beside = |event: &str, repository: &str| {
        let other = other(71, event, repository);
        Ended::proof().with(|e| e.others.push(other)).retried()
    };
    assert!(!beside("pull_request", "acme/widget"));
    // Neither shares the group, though the branch has the same name.
    assert!(beside("pull_request", "else/widget"));
    assert!(beside("workflow_dispatch", "acme/widget"));
    assert!(!Ended::proof().with(|e| e.tip = "def").retried());
    let closed = Ended::proof().with(|e| e.pulls = serde_json::json!([]));
    assert!(!closed.retried());
    let fork = Ended::proof()
        .with(|e| e.run["head_repository"] = serde_json::json!({ "full_name": "else/widget" }));
    assert!(!fork.retried());
}

/// The Rust files of `crates/fearlezz/<folder>` with a line `differs` picks, from the root.
fn files_with(folder: &str, differs: impl Fn(&str) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![root().join("crates/fearlezz").join(folder)];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                if text.lines().any(|line| differs(line.trim_start())) {
                    let path = path.strip_prefix(root()).unwrap();
                    found.push(path.to_str().unwrap().to_owned());
                }
            }
        }
    }
    found.sort();
    found
}

/// A change to a file these checks do not name keeps an older Mac pass, so one that can break on
/// a Mac alone has to be named. Of CI's own files that is only the action that sets their job up.
#[test]
fn the_mac_checks_name_the_files_that_differ_on_a_mac() {
    let config: toml::Table = std::fs::read_to_string(root().join("fearlezz.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let missing = |check: &str, files: Vec<String>| -> Vec<String> {
        assert_ne!(files, Vec::<String>::new());
        let inputs = config["check"][check]["inputs"].as_array().unwrap();
        let named = |file: &str| {
            inputs.iter().map(|i| i.as_str().unwrap()).any(|input| {
                input
                    .strip_suffix("**")
                    .map_or(input == file, |folder| file.starts_with(folder))
            })
        };
        files.into_iter().filter(|f| !named(f)).collect()
    };
    let source = files_with("src", |line| line.contains("target_os"));
    // A test left out on one system leaves its imports and helpers unused there. A plain
    // `cfg!` compiles on both.
    let tests = files_with("tests", |line| {
        line.starts_with("#[cfg(") && line.contains("target_os")
    });
    let none: Vec<String> = Vec::new();
    assert_eq!(missing("clippy/macos", source.clone()), none);
    assert_eq!(missing("clippy/macos", tests), none);
    assert_eq!(missing("tests/macos", source), none);
    for check in ["clippy/macos", "tests/macos"] {
        let inputs = config["check"][check]["inputs"].as_array().unwrap();
        let of_ci: Vec<&str> = inputs
            .iter()
            .filter_map(toml::Value::as_str)
            .filter(|input| input.starts_with('.') || input.starts_with('*'))
            .collect();
        assert_eq!(of_ci, [".github/actions/devenv/action.yml"], "{check}");
    }
}

/// Runs the step of the shared devenv action that installs devenv, in a checkout with `lock` as
/// its devenv.lock and a `nix` and `devenv` that only say how they were called. Returns whether
/// it passed and the calls.
fn installs_devenv(lock: &str) -> (bool, String) {
    let action = yaml(".github/actions/devenv/action.yml");
    let installs: Vec<_> = action["runs"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|step| step["run"].as_str())
        .filter(|run| run.contains("nix profile"))
        .collect();
    assert_eq!(installs.len(), 1, "one step installs devenv");
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir(&bin).unwrap();
    for name in ["nix", "devenv"] {
        executable(
            &bin.join(name),
            format!("#!/usr/bin/env bash\necho \"{name} $*\" >> calls\n"),
        );
    }
    std::fs::write(dir.path().join("devenv.lock"), lock).unwrap();
    // As GitHub runs a step with `shell: bash`.
    let out = Command::new("bash")
        .args([
            "--noprofile",
            "--norc",
            "-eo",
            "pipefail",
            "-c",
            installs[0],
        ])
        .env("PATH", path_with(&bin))
        .current_dir(dir.path())
        .output()
        .unwrap();
    let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap_or_default();
    (out.status.success(), calls)
}

/// The newest nixpkgs may hold a devenv nobody built yet, or one that does not build, which
/// stops every job of every workflow at once with nothing changed here.
#[test]
fn a_job_installs_devenv_from_the_nixpkgs_that_devenv_lock_pins() {
    let lock = std::fs::read_to_string(root().join("devenv.lock")).unwrap();
    let locked: serde_json::Value = serde_json::from_str(&lock).unwrap();
    let rev = locked["nodes"]["nixpkgs"]["locked"]["rev"]
        .as_str()
        .unwrap();
    assert_eq!(
        installs_devenv(&lock),
        (
            true,
            format!("nix profile add github:NixOS/nixpkgs/{rev}#devenv\ndevenv shell -- true\n")
        )
    );
}

/// The lock says which node is the project and which nixpkgs is its own, beside those of its
/// other inputs. Whatever pins no one commit installs nothing: a branch would move like the
/// newest one, which is what broke.
#[test]
fn a_job_takes_the_projects_own_nixpkgs_and_only_a_commit_of_it() {
    let rev = "0123456789abcdef0123456789abcdef01234567";
    let lock = serde_json::json!({"root": "project", "nodes": {
        "nixpkgs": {"locked": {"type": "github", "owner": "other", "repo": "nixpkgs", "rev": "a".repeat(40)}},
        "nixpkgs_2": {"locked": {"type": "github", "owner": "acme", "repo": "nixpkgs", "rev": rev}},
        "root": {"inputs": {"nixpkgs": "nixpkgs"}},
        "project": {"inputs": {"nixpkgs": "nixpkgs_2"}},
    }});
    assert_eq!(
        installs_devenv(&lock.to_string()),
        (
            true,
            format!("nix profile add github:acme/nixpkgs/{rev}#devenv\ndevenv shell -- true\n")
        )
    );
    let longer = format!("{rev}0");
    for (at, value) in [
        ("/nodes/nixpkgs_2/locked/rev", serde_json::json!("main")),
        (
            "/nodes/nixpkgs_2/locked/rev",
            serde_json::json!("0123456789ab"),
        ),
        ("/nodes/nixpkgs_2/locked/rev", serde_json::json!(longer)),
        ("/nodes/nixpkgs_2/locked/rev", serde_json::Value::Null),
        ("/nodes/nixpkgs_2/locked/type", serde_json::json!("git")),
        ("/nodes/nixpkgs_2/locked/owner", serde_json::Value::Null),
        ("/nodes/nixpkgs_2/locked/repo", serde_json::json!("a/b")),
        ("/nodes/project/inputs", serde_json::json!({})),
        ("/root", serde_json::Value::Null),
    ] {
        let mut wrong = lock.clone();
        *wrong.pointer_mut(at).unwrap() = value.clone();
        assert_eq!(
            installs_devenv(&wrong.to_string()),
            (false, String::new()),
            "{at} is {value}"
        );
    }
    assert_eq!(installs_devenv(""), (false, String::new()));
}
