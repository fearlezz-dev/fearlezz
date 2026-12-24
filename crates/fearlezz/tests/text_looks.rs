//! Text looks: a check's rendered text output (manifests, a plan, generated output it does not
//! commit) compared line by line with the same check run on the base commit, for a person to
//! review like a changed picture.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;
use serde_json::Value;

/// Renders one manifest per file in `src/`, as `kustomize build` or `flate` would.
const RENDER: &str = r#"set -e
mkdir -p "$FEARLEZZ_OUT/rendered"
for f in src/*; do
  name=$(basename "$f")
  printf 'kind: ConfigMap\nname: %s\ncolor: %s\n' "$name" "$(cat "$f")" > "$FEARLEZZ_OUT/rendered/$name.yaml"
done
"#;

fn config(texts: &str) -> String {
    format!(
        "\n[check.render]\nrun = \"sh render.sh\"\nstage = \"look\"\ninputs = [\"src/**\", \
         \"render.sh\"]\n{texts}\n"
    )
}

/// A repository whose `render` check writes a manifest per file in `src/`, on a branch that
/// changes `app` and adds `extra`.
fn repo() -> Repo {
    let repo = Repo::new(
        &config("texts = \"rendered/**/*.yaml\""),
        &[
            (".gitignore", ".runs/\n"),
            ("render.sh", RENDER),
            ("src/app", "red"),
            ("src/db", "white"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/blue");
    repo.write("src/app", "blue");
    repo.write("src/extra", "green");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    repo
}

#[test]
fn texts_are_compared_with_the_base_and_show_their_diff() {
    let repo = repo();
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look render: 1 changed, 1 new, 1 same"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("  app: 1 line added, 1 removed"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("    -color: red"), "{}", out.stdout);
    assert!(out.stdout.contains("    +color: blue"), "{}", out.stdout);
    assert!(out.stdout.contains("  extra: new"), "{}", out.stdout);
    // `fearlezz` names them too, with the files to open.
    let status = repo.fz(&[]);
    assert!(status.stdout.contains("+color: blue"), "{}", status.stdout);
    let after = status
        .lines()
        .iter()
        .find_map(|l| l.trim().strip_prefix("after: ").map(String::from))
        .unwrap_or_else(|| panic!("{}", status.stdout));
    assert!(
        std::fs::read_to_string(after)
            .unwrap()
            .contains("color: blue"),
        "{}",
        status.stdout
    );
}

#[test]
fn texts_can_be_listed_in_the_proof_jsonl() {
    let repo = Repo::new(
        &config(""),
        &[
            (
                "render.sh",
                "echo \"plan: $(cat src/app)\" > \"$FEARLEZZ_OUT/plan.txt\"\necho \
                 '{\"kind\":\"text\",\"file\":\"plan.txt\",\"id\":\"plan\"}' > \
                 \"$FEARLEZZ_OUT/proof.jsonl\"\n",
            ),
            ("src/app", "red"),
        ],
    );
    repo.branch("feat/blue");
    repo.write("src/app", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look render: 1 changed"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("+plan: blue"), "{}", out.stdout);
}

#[test]
fn ci_shows_changed_texts_in_the_job_summary_and_the_bundle() {
    let repo = repo();
    repo.commit("blue");
    let summary = repo.path(".runs/summary.md");
    let bundle = repo.path(".runs/proof");
    let out = repo.fz_env(
        &["run", "--ci", "--proof", bundle.to_str().unwrap()],
        &[("GITHUB_STEP_SUMMARY", summary.to_str().unwrap())],
    );
    assert!(out.ok, "{}", out.stdout);
    let text = std::fs::read_to_string(&summary).unwrap();
    assert!(text.contains("#### Changed looks"), "{text}");
    assert!(
        text.contains("- **app** changed: 1 line added, 1 removed"),
        "{text}"
    );
    assert!(text.contains("```diff"), "{text}");
    assert!(text.contains("+color: blue"), "{text}");

    let proof: Value =
        serde_json::from_str(&std::fs::read_to_string(bundle.join("proof.json")).unwrap()).unwrap();
    let items = proof["looks"][0]["items"].as_array().unwrap();
    let app = items.iter().find(|i| i["name"] == "app").unwrap();
    assert_eq!(app["kind"], "text", "{app:#}");
    // Kept as plain text, the one kind of text the proof host serves.
    let kept = std::path::Path::new(app["after"].as_str().unwrap());
    assert_eq!(kept.extension().unwrap(), "txt", "{app:#}");
    assert_eq!(app["change"], "changed", "{app:#}");
    // Its lines against the before, as the CLI compared them, for the proof host to show.
    assert_eq!(
        app["diff"],
        serde_json::json!([
            {"kind": "same", "text": "kind: ConfigMap"},
            {"kind": "same", "text": "name: app"},
            {"kind": "was", "text": "color: red"},
            {"kind": "now", "text": "color: blue"},
        ]),
        "{app:#}"
    );
    let extra = items.iter().find(|i| i["name"] == "extra").unwrap();
    assert!(extra.get("diff").is_none(), "{extra:#}");
    let after = bundle.join(app["after"].as_str().unwrap());
    assert!(
        std::fs::read_to_string(after)
            .unwrap()
            .contains("color: blue"),
        "{app:#}"
    );
}

#[test]
fn dropping_the_texts_glob_weakens_the_proof() {
    let repo = repo();
    repo.write(
        "fearlezz.toml",
        &format!(
            "{}\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
            config("")
        ),
    );
    repo.commit("no more texts");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("it no longer takes texts by rendered/**/*.yaml"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_long_changed_line_is_cut_where_it_is_shown() {
    let repo = repo();
    repo.write("src/app", &"b".repeat(1000));
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let line = out
        .lines()
        .into_iter()
        .find(|l| l.trim_start().starts_with("+color: bbb"))
        .unwrap_or_else(|| panic!("{}", out.stdout));
    assert!(line.len() < 400, "{line}");
    assert!(line.ends_with("more characters)"), "{line}");
}

/// Only the branch renders a text. Fresh runs make different looks of the same bytes.
fn storage_repo() -> Repo {
    let repo = Repo::new(
        &config("texts = \"*.yaml\""),
        &[(
            "render.sh",
            "if test -f src/app; then cp src/app \"$FEARLEZZ_OUT/app.yaml\"; fi\n",
        )],
    );
    repo.branch("feat/text");
    repo.write("src/app", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    repo
}

fn rendered(repo: &Repo, days: i64, fresh: bool) -> std::path::PathBuf {
    let now = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(days * 24);
    let mut args = vec!["run", "render"];
    if fresh {
        args.push("--fresh");
    }
    let out = repo.fz_env(&args, &[("FEARLEZZ_NOW", &now.to_string())]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    out.lines()
        .into_iter()
        .find_map(|line| {
            line.trim()
                .strip_prefix("after: ")
                .map(std::path::PathBuf::from)
        })
        .unwrap_or_else(|| panic!("{}", out.stdout))
}

fn original(repo: &Repo) -> std::path::PathBuf {
    std::fs::read_dir(repo.path(".git/fearlezz/results"))
        .unwrap()
        .flatten()
        .filter(|key| key.path().is_dir())
        .flat_map(|key| std::fs::read_dir(key.path()).unwrap().flatten())
        .map(|run| run.path().join("app.yaml"))
        .find(|path| path.is_file())
        .unwrap()
}

#[test]
fn saved_texts_are_independent_and_a_missing_copy_is_rebuilt_at_the_same_path() {
    use std::fs;
    let repo = storage_repo();
    let copy = rendered(&repo, 0, false);
    let source = original(&repo);
    fs::write(&copy, "pink").unwrap();
    assert_eq!(fs::read(&source).unwrap(), b"blue");
    fs::remove_file(&copy).unwrap();
    let status = repo.fz(&[]);
    assert!(
        status
            .stdout
            .contains("not compared with this base commit yet"),
        "{}",
        status.stdout
    );
    assert_eq!(rendered(&repo, 0, false), copy);
    fs::write(&source, "gold").unwrap();
    fs::remove_file(&source).unwrap();
    assert_eq!(fs::read(copy).unwrap(), b"blue");
}

#[test]
fn daily_cleanup_only_reclaims_old_complete_unreferenced_duplicate_looks() {
    use std::fs;
    let repo = storage_repo();
    let orphan = rendered(&repo, 0, true);
    let unique = rendered(&repo, 0, true);
    fs::write(&unique, "pink").unwrap(); // same length
    let partial = rendered(&repo, 0, true);
    fs::write(
        partial.ancestors().nth(2).unwrap().join("look.json.part"),
        "writing",
    )
    .unwrap();
    let elsewhere = rendered(&repo, 0, true);
    let unfinished = rendered(&repo, 0, true);
    let live = rendered(&repo, 0, true);
    assert_eq!(rendered(&repo, 2, false), live);
    assert!(orphan.exists(), "too young");

    // Another base of the retained run still points at an older comparison.
    let against = original(&repo).parent().unwrap().join("against");
    let other = against.join("older.json");
    fs::write(
        &other,
        serde_json::json!({"look":{"at":elsewhere.ancestors().nth(2).unwrap()}}).to_string(),
    )
    .unwrap();
    // No result JSON yet. Even that run's reference must survive.
    repo.write(
        ".git/fearlezz/results/in-progress/run/against/base.json",
        &serde_json::json!({"look":{"at":unfinished.ancestors().nth(2).unwrap()}}).to_string(),
    );

    // Another worktree is still publishing. It might name the orphan next.
    let lease = fs::File::open(repo.path(".git/fearlezz/results/.lock")).unwrap();
    lease.lock_shared().unwrap();
    rendered(&repo, 38, false);
    assert!(orphan.exists(), "a run still holds the store");
    drop(lease);

    let broken = against.join("broken.json");
    fs::write(&broken, "{").unwrap();
    rendered(&repo, 40, false);
    assert!(orphan.exists(), "could not read all references");
    fs::remove_file(broken).unwrap();
    rendered(&repo, 42, false);
    assert!(
        !orphan.ancestors().nth(2).unwrap().exists(),
        "old duplicate"
    );
    assert_eq!(fs::read(unique).unwrap(), b"pink");
    for kept in [partial, elsewhere, unfinished, live] {
        assert_eq!(
            fs::read(&kept).unwrap_or_else(|e| panic!("{}: {e}", kept.display())),
            b"blue"
        );
    }
}

#[test]
fn a_failed_rebuild_does_not_replace_an_existing_snapshot_or_publish_a_partial_look() {
    use std::fs;
    let repo = storage_repo();
    let copy = rendered(&repo, 0, false);
    let dir = copy.ancestors().nth(2).unwrap();
    let manifest = dir.join("look.json");
    fs::remove_file(&manifest).unwrap();
    fs::remove_file(original(&repo)).unwrap();
    let out = repo.fz(&["run", "render"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stderr.contains("look render failed"), "{}", out.stderr);
    assert!(!manifest.exists());
    assert_eq!(fs::read(&copy).unwrap(), b"blue");
    assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1);
}
