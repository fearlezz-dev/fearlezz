//! This repository's own workflows: what they tell a person when a deploy or a release fails.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Runs `standing-issue.sh` for the outcome with a `gh` that has these open issues (as `gh
/// issue list --json number,title` prints them) and refuses to assign `robot[bot]`. Returns
/// the writes it asked of GitHub.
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
    // GitHub assigns no issue to a bot.
    assert_eq!(
        told("failed", "[]", "github-actions[bot]"),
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
