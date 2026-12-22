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
