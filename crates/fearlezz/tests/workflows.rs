//! This repository's own workflows: what they tell a person when a deploy or a release fails,
//! and which release merges itself.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs `standing-issue.sh` for the outcome with a `gh` that has these open issues (as `gh
/// issue list --json number,title` prints them), started by `actor`. Returns the writes it asked
/// of GitHub.
fn told(outcome: &str, open: &str, actor: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let gh = dir.path().join("gh");
    std::fs::write(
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
    )
    .unwrap();
    std::fs::set_permissions(&gh, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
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
    std::fs::write(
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
    )
    .unwrap();
    std::fs::set_permissions(&gh, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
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

fn executable(path: &Path, script: &str) {
    std::fs::write(path, script).unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

fn path_with(dir: &Path) -> String {
    format!("{}:{}", dir.display(), std::env::var("PATH").unwrap())
}

/// Runs `release-publish.sh` for `tag` against a GitHub whose newest public release is `latest`,
/// where uploading works or not. Returns whether it passed, what it wrote to GitHub, in order,
/// and what it told the steps after it.
fn publish(tag: &str, latest: &str, uploads: bool) -> (bool, Vec<String>, String) {
    let dir = tempfile::tempdir().unwrap();
    executable(
        &dir.path().join("gh"),
        r#"#!/usr/bin/env bash
set -eu
if [ "$1 $2" = "release view" ]; then echo "$LATEST"; exit; fi
if [ "$1 $2" = "release upload" ] && [ "$UPLOADS" = false ]; then echo "no upload" >&2; exit 1; fi
echo "$*" >> "$WRITES"
"#,
    );
    let (writes, output) = (dir.path().join("writes"), dir.path().join("output"));
    let out = Command::new("bash")
        .arg(root().join(".github/scripts/release-publish.sh"))
        .args(["a.tar.gz", "a.tar.gz.sha256"])
        .env("PATH", path_with(dir.path()))
        .env("LATEST", latest)
        .env("UPLOADS", uploads.to_string())
        .env("WRITES", &writes)
        .env("GITHUB_OUTPUT", &output)
        .env("GITHUB_REPOSITORY", "acme/widget")
        .env("TAG", tag)
        .output()
        .unwrap();
    let wrote = std::fs::read_to_string(writes).unwrap_or_default();
    (
        out.status.success(),
        wrote.lines().map(String::from).collect(),
        std::fs::read_to_string(output).unwrap_or_default(),
    )
}

#[test]
fn a_hidden_release_is_public_only_once_it_has_its_files() {
    let (passed, wrote, told) = publish("v0.10.0", "v0.9.0", true);
    assert!(passed);
    assert_eq!(
        wrote,
        [
            "release upload v0.10.0 a.tar.gz a.tar.gz.sha256 --clobber --repo acme/widget",
            "release edit v0.10.0 --draft=false --latest=true --repo acme/widget",
        ]
    );
    assert_eq!(told, "newest=true\n");

    let (passed, wrote, told) = publish("v0.10.0", "v0.9.0", false);
    assert!(!passed);
    assert_eq!((wrote.len(), told.as_str()), (0, ""));
}

/// Finished late, or built again: what people install stays the newest release.
#[test]
fn an_older_release_never_becomes_the_newest() {
    let (passed, wrote, told) = publish("v0.9.0", "v0.10.0", true);
    assert!(passed);
    assert_eq!(
        wrote[1],
        "release edit v0.9.0 --draft=false --latest=false --repo acme/widget"
    );
    assert_eq!(told, "newest=false\n");
    // The newest one built again stays the newest.
    assert_eq!(publish("v0.10.0", "v0.10.0", true).2, "newest=true\n");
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

#[test]
fn a_release_starts_hidden_and_the_tag_and_the_tap_follow_once_it_is_public() {
    let config: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("release-please-config.json")).unwrap(),
    )
    .unwrap();
    // GitHub makes no tag for a hidden release, and the build checks the tag out.
    assert_eq!(config["draft"], true);
    assert_eq!(config["force-tag-creation"], true);

    let workflow = release_workflow();
    let (public, _) = step(&workflow, "publish", "release-publish.sh");
    let (major, _) = step(&workflow, "publish", "refs/tags/$major");
    let (tap, _) = step(&workflow, "publish", "homebrew-tap.git");
    assert!(public < major && major < tap);

    let publish = &workflow["jobs"]["publish"];
    let runs = publish["if"].as_str().unwrap();
    assert!(runs.contains("needs.build.result == 'success'"), "{runs}");
    for at in [major, tap] {
        assert_eq!(
            publish["steps"][at]["if"],
            "steps.public.outputs.newest == 'true'"
        );
    }
    // Two at once would both think they are the newest, and the older could have the last word.
    assert_eq!(publish["concurrency"]["group"], "publish");
    assert_eq!(publish["concurrency"]["cancel-in-progress"], false);
}

/// The publish job checks out the workflow's own commit, which is not the release's when an
/// older one is built again.
#[test]
fn the_major_tag_moves_to_the_release_not_to_what_is_checked_out() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, work) = (dir.path().join("origin"), dir.path().join("work"));
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    git(&["init", "-q", "-b", "main", "origin"]);
    git(&["-C", "origin", "commit", "-q", "--allow-empty", "-m", "one"]);
    git(&["-C", "origin", "tag", "v0"]);
    git(&["-C", "origin", "commit", "-q", "--allow-empty", "-m", "two"]);
    git(&["-C", "origin", "tag", "v0.9.0"]);
    git(&[
        "-C",
        "origin",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "three",
    ]);
    let url = format!("file://{}", origin.display());
    git(&["clone", "-q", "--depth", "1", "--no-tags", &url, "work"]);

    let (_, run) = step(&release_workflow(), "publish", "refs/tags/$major");
    let out = Command::new("bash")
        .args(["-e", "-c", &run])
        .env("TAG", "v0.9.0")
        .current_dir(&work)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        git(&["-C", "origin", "rev-parse", "v0"]),
        git(&["-C", "origin", "rev-parse", "v0.9.0"])
    );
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
