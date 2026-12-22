//! This repository's own workflows: what they tell a person when a deploy or a release fails,
//! and which release merges itself.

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

/// The release workflow, as JSON.
fn release_workflow() -> serde_json::Value {
    let out = Command::new("yq")
        .args(["-o=json", "."])
        .arg(root().join(".github/workflows/release.yml"))
        .output()
        .unwrap();
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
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

/// GitHub is often out of macOS machines, so a release asks for one, not two, and every target
/// `install.sh` may ask for comes out of the build.
#[test]
fn one_mac_builds_both_mac_binaries() {
    let workflow = release_workflow();
    let legs = workflow["jobs"]["build"]["strategy"]["matrix"]["include"]
        .as_array()
        .unwrap();
    let macs = legs
        .iter()
        .filter(|leg| leg["os"].as_str().unwrap().starts_with("macos"));
    assert_eq!(macs.count(), 1);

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
