//! The public action's `devenv: true`: which devenv a job installs for the project it proves.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::executable;
use serde_json::{Value, json};

const REV: &str = "0123456789abcdef0123456789abcdef01234567";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The steps of the action.
fn steps() -> Vec<Value> {
    let out = Command::new("yq")
        .args(["-o=json", ".runs.steps"])
        .arg(root().join("action.yml"))
        .output()
        .unwrap();
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
}

/// What the step that installs devenv came to.
struct Installed {
    ok: bool,
    /// How `nix profile` was called, if it was.
    calls: String,
    said: String,
}

/// Runs the step that installs devenv in a project with `lock` as its devenv.lock, if it has one,
/// as GitHub runs it for a caller: the action is in a folder of its own. Nix reads the lock, but
/// its profile only says how it was called; there is no jq, as on a runner with little but Nix.
fn installs(lock: Option<&str>) -> Installed {
    installs_in(
        |project| {
            if let Some(lock) = lock {
                std::fs::write(project.join("devenv.lock"), lock).unwrap();
            }
        },
        0,
    )
}

/// The same in a project that `prepare` fills, where `nix profile` ends with `exit`.
fn installs_in(prepare: impl Fn(&Path), exit: u8) -> Installed {
    let steps = steps();
    let runs: Vec<&str> = steps
        .iter()
        .filter_map(|step| step["run"].as_str())
        .filter(|run| run.contains("nix profile"))
        .collect();
    assert_eq!(runs.len(), 1, "one step installs devenv");
    let dir = tempfile::tempdir().unwrap();
    let (project, bin) = (dir.path().join("project"), dir.path().join("bin"));
    std::fs::create_dir(&project).unwrap();
    std::fs::create_dir(&bin).unwrap();
    let nix = Command::new("sh")
        .args(["-c", "command -v nix"])
        .output()
        .unwrap();
    let nix = String::from_utf8(nix.stdout).unwrap();
    assert_ne!(nix, "", "these tests need nix");
    executable(
        &bin.join("nix"),
        format!(
            "#!/usr/bin/env bash\nif [ \"$1\" = profile ]; then echo \"nix $*\" >> \"$CALLS\"; exit {exit}; else exec {nix} \"$@\"; fi\n",
            nix = nix.trim()
        ),
    );
    executable(
        &bin.join("jq"),
        "#!/usr/bin/env bash\necho 'jq: command not found' >&2\nexit 127\n",
    );
    prepare(&project);
    let calls = dir.path().join("calls");
    let path = std::env::var("PATH").unwrap();
    let out = Command::new("bash")
        .args(["--noprofile", "--norc", "-eo", "pipefail", "-c", runs[0]])
        .env("PATH", format!("{}:{path}", bin.display()))
        .env("GITHUB_ACTION_PATH", root())
        .env("CALLS", &calls)
        .current_dir(&project)
        .output()
        .unwrap();
    Installed {
        ok: out.status.success(),
        calls: std::fs::read_to_string(calls).unwrap_or_default(),
        said: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

/// A lock whose project is the node `project` and takes nixpkgs from the node `nixpkgs_2`, beside
/// the `nixpkgs` of another input and a node called `root`.
fn lock() -> Value {
    let nixpkgs = |owner: &str, rev: &str| json!({"locked": {"type": "github", "host": "github.com", "owner": owner, "repo": "devenv-nixpkgs", "rev": rev}});
    json!({"root": "project", "version": 7, "nodes": {
        "nixpkgs": nixpkgs("other", &"a".repeat(40)),
        "nixpkgs_2": nixpkgs("cachix", REV),
        "root": {"inputs": {"nixpkgs": "nixpkgs"}},
        "project": {"inputs": {"nixpkgs": "nixpkgs_2"}},
    }})
}

/// The newest nixpkgs may hold a devenv that no cache has or that does not build, which failed
/// every job of every project at once.
#[test]
fn a_project_gets_the_devenv_of_the_nixpkgs_its_lock_pins() {
    let installed = installs(Some(&lock().to_string()));
    assert!(installed.ok, "{}", installed.said);
    assert_eq!(
        installed.calls,
        format!("nix profile install github:cachix/devenv-nixpkgs/{REV}#devenv\n")
    );
}

/// An input that follows another is a path from the project through the inputs of each, and one
/// on that path may follow another again.
#[test]
fn a_nixpkgs_that_follows_another_input_is_found() {
    let mut lock = lock();
    lock["nodes"]["project"]["inputs"] =
        json!({"nixpkgs": ["shared", "nixpkgs"], "shared": "shared_2", "base": "base"});
    lock["nodes"]["shared_2"] = json!({"inputs": {"nixpkgs": ["base", "nixpkgs"]}});
    lock["nodes"]["base"] = json!({"inputs": {"nixpkgs": "nixpkgs_2"}});
    let installed = installs(Some(&lock.to_string()));
    assert!(installed.ok, "{}", installed.said);
    assert_eq!(
        installed.calls,
        format!("nix profile install github:cachix/devenv-nixpkgs/{REV}#devenv\n")
    );
}

#[test]
fn a_project_without_a_lock_gets_the_devenv_this_version_of_the_action_pins() {
    let own: Value =
        serde_json::from_str(&std::fs::read_to_string(root().join("devenv.lock")).unwrap())
            .unwrap();
    let rev = own["nodes"]["nixpkgs"]["locked"]["rev"].as_str().unwrap();
    let installed = installs(None);
    assert!(installed.ok, "{}", installed.said);
    assert_eq!(
        installed.calls,
        format!("nix profile install github:NixOS/nixpkgs/{rev}#devenv\n")
    );
}

/// A lock that names no one commit is an error of the project's to see, never a reason to take
/// the newest devenv or the action's own.
#[test]
fn a_lock_that_pins_no_commit_installs_nothing() {
    let mut wrong = vec![
        ("empty".to_string(), String::new()),
        ("a merge conflict".to_string(), "<<<<<<< HEAD".to_string()),
    ];
    for (at, value) in [
        ("/nodes/nixpkgs_2/locked/rev", json!("rolling")),
        ("/nodes/nixpkgs_2/locked/rev", json!("0123456789ab")),
        ("/nodes/nixpkgs_2/locked/rev", json!(format!("{REV}0"))),
        ("/nodes/nixpkgs_2/locked/rev", json!(format!("{REV}\n"))),
        ("/nodes/nixpkgs_2/locked/rev", Value::Null),
        ("/nodes/nixpkgs_2/locked/type", json!("git")),
        ("/nodes/nixpkgs_2/locked/host", json!("github.acme.test")),
        ("/nodes/nixpkgs_2/locked/owner", Value::Null),
        ("/nodes/nixpkgs_2/locked/owner", json!("")),
        ("/nodes/nixpkgs_2/locked/repo", json!("a/b")),
        ("/nodes/project/inputs", json!({})),
        ("/nodes/project/inputs/nixpkgs", json!("gone")),
        ("/nodes/project/inputs/nixpkgs", json!([])),
        ("/nodes/project/inputs/nixpkgs", json!(["gone", "nixpkgs"])),
        ("/nodes/project/inputs/nixpkgs", json!(["nixpkgs"])),
        ("/root", Value::Null),
    ] {
        let mut lock = lock();
        *lock.pointer_mut(at).unwrap() = value.clone();
        wrong.push((format!("{at} is {value}"), lock.to_string()));
    }
    for (what, lock) in wrong {
        let installed = installs(Some(&lock));
        assert!(!installed.ok, "{what}: {}", installed.calls);
        assert_eq!(installed.calls, "", "{what}");
        assert!(
            installed
                .said
                .contains("::error::devenv.lock pins no commit of a nixpkgs on GitHub"),
            "{what}: {}",
            installed.said
        );
        // A tarball or a channel has no commit to lock, however often it is updated.
        assert!(
            installed
                .said
                .contains("see above; mend the lock, or give a nixpkgs from elsewhere a github: URL in devenv.yaml and run devenv update"),
            "{what}: {}",
            installed.said
        );
    }
}

/// A link to a lock that is not there is a mistake of the project's, not a project without one.
#[test]
fn a_lock_that_links_nowhere_installs_nothing() {
    let installed = installs_in(
        |project| std::os::unix::fs::symlink("gone.lock", project.join("devenv.lock")).unwrap(),
        0,
    );
    assert!(!installed.ok, "{}", installed.calls);
    assert_eq!(installed.calls, "");
    assert!(installed.said.contains("::error::"), "{}", installed.said);
}

/// An old nixpkgs may hold no devenv, or one that no longer installs.
#[test]
fn a_devenv_that_does_not_install_fails_the_step_and_says_what_to_change() {
    let installed = installs_in(
        |project| std::fs::write(project.join("devenv.lock"), lock().to_string()).unwrap(),
        1,
    );
    assert!(!installed.ok);
    assert!(
        installed.said.contains(&format!(
            "::error::github:cachix/devenv-nixpkgs/{REV}#devenv did not install"
        )) && installed.said.contains(
            "pinned by devenv.lock, or by the action for a project without one; when that nixpkgs is at fault, run devenv update"
        ),
        "{}",
        installed.said
    );
}

/// The plan and the gate read only git, and a project without a devenv shell needs no Nix.
#[test]
fn only_a_job_that_runs_checks_in_a_devenv_shell_installs_nix() {
    let steps = steps();
    let nix: Vec<&Value> = steps
        .iter()
        .filter(|step| {
            let uses = step["uses"].as_str().unwrap_or_default();
            let run = step["run"].as_str().unwrap_or_default();
            uses.starts_with("cachix/") || run.contains("nix ")
        })
        .collect();
    assert_eq!(nix.len(), 3);
    for step in nix {
        assert_eq!(
            step["if"],
            "inputs.devenv == 'true' && inputs.plan != 'true' && inputs.gate != 'true'"
        );
    }
}
