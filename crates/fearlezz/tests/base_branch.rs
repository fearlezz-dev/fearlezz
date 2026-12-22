//! Which branch a change is compared with: the one its base branch says, never one the change
//! names for itself.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Output, Repo};

const CHECK: &str = "[check.tests]\nrun = \"test ! -e broken\"\nstage = \"working\"\n";
const GUTTED: &str = "[check.tests]\nrun = \"echo fine\"\nstage = \"working\"\n";
const TUNED: &str = "\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n";

/// `fearlezz.toml` with `base` and `check`, as `Repo::new` writes it.
fn config(base: &str, check: &str) -> String {
    let base = match base {
        "" => String::new(),
        name => format!("base = \"{name}\"\n"),
    };
    format!("{base}{check}{TUNED}")
}

/// A repository whose `main` says `base`, on a branch whose one commit breaks the test, guts
/// the check that would see it and says `now`.
fn gutted(base: &str, now: &str) -> Repo {
    let repo = Repo::with_skill(&config(base, CHECK), &[("a.txt", "a\n")]);
    repo.branch("feat/x");
    gut(&repo, now);
    repo
}

fn gut(repo: &Repo, base: &str) {
    repo.write("broken", "");
    repo.write("fearlezz.toml", &config(base, GUTTED));
    repo.commit("feat: a change");
}

/// `run --ci` in the job of a pull request into `target`.
fn ci_into(repo: &Repo, target: &str) -> Output {
    let event = serde_json::json!({
        "pull_request": {
            "number": 7,
            "title": "feat: a change",
            "head": { "sha": repo.git(&["rev-parse", "HEAD"]).trim(), "ref": "feat/x" },
            "base": { "ref": target },
        },
        "repository": { "full_name": "owner/repo", "default_branch": "main" },
    });
    let file = repo.path(".git/event.json");
    std::fs::write(&file, event.to_string()).unwrap();
    repo.fz_env(
        &["run", "--ci"],
        &[
            ("GITHUB_EVENT_NAME", "pull_request"),
            ("GITHUB_EVENT_PATH", file.to_str().unwrap()),
        ],
    )
}

#[track_caller]
fn assert_caught(out: &Output, now: &str) {
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    for line in [
        "weakens tests: it runs another command".to_string(),
        format!("weakens base: it compares the change with another branch (main, now {now})"),
    ] {
        assert!(out.stdout.contains(&line), "{line}\n{}", out.stdout);
    }
    assert!(!out.stdout.contains(" 0 changed files"), "{}", out.stdout);
}

#[test]
fn a_change_that_names_itself_as_its_base_is_still_compared_with_the_base_branch() {
    // HEAD, a branch of its own at the same commit, and the branch it is on.
    for now in ["HEAD", "decoy", "feat/x"] {
        let repo = gutted("", now);
        repo.git(&["branch", "decoy"]);
        assert_caught(&repo.fz(&["run", "--ci"]), now);
        assert_caught(&ci_into(&repo, "main"), now);
    }
}

#[test]
fn a_local_piece_cannot_name_another_base_either() {
    let repo = gutted("", "");
    repo.write("proof/base.toml", "base = \"HEAD\"\n");
    repo.write(
        "fearlezz.toml",
        &format!("use = [\"./proof/base.toml\"]\n{}", config("", GUTTED)),
    );
    repo.commit("feat: a piece");
    assert_caught(&repo.fz(&["run", "--ci"]), "HEAD");
}

#[test]
fn the_final_stage_of_the_work_holds_a_change_of_base_too() {
    let repo = gutted("", "HEAD");
    let out = repo.fz(&["run", "--stage", "merge"]);
    assert_caught(&out, "HEAD");
    let see = repo.fz(&[]);
    assert!(!see.stdout.contains("ready to merge"), "{}", see.stdout);
}

#[test]
fn the_remotes_default_branch_says_the_base_when_nothing_is_called_main() {
    let repo = Repo::with_skill(&config("trunk", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["branch", "-m", "main", "trunk"]);
    repo.git(&["update-ref", "refs/remotes/origin/trunk", "trunk"]);
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/trunk",
    ]);
    repo.branch("feat/x");
    gut(&repo, "feat/x");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("(trunk, now feat/x)"), "{}", out.stdout);
}

#[test]
fn a_piece_the_base_branch_uses_can_say_the_base() {
    let repo = Repo::with_skill(
        &format!("use = [\"./proof/base.toml\"]\n{}", config("", CHECK)),
        &[("proof/base.toml", "base = \"develop\"\n")],
    );
    repo.git(&["branch", "develop"]);
    repo.branch("feat/x");
    repo.write("a.txt", "b\n");
    repo.commit("feat: a change");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

/// `develop` left `main` and says so; work on it goes into it, while `main` does not know yet.
fn develop() -> Repo {
    let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
    repo.branch("develop");
    repo.write("fearlezz.toml", &config("develop", CHECK));
    repo.commit("chore: the base is develop");
    for branch in ["main", "develop"] {
        repo.git(&[
            "update-ref",
            &format!("refs/remotes/origin/{branch}"),
            branch,
        ]);
    }
    repo.branch("feat/x");
    repo.write("a.txt", "b\n");
    repo.commit("feat: a change");
    repo
}

#[test]
fn a_pull_request_into_the_base_it_names_weakens_nothing() {
    let out = ci_into(&develop(), "develop");
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(" 1 changed files"), "{}", out.stdout);
}

#[test]
fn a_pull_request_that_moves_the_base_to_its_target_weakens_nothing() {
    let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["branch", "develop"]);
    repo.branch("feat/x");
    repo.write("fearlezz.toml", &config("develop", CHECK));
    repo.commit("chore: the base is develop");
    let out = ci_into(&repo, "develop");
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

#[test]
fn a_base_that_is_no_branch_is_an_error_where_no_base_branch_says_one() {
    let repo = Repo::with_skill(&config("HEAD", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["branch", "-m", "main", "work"]);
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stderr.contains("the base branch HEAD is not here"),
        "{}",
        out.stderr
    );
}

#[test]
fn work_on_a_branch_of_origin_that_names_itself_is_compared_with_it() {
    let out = develop().fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(" 1 changed files"), "{}", out.stdout);
}

/// `run --ci` on GitHub for `branch` and no pull request, a push or a run started by hand.
fn ci_for(repo: &Repo, branch: &str, protected: &str) -> Output {
    let git_ref = format!("refs/heads/{branch}");
    repo.fz_env(
        &["run", "--ci"],
        &[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_EVENT_NAME", "workflow_dispatch"),
            ("GITHUB_REF", &git_ref),
            ("GITHUB_REF_PROTECTED", protected),
        ],
    )
}

#[test]
fn on_github_only_a_protected_branch_may_name_itself() {
    let repo = develop();
    repo.git(&["switch", "-q", "develop"]);
    let out = ci_for(&repo, "develop", "true");
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);

    let repo = gutted("", "feat/x");
    repo.git(&["update-ref", "refs/remotes/origin/feat/x", "feat/x"]);
    assert_caught(&ci_for(&repo, "feat/x", "false"), "feat/x");
}

#[test]
fn a_merge_queue_names_the_target_too() {
    let repo = develop();
    let file = repo.path(".git/event.json");
    let event = serde_json::json!({"merge_group": {"base_ref": "refs/heads/develop"}});
    std::fs::write(&file, event.to_string()).unwrap();
    let out = repo.fz_env(
        &["run", "--ci"],
        &[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_EVENT_NAME", "merge_group"),
            ("GITHUB_EVENT_PATH", file.to_str().unwrap()),
        ],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

#[test]
fn a_target_the_checkout_lacks_is_an_error() {
    let shallow = gutted("", "");
    shallow.git(&["branch", "-D", "main"]);
    for (repo, target) in [(gutted("", ""), "release/1.x"), (shallow, "main")] {
        let out = ci_into(&repo, target);
        assert!(!out.ok, "{}", out.stdout);
        for line in [
            &format!("the base branch {target} is not here"),
            "fetch-depth: 0",
        ] {
            assert!(out.stderr.contains(line), "{line}: {}", out.stderr);
        }
    }
}

#[test]
fn a_config_that_does_not_load_on_the_base_branch_can_be_repaired_but_proves_nothing() {
    let repo = Repo::with_skill("base = \n", &[("a.txt", "a\n")]);
    repo.branch("fix/config");
    repo.write("fearlezz.toml", &config("", CHECK));
    repo.commit("fix: the config loads");
    let see = repo.fz(&[]);
    assert!(see.ok, "{}\n{}", see.stdout, see.stderr);
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
}

#[test]
fn a_change_can_name_the_first_base_where_there_is_no_main() {
    let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["branch", "-m", "main", "trunk"]);
    repo.git(&["update-ref", "refs/remotes/origin/trunk", "trunk"]);
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/trunk",
    ]);
    repo.branch("feat/x");
    repo.write("fearlezz.toml", &config("trunk", CHECK));
    repo.commit("chore: the base is trunk");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

/// The branch `release/1.x` of `origin`, named as base by `config` on it, and work on it.
fn maintained(config: &str, files: &[(&str, &str)]) -> Repo {
    let repo = Repo::with_skill(&self::config("", CHECK), &[("a.txt", "a\n")]);
    repo.branch("release/1.x");
    for (path, text) in files {
        repo.write(path, text);
    }
    repo.write("fearlezz.toml", config);
    repo.commit("chore: the base is release/1.x");
    for branch in ["main", "release/1.x"] {
        repo.git(&[
            "update-ref",
            &format!("refs/remotes/origin/{branch}"),
            branch,
        ]);
    }
    repo
}

#[test]
fn a_maintenance_branch_may_name_itself_as_the_branch_of_origin_or_through_a_piece() {
    let piece = [("proof/base.toml", "base = \"release/1.x\"\n")];
    let through = format!("use = [\"./proof/base.toml\"]\n{}", config("", CHECK));
    for repo in [
        maintained(&config("origin/release/1.x", CHECK), &[]),
        maintained(&through, &piece),
    ] {
        let pushed = ci_for(&repo, "release/1.x", "true");
        assert!(pushed.ok, "{}\n{}", pushed.stdout, pushed.stderr);
        repo.branch("fix/y");
        repo.write("a.txt", "b\n");
        repo.commit("feat: a change");
        for out in [repo.fz(&["run", "--ci"]), ci_into(&repo, "release/1.x")] {
            assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
            assert!(out.stdout.contains(" 1 changed files"), "{}", out.stdout);
        }
    }
}

#[test]
fn dropping_the_base_is_not_vouched_for_by_a_main_that_names_none() {
    let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    repo.branch("develop");
    repo.write("fearlezz.toml", &config("develop", CHECK));
    repo.commit("chore: the base is develop");
    repo.git(&["update-ref", "refs/remotes/origin/develop", "develop"]);
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/develop",
    ]);
    repo.branch("feat/x");
    gut(&repo, "");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("(develop, now main)"), "{}", out.stdout);
}

#[test]
fn a_pull_request_is_compared_with_its_target_where_no_main_and_no_config_names_a_base() {
    // The target has a config that names none, and no config at all.
    for with_config in [true, false] {
        let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
        if !with_config {
            repo.git(&["rm", "-q", "fearlezz.toml"]);
            repo.git(&["commit", "-q", "-m", "chore: no config"]);
        }
        repo.git(&["branch", "-m", "main", "trunk"]);
        repo.branch("feat/x");
        gut(&repo, "feat/x");
        let out = ci_into(&repo, "trunk");
        assert!(out.stdout.contains(" 2 changed files"), "{}", out.stdout);
        if with_config {
            assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
            assert!(
                out.stdout
                    .contains("weakens tests: it runs another command"),
                "{}",
                out.stdout
            );
        }
    }
}

#[test]
fn a_default_branch_the_checkout_lacks_is_an_error_not_leave_to_name_another() {
    let repo = gutted("", "feat/x");
    repo.git(&["branch", "-D", "main"]);
    let file = repo.path(".git/event.json");
    let event = serde_json::json!({"repository": {"default_branch": "main"}});
    std::fs::write(&file, event.to_string()).unwrap();
    let env = [
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_EVENT_NAME", "workflow_dispatch"),
        ("GITHUB_REF", "refs/heads/feat/x"),
        ("GITHUB_EVENT_PATH", file.to_str().unwrap()),
    ];
    let out = repo.fz_env(&["run", "--ci"], &env);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stderr.contains("the base branch main is not here"),
        "{}\n{}",
        out.stdout,
        out.stderr
    );
}

#[test]
fn a_maintenance_branch_github_does_not_protect_is_told_what_it_needs() {
    let repo = maintained(&config("release/1.x", CHECK), &[]);
    let out = ci_for(&repo, "release/1.x", "false");
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("note: a maintenance branch may name itself as base: in a pull request into it, in a run on that branch itself where GitHub protects it"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_base_branch_that_names_one_that_is_gone_can_be_repaired() {
    let repo = Repo::with_skill(&config("develop", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    repo.branch("fix/base");
    repo.write("fearlezz.toml", &config("main", CHECK));
    repo.commit("chore: the base is main");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(" 1 changed files"), "{}", out.stdout);
    // It is still held to that branch.
    gut(&repo, "main");
    let out = repo.fz(&["run", "--ci"]);
    assert!(
        out.stdout
            .contains("weakens tests: it runs another command"),
        "{}\n{}",
        out.stdout,
        out.stderr
    );
}

#[test]
fn a_branch_called_as_the_remotes_copy_is_not_taken_for_it() {
    let repo = Repo::with_skill(&config("origin/main", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    repo.branch("origin/main");
    gut(&repo, "origin/main");
    let out = ci_for(&repo, "origin/main", "false");
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(" 2 changed files"), "{}", out.stdout);
}

#[test]
fn the_remotes_copy_of_the_same_branch_is_no_other_base() {
    for (base, now) in [
        ("", "origin/main"),
        ("origin/main", "main"),
        ("main", "origin/main"),
    ] {
        let repo = Repo::with_skill(&config(base, CHECK), &[("a.txt", "a\n")]);
        repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
        repo.branch("feat/x");
        repo.write("fearlezz.toml", &config(now, CHECK));
        repo.commit("chore: say the base");
        for out in [
            repo.fz(&["run", "--ci"]),
            ci_into(&repo, "main"),
            ci_for(&repo, "feat/x", "false"),
        ] {
            assert!(out.ok, "{base} {now}: {}\n{}", out.stdout, out.stderr);
        }
    }
}

#[test]
fn a_default_branch_github_names_is_not_replaced_by_another_that_is_here() {
    let repo = gutted("", "");
    let file = repo.path(".git/event.json");
    let event = serde_json::json!({"repository": {"default_branch": "trunk"}});
    std::fs::write(&file, event.to_string()).unwrap();
    let out = repo.fz_env(
        &["run", "--ci"],
        &[
            ("GITHUB_ACTIONS", "true"),
            ("GITHUB_EVENT_NAME", "workflow_dispatch"),
            ("GITHUB_REF", "refs/heads/feat/x"),
            ("GITHUB_EVENT_PATH", file.to_str().unwrap()),
        ],
    );
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stderr.contains("the base branch trunk is not here"),
        "{}\n{}",
        out.stdout,
        out.stderr
    );
}

#[test]
fn where_the_default_branch_names_no_base_and_there_is_no_main_only_it_can_be_named() {
    let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["branch", "-m", "main", "trunk"]);
    repo.git(&["update-ref", "refs/remotes/origin/trunk", "trunk"]);
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/trunk",
    ]);
    repo.branch("feat/x");
    gut(&repo, "feat/x");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("(trunk, now feat/x)"), "{}", out.stdout);
}
