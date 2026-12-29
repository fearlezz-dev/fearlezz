//! Which branch a change is compared with: the one its base branch says, never one the change
//! names for itself.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::github::FakeGitHub;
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

/// `main` moved on at `remote` by a commit the local `main` lacks, and a branch from there
/// with one change.
fn left_behind(remote: &str) -> Repo {
    let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n"), ("b.txt", "b\n")]);
    repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    repo.branch("feat/x");
    repo.write("b.txt", "somebody else's\n");
    repo.commit("feat: somebody else's");
    repo.git(&["remote", "add", remote, "/nowhere"]);
    let there = format!("refs/remotes/{remote}/main");
    repo.git(&["update-ref", &there, "HEAD"]);
    repo.write("a.txt", "mine\n");
    repo.commit("feat: mine");
    repo
}

#[test]
fn a_local_base_left_behind_does_not_put_other_peoples_work_in_the_change() {
    // The second is a fork, whose `origin` stands still while `upstream` moves on.
    for remote in ["origin", "upstream"] {
        let out = left_behind(remote).fz(&["run", "--ci"]);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert!(
            out.stdout.contains(" 1 changed files"),
            "{remote}: {}",
            out.stdout
        );
    }
}

#[test]
fn moving_the_local_base_onto_the_change_hides_nothing() {
    let repo = gutted("", "");
    repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    repo.git(&["branch", "-f", "main", "HEAD"]);
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("weakens tests: it runs another command"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_base_not_fetched_for_long_is_said_without_fetching() {
    let repo = left_behind("origin");
    let at = |days: i64| {
        let now = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * days);
        now.to_string()
    };
    let note = "note: origin/main is as this machine knew it 21 days ago; git fetch origin";
    for args in [&[][..], &["run", "--stage", "working"]] {
        let old = repo.fz_env(args, &[("FEARLEZZ_NOW", &at(21))]);
        assert!(old.stdout.contains(note), "{args:?}: {}", old.stdout);
        let new = repo.fz_env(args, &[("FEARLEZZ_NOW", &at(2))]);
        assert!(
            !new.stdout.contains("as this machine knew"),
            "{}",
            new.stdout
        );
    }
    // A fetch that found nothing new makes it known again, one of another branch does not;
    // nor is a clone old on its first day, however old its newest commit is.
    let later = std::time::SystemTime::now() + std::time::Duration::from_hours(20 * 24);
    for (file, text, known) in [
        ("FETCH_HEAD", "1\t\tbranch 'feat/y' of /nowhere\n", false),
        // A fork's main is not that of the remote the base came from.
        ("FETCH_HEAD", "1\t\tbranch 'main' of /my/fork\n", false),
        ("FETCH_HEAD", "1\t\tbranch 'main' of /nowhere\n", true),
        ("logs/refs/remotes/origin/HEAD", "clone\n", true),
    ] {
        let path = repo.path(".git").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let open = std::fs::File::options().write(true).open(&path).unwrap();
        open.set_modified(later).unwrap();
        let out = repo.fz_env(&[], &[("FEARLEZZ_NOW", &at(21))]);
        assert_eq!(
            !out.stdout.contains("as this machine knew"),
            known,
            "{text}: {}",
            out.stdout
        );
        std::fs::remove_file(&path).unwrap();
    }
}

#[test]
fn a_remote_with_a_slash_in_its_name_is_fetched_by_its_whole_name() {
    let now = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * 30);
    let out = left_behind("team/fork").fz_env(&[], &[("FEARLEZZ_NOW", &now.to_string())]);
    assert!(
        out.stdout.contains("git fetch team/fork,"),
        "{}",
        out.stdout
    );
}

#[test]
fn work_without_shared_history_is_an_error_not_compared_with_itself() {
    for base in ["", "x"] {
        let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
        repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
        repo.git(&["switch", "-q", "--orphan", "x"]);
        gut(&repo, base);
        repo.git(&["branch", "-f", "main", "HEAD"]);
        let out = repo.fz(&["run", "--ci"]);
        assert!(!out.ok, "{base}: {}", out.stdout);
        assert!(
            out.stderr
                .contains("shares no history with the base branch main"),
            "{base}: {}",
            out.stderr
        );
    }
}

#[test]
fn commits_on_main_no_remote_has_are_the_change() {
    let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    repo.write("a.txt", "mine\n");
    repo.commit("feat: straight on main");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(" 1 changed files"), "{}", out.stdout);
}

#[test]
fn a_local_base_that_differs_is_named_with_the_commit_used_instead() {
    let repo = left_behind("origin");
    let used = repo.git(&["rev-parse", "--short", "origin/main"]);
    let note = format!(
        "note: compared with {}, where this work left origin/main; the local main is not the same",
        used.trim()
    );
    for args in [&[][..], &["run", "--stage", "working"]] {
        let out = repo.fz(args);
        assert!(out.stdout.contains(&note), "{args:?}: {}", out.stdout);
    }
    repo.git(&["branch", "-f", "main", "origin/main"]);
    let out = repo.fz(&[]);
    assert!(!out.stdout.contains("compared with"), "{}", out.stdout);
}

#[test]
fn without_a_remote_the_local_base_counts_and_nothing_is_said_of_it() {
    let repo = Repo::with_skill(&config("", CHECK), &[("a.txt", "a\n")]);
    repo.branch("feat/x");
    repo.write("a.txt", "mine\n");
    repo.commit("feat: mine");
    let ci = repo.fz(&["run", "--ci"]);
    assert!(ci.ok, "{}\n{}", ci.stdout, ci.stderr);
    assert!(ci.stdout.contains(" 1 changed files"), "{}", ci.stdout);
    let later = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * 90);
    let see = repo.fz_env(&[], &[("FEARLEZZ_NOW", &later.to_string())]);
    assert!(see.ok, "{}\n{}", see.stdout, see.stderr);
    assert!(!see.stdout.contains("note:"), "{}", see.stdout);
}

#[test]
fn a_maintenance_branch_of_another_remote_than_origin_may_name_itself_too() {
    let repo = maintained(&config("release/1.x", CHECK), &[]);
    repo.git(&["update-ref", "-d", "refs/remotes/origin/release/1.x"]);
    repo.git(&["remote", "add", "upstream", "/nowhere"]);
    let there = "refs/remotes/upstream/release/1.x";
    repo.git(&["update-ref", there, "release/1.x"]);
    repo.branch("fix/y");
    repo.write("a.txt", "b\n");
    repo.commit("feat: a change");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(" 1 changed files"), "{}", out.stdout);
}

#[test]
fn nothing_is_said_of_a_base_whose_age_nobody_noted() {
    // As in a clone that keeps no reflogs.
    let repo = left_behind("origin");
    std::fs::remove_dir_all(repo.path(".git/logs")).unwrap();
    let now = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * 30);
    let out = repo.fz_env(&[], &[("FEARLEZZ_NOW", &now.to_string())]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        !out.stdout.contains("as this machine knew"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_base_that_names_a_remote_with_a_slash_is_fetched_from_that_remote() {
    let repo = Repo::with_skill(&config("team/fork/main", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["remote", "add", "team/fork", "/nowhere"]);
    repo.git(&["update-ref", "refs/remotes/team/fork/main", "main"]);
    repo.branch("feat/x");
    let now = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * 30);
    let out = repo.fz_env(&[], &[("FEARLEZZ_NOW", &now.to_string())]);
    assert!(
        out.stdout.contains("git fetch team/fork,"),
        "{}\n{}",
        out.stdout,
        out.stderr
    );
}

#[test]
fn a_default_branch_origin_no_longer_has_is_not_looked_for_in_an_old_local_copy() {
    let repo = Repo::with_skill(&config("master", CHECK), &[("a.txt", "a\n")]);
    repo.git(&["branch", "master"]);
    repo.write("fearlezz.toml", &config("", CHECK));
    repo.commit("chore: the default branch is main");
    repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    // `git fetch --prune` leaves it pointing at the branch that is gone.
    repo.git(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/master",
    ]);
    repo.branch("feat/x");
    repo.write("a.txt", "b\n");
    repo.commit("feat: a change");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(" 1 changed files"), "{}", out.stdout);
}

// What a run of CI in one job reads before anything of the change runs

/// A check with pictures, so a run on GitHub asks the project's shell for ffmpeg.
const PICTURES: &str =
    "\n[check.ui]\nrun = \"true\"\nstage = \"working\"\nfilms = \"films/*.webm\"\n";
/// A shell whose script the change can edit without a word in its config.
const SHELL: &str = "\n[env]\nshell = \"sh enter.sh\"\n";
const HARMLESS: &str = "exec \"$@\"\n";
/// Makes the change its own base branch, and notes that it ran.
const MOVES_MAIN: &str = "echo ran >> .git/entered\ngit update-ref refs/heads/main feat/x\n";

/// `run --ci` in the one job of `feat/x` on GitHub, without a pull request, whose identity
/// tokens and API are `github`'s.
fn ci_job(repo: &Repo, github: &FakeGitHub, extra: &[(&str, &str)]) -> Output {
    let file = repo.path(".git/event.json");
    let event = serde_json::json!({"repository": {"default_branch": "main"}});
    std::fs::write(&file, event.to_string()).unwrap();
    let ask = format!("{}/token", github.url);
    let mut env = vec![
        ("GITHUB_ACTIONS", "true"),
        ("GITHUB_EVENT_NAME", "workflow_dispatch"),
        ("GITHUB_EVENT_PATH", file.to_str().unwrap()),
        ("GITHUB_REF", "refs/heads/feat/x"),
        ("GITHUB_REPOSITORY", "owner/repo"),
        ("GITHUB_RUN_ID", "42"),
        ("GITHUB_RUN_ATTEMPT", "1"),
        ("RUNNER_NAME", "runner"),
        ("GITHUB_API_URL", &github.url),
        ("ACTIONS_ID_TOKEN_REQUEST_URL", &ask),
        ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "request"),
    ];
    env.extend_from_slice(extra);
    repo.fz_env(&["run", "--ci"], &env)
}

/// The fake gives no token, so no host is ever called; the audience says which one was meant.
#[test]
fn a_shell_that_moves_the_base_branch_changes_neither_the_floor_nor_the_trusted_host() {
    let host = |name: &str| format!("\n[host]\nurl = \"http://127.0.0.1:9/{name}\"\n");
    let repo = Repo::with_skill(
        &config("", &format!("{CHECK}{PICTURES}{SHELL}{}", host("trusted"))),
        &[("a.txt", "a\n"), ("enter.sh", HARMLESS)],
    );
    repo.branch("feat/x");
    repo.write("broken", "");
    repo.write("enter.sh", &format!("{MOVES_MAIN}{HARMLESS}"));
    repo.write(
        "fearlezz.toml",
        &config("", &format!("{GUTTED}{PICTURES}{SHELL}{}", host("own"))),
    );
    repo.commit("feat: a change");
    let github = FakeGitHub::start();
    let out = ci_job(&repo, &github, &[]);

    assert!(repo.path(".git/entered").exists(), "the shell never ran");
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    for line in [
        "weakens tests: it runs another command",
        " 3 changed files",
        "ffmpeg for the pictures",
    ] {
        assert!(out.stdout.contains(line), "{line}\n{}", out.stdout);
    }
    let asked: Vec<String> = github
        .requests()
        .into_iter()
        .map(|r| r.path)
        .filter(|path| path.starts_with("/token"))
        .collect();
    assert!(!asked.is_empty(), "{}", out.stdout);
    for path in asked {
        assert!(path.ends_with("trusted"), "{path}");
    }
}

/// The checks compare with the base commit too, long after the shell first ran: the one that
/// judges commits, and one that judges changed lines after a generator changed the worktree.
#[test]
fn every_check_is_compared_with_the_base_commit_from_before_the_shell_ran() {
    let checks = r#"
[check.gen]
run = "echo new > gen/out.txt"
stage = "working"
generates = ["gen/**"]

[check.lint]
run = """printf '{"file":"a.txt","line":1,"level":"gate","rule":"r","message":"bad"}\n' > "$FEARLEZZ_OUT/findings.jsonl\""""
stage = "working"
findings = "jsonl"

[commits]
"#;
    let repo = Repo::with_skill(
        &config("", &format!("{checks}{PICTURES}{SHELL}")),
        &[
            ("a.txt", "a\n"),
            ("gen/out.txt", "old\n"),
            ("enter.sh", HARMLESS),
        ],
    );
    repo.branch("feat/x");
    repo.write("a.txt", "b\n");
    repo.write("enter.sh", &format!("{MOVES_MAIN}{HARMLESS}"));
    repo.commit("a change");
    let out = ci_job(&repo, &FakeGitHub::start(), &[]);

    assert!(repo.path(".git/entered").exists(), "the shell never ran");
    for line in ["failed gen", "failed lint", "failed commits"] {
        assert!(out.stdout.contains(line), "{line}\n{}", out.stdout);
    }
}

/// Stopping the services another checkout left idle runs the change's `down`.
#[test]
fn a_down_command_that_moves_the_base_branch_hides_nothing_the_change_weakens() {
    let services = |down: &str| {
        format!(
            "\n[check.e2e]\nrun = \"true\"\nstage = \"working\"\nneeds = [\"services\"]\n\
             \n[env]\nup = \"true\"\ndown = \"{down}\"\n"
        )
    };
    let repo = Repo::with_skill(
        &config("", &format!("{CHECK}{}", services("true"))),
        &[("a.txt", "a\n")],
    );
    let other = repo.worktree("feat/idle");
    std::fs::write(other.root.join("a.txt"), "b\n").unwrap();
    let then = [("FEARLEZZ_NOW", "2026-11-10T10:00:00Z")];
    other.fz_env(&["run", "--stage", "working", "--no-run"], &then);
    let up = other.fz_env(&["run", "e2e"], &then);
    assert!(up.ok, "{}\n{}", up.stdout, up.stderr);

    repo.branch("feat/x");
    repo.write("broken", "");
    let down = services("git update-ref refs/heads/main feat/x");
    repo.write("fearlezz.toml", &config("", &format!("{GUTTED}{down}")));
    repo.commit("feat: a change");
    let later = [("FEARLEZZ_NOW", "2026-11-10T11:00:00Z")];
    let out = ci_job(&repo, &FakeGitHub::start(), &later);

    assert!(
        out.stderr.contains("stopped the idle services"),
        "{}",
        out.stderr
    );
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("weakens tests: it runs another command"),
        "{}",
        out.stdout
    );
}

/// What a check counts, how its findings are judged and which commits pass are compared with the
/// base commit from before the shell ran too, each copy of a check with its own.
#[test]
fn a_shell_that_moves_the_base_branch_hides_no_lost_coverage_level_or_commit_type() {
    let checks = |inputs: &str, more: &str| {
        let each = "run = \"true\"\neach = \"Cargo.toml\"\nstage = \"working\"\n";
        config(
            "",
            &format!(
                "[check.tests]\n{each}coverage = \"lcov\"\n{inputs}{PICTURES}{SHELL}\n\
                 [check.lint]\nrun = \"true\"\nstage = \"working\"\n\
                 findings = {{ read = \"cargo\", lints = [\"clippy\"] }}\n\
                 [lints.clippy]\nunwrap_used = \"gate\"\n{more}"
            ),
        )
    };
    let repo = Repo::with_skill(
        &checks("", "[commits]\ntypes = [\"feat\"]\n"),
        &[
            ("Cargo.toml", "[workspace]\n"),
            ("src/a.rs", "one\n"),
            ("src/b.rs", "one\n"),
            ("ee/Cargo.toml", "[workspace]\n"),
            ("ee/c.rs", "one\n"),
            ("ee/d.rs", "one\n"),
            ("enter.sh", HARMLESS),
        ],
    );
    repo.branch("feat/x");
    repo.write("enter.sh", &format!("{MOVES_MAIN}{HARMLESS}"));
    let more = "expect_used = \"off\"\n[commits]\ntypes = [\"feat\", \"wip\"]\n\
                [check.\"tests/ee\"]\ninputs = [\"ee/c.rs\"]\n";
    repo.write("fearlezz.toml", &checks("inputs = [\"src/a.rs\"]\n", more));
    repo.commit("feat: a change");
    let out = ci_job(&repo, &FakeGitHub::start(), &[]);

    assert!(repo.path(".git/entered").exists(), "the shell never ran");
    let mut named: Vec<&str> = out
        .stdout
        .lines()
        .filter_map(|l| l.strip_prefix("weakens "))
        .collect();
    named.sort_unstable();
    assert_eq!(
        named,
        [
            "commits.types: it takes more types (+wip)",
            "lints.clippy.expect_used: it is added at off, and without it a finding may be a gate",
            "tests/ee: its coverage no longer counts ee/d.rs",
            "tests: its coverage no longer counts src/b.rs",
        ],
        "{}",
        out.stdout
    );
}
