//! Releases: `[release.<place>]` names a place a release goes to. Its dry run is a check
//! before merge; `fearlezz run --release` publishes to each place that does not have the
//! version yet, and waits until the place shows it.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;
use common::registry::FakeRegistry;
use sha2::Digest as _;

const CARGO: &str = "[package]\nname = \"widget\"\nversion = \"1.2.0\"\nedition = \"2024\"\n";

/// The line crates.io's sparse index holds for widget 1.2.0, at its path.
const INDEX_PATH: &str = "wi/dg/widget";
const INDEX_LINE: &str = "{\"name\":\"widget\",\"vers\":\"1.2.0\",\"deps\":[]}";

/// A crates place on the fake registry whose publish runs `publish`.
fn crates_place(reg: &FakeRegistry, publish: &str) -> String {
    format!(
        "[release.crates]\npublish = '''{publish}'''\nlanded = {{ read = \"crates\", url = \"{}\" }}\nwait = 2\n",
        reg.url
    )
}

/// A publish command that makes widget 1.2.0 appear on the fake registry and counts its runs.
fn publish_to(reg: &FakeRegistry) -> String {
    let file = reg.dir.join(INDEX_PATH);
    format!(
        "echo run >> .publishes; mkdir -p '{}' && echo '{INDEX_LINE}' >> '{}'",
        file.parent().unwrap().display(),
        file.display()
    )
}

fn publishes(repo: &Repo) -> usize {
    std::fs::read_to_string(repo.path(".publishes")).map_or(0, |s| s.lines().count())
}

/// The checks Fearlezz knows, as its error for an unknown check lists them.
fn checks(repo: &Repo) -> String {
    let out = repo.fz(&["run", "no-such-check"]);
    assert!(!out.ok);
    out.stderr
        .split("checks are ")
        .nth(1)
        .unwrap_or_else(|| panic!("{}", out.stderr))
        .trim()
        .to_string()
}

#[test]
fn a_place_with_a_dry_run_brings_a_check_at_the_last_stage() {
    let repo = Repo::new(
        "[release.crates]\ndry = \"echo dry\"\npublish = \"false\"\nlanded = \"false\"\nversion = \"Cargo.toml\"\n",
        &[("Cargo.toml", CARGO)],
    );
    assert_eq!(checks(&repo), "release/crates");
    repo.branch("feat/x");
    repo.write("Cargo.toml", &CARGO.replace("1.2.0", "1.3.0"));
    let plan = repo.fz(&["--plan"]);
    assert!(plan.ok, "{}", plan.stderr);
    let merge = plan.stdout.split("merge").nth(1).unwrap_or_default();
    assert!(merge.contains("release/crates"), "{}", plan.stdout);
}

#[test]
fn dropping_a_dry_run_weakens_the_proof() {
    let repo = Repo::new(
        "[release.crates]\ndry = \"echo dry\"\npublish = \"false\"\nlanded = \"false\"\nversion = \"Cargo.toml\"\n",
        &[("Cargo.toml", CARGO)],
    );
    repo.branch("feat/x");
    repo.write(
        "fearlezz.toml",
        "[release.crates]\npublish = \"false\"\nlanded = \"false\"\nversion = \"Cargo.toml\"\n\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
    );
    repo.commit("drop the dry run");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("weakens") && out.stdout.contains("release/crates"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_release_publishes_what_has_not_landed_and_waits_until_it_has() {
    let reg = FakeRegistry::start();
    let repo = Repo::new(
        &crates_place(&reg, &publish_to(&reg)),
        &[("Cargo.toml", CARGO), (".gitignore", ".publishes\n")],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("crates: publishing widget 1.2.0"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("crates: widget 1.2.0 landed"),
        "{}",
        out.stdout
    );
    assert_eq!(out.last_line(), "next: every place has its release");
    assert_eq!(publishes(&repo), 1);

    // Run again, as after a half done release: a place that has it is skipped.
    let again = repo.fz(&["run", "--release"]);
    assert!(again.ok, "{}\n{}", again.stdout, again.stderr);
    assert!(
        again
            .stdout
            .contains("crates: widget 1.2.0 is already there"),
        "{}",
        again.stdout
    );
    assert_eq!(publishes(&repo), 1);
}

#[test]
fn a_place_that_never_shows_the_version_fails_the_release() {
    let reg = FakeRegistry::start();
    let repo = Repo::new(&crates_place(&reg, "true"), &[("Cargo.toml", CARGO)]);
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("crates: widget 1.2.0 did not land within 2 s"),
        "{}",
        out.stdout
    );
    assert!(
        out.last_line().contains("fearlezz run --release"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_failed_publish_leaves_the_other_places_to_go() {
    let reg = FakeRegistry::start();
    let config = format!(
        "{}\n[release.other]\npublish = \"exit 3\"\nlanded = \"false\"\nversion = \"Cargo.toml\"\n",
        crates_place(&reg, &publish_to(&reg))
    );
    let repo = Repo::new(
        &config,
        &[("Cargo.toml", CARGO), (".gitignore", ".publishes\n")],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("crates: widget 1.2.0 landed"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("other: publish ended with exit code 3"),
        "{}",
        out.stdout
    );
}

#[test]
fn publish_sees_only_its_env_and_the_version() {
    let config = "[release.shop]\npublish = 'echo \"token=$SHOP_TOKEN other=$OTHER version=$FEARLEZZ_VERSION\" > .published'\nlanded = \"test -f .published\"\nenv = [\"SHOP_TOKEN\"]\nversion = \"package.json\"\n";
    let repo = Repo::new(
        config,
        &[
            (
                "package.json",
                "{\"name\": \"widget\", \"version\": \"0.9.1\"}\n",
            ),
            (".gitignore", ".published\n"),
        ],
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[("SHOP_TOKEN", "s3cret"), ("OTHER", "leak")],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(
        std::fs::read_to_string(repo.path(".published")).unwrap(),
        "token=s3cret other= version=0.9.1\n"
    );
    assert!(!out.stdout.contains("s3cret"), "{}", out.stdout);
}

#[test]
fn what_publish_prints_hides_its_secrets_and_shows_its_env() {
    let config = "[release.shop]\npublish = 'echo \"publishing with $SHOP_TOKEN to $SHOP_REGION\"; echo \"again $SHOP_TOKEN\" >&2; touch .published'\nlanded = \"test -f .published\"\nenv = [\"SHOP_REGION\"]\nsecrets = [\"SHOP_TOKEN\"]\nversion = \"package.json\"\n";
    let repo = Repo::new(
        config,
        &[
            (
                "package.json",
                "{\"name\": \"widget\", \"version\": \"0.9.1\"}\n",
            ),
            (".gitignore", ".published\n"),
        ],
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[("SHOP_TOKEN", "s3cret-token"), ("SHOP_REGION", "eu-west-1")],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let all = format!("{}{}", out.stdout, out.stderr);
    assert!(!all.contains("s3cret-token"), "{all}");
    assert!(all.contains("publishing with *** to eu-west-1"), "{all}");
    assert!(all.contains("again ***"), "{all}");
}

#[test]
fn a_secret_nobody_gives_leaves_the_publish_to_its_own_login() {
    // Neither Fearlezz's env nor SecretSpec gives the token: the tool logs in its own way.
    let config = "[release.shop]\npublish = 'test -z \"$SHOP_TOKEN\" && touch .published'\nlanded = \"test -f .published\"\nsecrets = [\"SHOP_TOKEN\"]\nversion = \"package.json\"\n";
    let repo = Repo::new(
        config,
        &[
            (
                "package.json",
                "{\"name\": \"widget\", \"version\": \"0.9.1\"}\n",
            ),
            (".gitignore", ".published\n"),
        ],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(repo.path(".published").exists());
    // A rerun finds it landed, still without the token.
    let again = repo.fz(&["run", "--release"]);
    assert!(again.ok, "{}\n{}", again.stdout, again.stderr);
    assert!(
        again.stdout.contains("is already there"),
        "{}",
        again.stdout
    );
}

#[test]
fn a_dry_run_sees_neither_the_env_nor_the_secrets_of_its_place() {
    let config = "[release.shop]\ndry = 'test -z \"$SHOP_REGION\" && test -z \"$SHOP_TOKEN\"'\npublish = \"false\"\nlanded = \"false\"\nenv = [\"SHOP_REGION\"]\nsecrets = [\"SHOP_TOKEN\"]\nversion = \"package.json\"\n";
    let repo = Repo::new(
        config,
        &[(
            "package.json",
            "{\"name\": \"widget\", \"version\": \"0.9.1\"}\n",
        )],
    );
    let out = repo.fz_env(
        &["run", "release/shop"],
        &[("SHOP_TOKEN", "s3cret-token"), ("SHOP_REGION", "eu-west-1")],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

#[test]
fn a_publish_prompt_without_a_newline_shows_while_it_waits() {
    // The publish prints a question and waits for its answer: the question must show before.
    let config = "[release.shop]\npublish = 'printf \"Enter OTP: \"; while ! test -f .answered; do sleep 0.1; done; touch .published'\nlanded = \"test -f .published\"\nenv = [\"SHOP_TOKEN\"]\nversion = \"package.json\"\n";
    let repo = Repo::new(
        config,
        &[
            (
                "package.json",
                "{\"name\": \"widget\", \"version\": \"0.9.1\"}\n",
            ),
            (".gitignore", ".published\n.answered\n"),
        ],
    );
    let mut cmd = std::process::Command::new(assert_cmd::cargo::cargo_bin!("fearlezz"));
    cmd.args(["run", "--release"])
        .current_dir(repo.path(""))
        .env("XDG_CACHE_HOME", &repo.cache)
        .env("XDG_CONFIG_HOME", common::no_config())
        .env("SHOP_TOKEN", "s3cret-token")
        .env_remove("CI")
        .env_remove("FEARLEZZ_JOURNAL")
        .stdout(std::process::Stdio::piped());
    for name in common::ACTIONS_ENV {
        cmd.env_remove(name);
    }
    let mut child = cmd.spawn().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    // Answers once the question shows; a publish whose question never shows waits until its
    // release gives up, and the test fails on what it printed.
    let answered = repo.path(".answered");
    let reader = std::thread::spawn(move || {
        use std::io::Read as _;
        let (mut seen, mut buf) = (Vec::new(), [0u8; 256]);
        while let Ok(n @ 1..) = stdout.read(&mut buf) {
            seen.extend_from_slice(&buf[..n]);
            if String::from_utf8_lossy(&seen).contains("Enter OTP: ") {
                std::fs::write(&answered, "").unwrap();
            }
        }
        String::from_utf8_lossy(&seen).into_owned()
    });
    let killer = {
        let id = child.id();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(20));
            drop(
                std::process::Command::new("kill")
                    .arg(id.to_string())
                    .status(),
            );
        })
    };
    let status = child.wait().unwrap();
    drop(killer);
    let out = reader.join().unwrap();
    assert!(status.success(), "{out}");
}

#[test]
fn the_npm_reader_asks_the_registry_for_a_scoped_package() {
    let reg = FakeRegistry::start();
    // The scope's slash goes encoded, as the registry takes it.
    reg.put(
        "@acme%2fwidget",
        "{\"name\": \"@acme/widget\", \"versions\": {\"1.0.0\": {}, \"2.0.0\": {}}}",
    );
    let config = format!(
        "[release.npm]\npublish = \"false\"\nlanded = {{ read = \"npm\", url = \"{}\" }}\n",
        reg.url
    );
    let repo = Repo::new(
        &config,
        &[(
            "package.json",
            "{\"name\": \"@acme/widget\", \"version\": \"2.0.0\"}\n",
        )],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("npm: @acme/widget 2.0.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn the_pub_reader_asks_pub_dev_for_the_version() {
    let reg = FakeRegistry::start();
    reg.put("api/packages/widget/versions/0.3.0+1", "{}");
    let config = format!(
        "[release.pub]\npublish = \"false\"\nlanded = {{ read = \"pub\", url = \"{}\" }}\n",
        reg.url
    );
    let repo = Repo::new(
        &config,
        &[(
            "pubspec.yaml",
            "name: widget\ndescription: A widget.\nversion: 0.3.0+1\n",
        )],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("pub: widget 0.3.0+1 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_package_in_a_folder_reads_its_own_manifest() {
    let reg = FakeRegistry::start();
    reg.put(INDEX_PATH, INDEX_LINE);
    let config = format!(
        "[release.crates]\ndir = \"crates/widget\"\npublish = \"false\"\nlanded = {{ read = \"crates\", url = \"{}\" }}\n",
        reg.url
    );
    let repo = Repo::new(&config, &[("crates/widget/Cargo.toml", CARGO)]);
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("crates: widget 1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_workspace_version_is_read_from_the_workspace() {
    let reg = FakeRegistry::start();
    reg.put(INDEX_PATH, INDEX_LINE);
    let config = format!(
        "[release.crates]\ndir = \"crates/widget\"\npublish = \"false\"\nlanded = {{ read = \"crates\", url = \"{}\" }}\n",
        reg.url
    );
    let repo = Repo::new(
        &config,
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"1.2.0\"\n",
            ),
            (
                "crates/widget/Cargo.toml",
                "[package]\nname = \"widget\"\nversion.workspace = true\n",
            ),
        ],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("crates: widget 1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

fn sha256(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

/// A GitHub release of widget's tag v1.2.0 on the fake API, with assets of these names and
/// digests.
fn github_release(assets: &[(&str, &str)]) -> String {
    let assets: Vec<String> = assets
        .iter()
        .map(|(name, digest)| format!("{{\"name\": \"{name}\", \"digest\": \"sha256:{digest}\"}}"))
        .collect();
    format!(
        "{{\"tag_name\": \"v1.2.0\", \"assets\": [{}]}}",
        assets.join(", ")
    )
}

const RELEASE_PATH: &str = "repos/acme/widget/releases/tags/v1.2.0";

fn github_place(reg: &FakeRegistry, publish: &str) -> String {
    format!(
        "[release.github]\nversion = \"Cargo.toml\"\nfiles = [\"dist/*.tar.gz\"]\npublish = '''{publish}'''\nlanded = {{ read = \"github\", url = \"{}\" }}\nwait = 2\n",
        reg.url
    )
}

#[test]
fn a_github_release_has_landed_when_every_file_is_there_with_its_digest() {
    let reg = FakeRegistry::start();
    let tar = "the binary";
    reg.put(
        RELEASE_PATH,
        &github_release(&[("widget.tar.gz", &sha256(tar.as_bytes()))]),
    );
    let repo = Repo::new(
        &github_place(&reg, "false"),
        &[("Cargo.toml", CARGO), ("dist/widget.tar.gz", tar)],
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[("GITHUB_REPOSITORY", "acme/widget")],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("github: widget v1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_github_token_secretspec_gives_reaches_the_landed_reader() {
    let reg = FakeRegistry::start();
    let tar = "the binary";
    reg.put(
        RELEASE_PATH,
        &github_release(&[("widget.tar.gz", &sha256(tar.as_bytes()))]),
    );
    reg.put(&format!("{RELEASE_PATH}.auth"), "Bearer gh-from-secretspec");
    let config = format!("{}secrets = [\"GH_TOKEN\"]\n", github_place(&reg, "false"));
    let repo = Repo::new(
        &config,
        &[
            ("Cargo.toml", CARGO),
            ("dist/widget.tar.gz", tar),
            (
                "secretspec.toml",
                "[project]\nname = \"widget\"\nrevision = \"1.0\"\n\n[profiles.default]\nGH_TOKEN = { description = \"releases\", required = true }\n",
            ),
            (".env", "GH_TOKEN=gh-from-secretspec\n"),
            (".gitignore", ".env\n"),
        ],
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[
            ("GITHUB_REPOSITORY", "acme/widget"),
            ("SECRETSPEC_PROVIDER", "dotenv"),
        ],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("github: widget v1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_secret_secretspec_fails_to_give_is_said_and_the_publish_runs_without_it() {
    let config = "[release.shop]\npublish = 'touch .published'\nlanded = \"test -f .published\"\nsecrets = [\"SHOP_TOKEN\"]\nversion = \"package.json\"\n";
    let repo = Repo::new(
        config,
        &[
            (
                "package.json",
                "{\"name\": \"widget\", \"version\": \"0.9.1\"}\n",
            ),
            (
                "secretspec.toml",
                "[project]\nname = \"widget\"\nrevision = \"1.0\"\n\n[profiles.default]\nSHOP_TOKEN = { description = \"the shop\", required = true }\n",
            ),
            (".gitignore", ".published\n"),
        ],
    );
    let out = repo.fz_env(&["run", "--release"], &[("SECRETSPEC_PROVIDER", "env")]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("SHOP_TOKEN not given, so its tool uses its own login"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_github_file_with_other_bytes_is_published_again_with_its_path_whole() {
    let reg = FakeRegistry::start();
    let tar = "the binary";
    reg.put(
        RELEASE_PATH,
        &github_release(&[("my widget.tar.gz", &sha256(b"an old build"))]),
    );
    let good = reg.dir.join("good.json");
    std::fs::write(
        &good,
        github_release(&[("my widget.tar.gz", &sha256(tar.as_bytes()))]),
    )
    .unwrap();
    let publish = format!(
        "printf '%s\\n' \"$FEARLEZZ_TAG\" \"$@\" > .uploaded && cp '{}' '{}'",
        good.display(),
        reg.dir.join(RELEASE_PATH).display()
    );
    let repo = Repo::new(
        &github_place(&reg, &publish),
        &[
            ("Cargo.toml", CARGO),
            // A space in a file name reaches the command whole.
            ("dist/my widget.tar.gz", tar),
            (".gitignore", ".uploaded\n"),
        ],
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[("GITHUB_REPOSITORY", "acme/widget")],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("github: widget v1.2.0 landed"),
        "{}",
        out.stdout
    );
    assert_eq!(
        std::fs::read_to_string(repo.path(".uploaded")).unwrap(),
        format!("v1.2.0\n{}\n", repo.path("dist/my widget.tar.gz").display())
    );
}

#[test]
fn a_github_place_without_its_files_fails_before_publishing() {
    let reg = FakeRegistry::start();
    let repo = Repo::new(
        &github_place(&reg, "echo ran > .uploaded"),
        &[("Cargo.toml", CARGO), (".gitignore", ".uploaded\n")],
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[("GITHUB_REPOSITORY", "acme/widget")],
    );
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("dist/*.tar.gz matches no file"),
        "{}",
        out.stdout
    );
    assert!(!repo.path(".uploaded").exists());
}

#[test]
fn the_tag_follows_the_place_pattern() {
    let reg = FakeRegistry::start();
    let tar = "the binary";
    reg.put(
        "repos/acme/widget/releases/tags/widget-v1.2.0",
        &github_release(&[("widget.tar.gz", &sha256(tar.as_bytes()))]),
    );
    let config = format!(
        "{}tag = \"widget-v{{version}}\"\n",
        github_place(&reg, "false")
    );
    let repo = Repo::new(
        &config,
        &[("Cargo.toml", CARGO), ("dist/widget.tar.gz", tar)],
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[("GITHUB_REPOSITORY", "acme/widget")],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("github: widget widget-v1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn without_places_a_release_says_how_to_add_one() {
    let repo = Repo::new("", &[]);
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(out.last_line().starts_with("next: "), "{}", out.stdout);
    assert!(out.stdout.contains("[release."), "{}", out.stdout);
}

#[test]
fn the_registry_pieces_bring_their_dry_runs() {
    for (piece, files) in [
        ("crates", vec![("Cargo.toml", CARGO), ("src/lib.rs", "")]),
        (
            "npm",
            vec![(
                "package.json",
                "{\"name\": \"w\", \"version\": \"1.0.0\"}\n",
            )],
        ),
        ("pub", vec![("pubspec.yaml", "name: w\nversion: 1.0.0\n")]),
    ] {
        let repo = Repo::new(&format!("use = [\"{piece}\"]\n"), &files);
        assert_eq!(checks(&repo), format!("release/{piece}"), "{piece}");
    }
}

#[test]
fn the_github_piece_asks_the_project_for_its_version_and_files() {
    let repo = Repo::new("use = [\"github\"]\n", &[("Cargo.toml", CARGO)]);
    // A piece alone is a valid config: what only the project knows is asked for at release.
    let plan = repo.fz(&["--plan"]);
    assert!(plan.ok, "{}", plan.stderr);
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("github: name the file its version comes from in [release.github]"),
        "{}",
        out.stdout
    );
}

/// A `gh` in `bin` for a release that is still hidden: it takes the files, unless `uploads` is
/// false, and only once it has them can it be made public, which puts `release` at `path` on the
/// API. Returns the file its calls are noted in.
fn hidden_release(
    bin: &std::path::Path,
    api: &FakeRegistry,
    path: &str,
    release: &str,
    uploads: bool,
) -> std::path::PathBuf {
    std::fs::create_dir_all(bin).unwrap();
    let (calls, ready) = (bin.join("calls"), bin.join("release.json"));
    std::fs::write(&ready, release).unwrap();
    let public = api.dir.join(path);
    std::fs::create_dir_all(public.parent().unwrap()).unwrap();
    let gh = bin.join("gh");
    // Its commands get a clean environment, so everything it needs is written into it.
    std::fs::write(
        &gh,
        format!(
            r#"#!/usr/bin/env bash
set -eu
case "$1 $2" in
  "release view")
    [ "$1 $2 $3 $4 $5 $6" = "release view v1.2.0 --json isDraft,apiUrl --jq" ]
    draft=true
    if [ -e '{public}' ]; then draft=false; fi
    jq -r "$7" <<< "{{\"isDraft\": $draft, \"apiUrl\": \"https://api/releases/7\"}}"
    exit ;;
  "release upload") {uploads} ;;
  "api --method")
    [ "$*" = "api --method PATCH https://api/releases/7 -F draft=false -f tag_name=v1.2.0 -f make_latest=legacy --silent" ]
    grep -q '^release upload' '{calls}'
    cp '{ready}' '{public}' ;;
  *) echo "gh $*" >&2; exit 3 ;;
esac
echo "$1 $2" >> '{calls}'
"#,
            calls = calls.display(),
            ready = ready.display(),
            public = public.display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&gh, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    calls
}

#[test]
fn a_hidden_github_release_is_public_only_once_it_has_its_files() {
    let tar = "the binary";
    let release = github_release(&[("widget.tar.gz", &sha256(tar.as_bytes()))]);
    for uploads in [true, false] {
        let reg = FakeRegistry::start();
        let dir = tempfile::tempdir().unwrap();
        let calls = hidden_release(dir.path(), &reg, RELEASE_PATH, &release, uploads);
        let repo = Repo::new(
            "use = [\"github\"]\n[release.github]\nversion = \"Cargo.toml\"\nfiles = [\"dist/*\"]\nwait = 2\n",
            &[("Cargo.toml", CARGO), ("dist/widget.tar.gz", tar)],
        );
        let path = format!(
            "{}:{}",
            dir.path().display(),
            std::env::var("PATH").unwrap()
        );
        let out = repo.fz_env(
            &["run", "--release"],
            &[
                ("PATH", &path),
                ("GITHUB_API_URL", &reg.url),
                ("GITHUB_REPOSITORY", "acme/widget"),
            ],
        );
        let calls = std::fs::read_to_string(calls).unwrap_or_default();
        assert_eq!(out.ok, uploads, "{}\n{}", out.stdout, out.stderr);
        if uploads {
            assert_eq!(calls, "release upload\napi --method\n");
        } else {
            assert_eq!(calls, "");
        }
    }
}

/// Which release is the latest may be a person's choice, or that of a repository with several
/// packages, so a release that is public already only gets its files.
#[test]
fn a_public_github_release_only_gets_its_files() {
    let reg = FakeRegistry::start();
    let dir = tempfile::tempdir().unwrap();
    let calls = hidden_release(dir.path(), &reg, RELEASE_PATH, "{}", true);
    reg.put(RELEASE_PATH, &github_release(&[]));
    let repo = Repo::new(
        "use = [\"github\"]\n[release.github]\nversion = \"Cargo.toml\"\nfiles = [\"dist/*\"]\nwait = 0\n",
        &[("Cargo.toml", CARGO), ("dist/widget.tar.gz", "the binary")],
    );
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[
            ("PATH", &path),
            ("GITHUB_API_URL", &reg.url),
            ("GITHUB_REPOSITORY", "acme/widget"),
        ],
    );
    assert_eq!(
        std::fs::read_to_string(calls).unwrap(),
        "release upload\n",
        "{}\n{}",
        out.stdout,
        out.stderr
    );
    // The publish itself worked; the stand in just never shows the file.
    assert!(
        out.stdout.contains("did not land within 0 s"),
        "{}",
        out.stdout
    );
}

/// Whoever may write to the repository could be shown a draft, which nobody else is offered.
#[test]
fn a_draft_has_not_landed_though_it_has_every_file() {
    let reg = FakeRegistry::start();
    let tar = "the binary";
    let release = github_release(&[("widget.tar.gz", &sha256(tar.as_bytes()))]);
    reg.put(
        RELEASE_PATH,
        &release.replacen('{', "{\"draft\": true, ", 1),
    );
    let repo = Repo::new(
        &github_place(&reg, "false"),
        &[("Cargo.toml", CARGO), ("dist/widget.tar.gz", tar)],
    );
    let out = repo.fz_env(
        &["run", "--release", "--plan"],
        &[("GITHUB_REPOSITORY", "acme/widget")],
    );
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("the release of v1.2.0 is still a draft"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_place_a_piece_brings_can_be_turned_off() {
    let repo = Repo::new(
        "use = [\"crates\"]\n\n[release.crates]\noff = true\n",
        &[("Cargo.toml", CARGO)],
    );
    let out = repo.fz(&["run", "no-such-check"]);
    assert!(!out.ok);
    assert!(!out.stderr.contains("release/crates"), "{}", out.stderr);
    let release = repo.fz(&["run", "--release"]);
    assert!(release.ok, "{}", release.stderr);
    assert!(
        release.stdout.contains("no place to release to"),
        "{}",
        release.stdout
    );
}

#[test]
fn a_dry_run_is_tuned_under_its_check_name() {
    let repo = Repo::new(
        "use = [\"crates\"]\n\n[check.\"release/crates\"]\nstage = \"working\"\n",
        &[("Cargo.toml", CARGO)],
    );
    repo.branch("feat/x");
    repo.write("Cargo.toml", &CARGO.replace("1.2.0", "1.3.0"));
    let plan = repo.fz(&["--plan"]);
    assert!(plan.ok, "{}", plan.stderr);
    let working = plan.stdout.split("look").next().unwrap_or_default();
    assert!(working.contains("release/crates"), "{}", plan.stdout);
}

#[test]
fn a_registry_that_stumbles_while_waiting_is_asked_again() {
    let reg = FakeRegistry::start();
    let file = reg.dir.join(INDEX_PATH);
    let status = reg.dir.join(format!("{INDEX_PATH}.status"));
    // The publish works, but the registry answers 502 for a moment before it lists it.
    let publish = format!(
        "mkdir -p '{dir}' && echo 502 > '{status}' && (sleep 1; echo '{INDEX_LINE}' > '{file}'; rm '{status}') &",
        dir = file.parent().unwrap().display(),
        status = status.display(),
        file = file.display(),
    );
    let config = crates_place(&reg, &publish).replace("wait = 2", "wait = 10");
    let repo = Repo::new(&config, &[("Cargo.toml", CARGO)]);
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("crates: widget 1.2.0 landed"),
        "{}",
        out.stdout
    );
}

#[test]
fn two_files_of_one_name_are_refused() {
    let reg = FakeRegistry::start();
    let config =
        github_place(&reg, "echo ran > .uploaded").replace("dist/*.tar.gz", "dist/**/*.tar.gz");
    let repo = Repo::new(
        &config,
        &[
            ("Cargo.toml", CARGO),
            ("dist/linux/widget.tar.gz", "a"),
            ("dist/macos/widget.tar.gz", "b"),
            (".gitignore", ".uploaded\n"),
        ],
    );
    let out = repo.fz_env(
        &["run", "--release"],
        &[("GITHUB_REPOSITORY", "acme/widget")],
    );
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("two files are called widget.tar.gz"),
        "{}",
        out.stdout
    );
    assert!(!repo.path(".uploaded").exists());
}

#[test]
fn a_root_package_reads_its_workspace_version_from_its_own_file() {
    let reg = FakeRegistry::start();
    reg.put(INDEX_PATH, INDEX_LINE);
    let config = format!(
        "[release.crates]\npublish = \"false\"\nlanded = {{ read = \"crates\", url = \"{}\" }}\n",
        reg.url
    );
    let repo = Repo::new(
        &config,
        &[(
            "Cargo.toml",
            "[package]\nname = \"widget\"\nversion.workspace = true\n\n[workspace]\n\n[workspace.package]\nversion = \"1.2.0\"\n",
        )],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("crates: widget 1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_workspace_root_without_a_package_says_how_to_name_the_crate() {
    let reg = FakeRegistry::start();
    let config = format!(
        "[release.crates]\npublish = \"false\"\nlanded = {{ read = \"crates\", url = \"{}\" }}\n",
        reg.url
    );
    let repo = Repo::new(
        &config,
        &[("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n")],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("with dir or version"), "{}", out.stdout);
}

/// An app's Info.plist, its marketing version and build number as given.
fn info_plist(short: &str, build: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleExecutable</key>
	<string>widget</string>
	<key>CFBundleName</key>
	<string>Widget</string>
	<key>LSUIElement</key>
	<true/>
	<key>CFBundleURLTypes</key>
	<array>
		<string>CFBundleShortVersionString</string>
		<string>8.8.8</string>
	</array>
	<key>NSAppTransportSecurity</key>
	<dict>
		<key>CFBundleShortVersionString</key>
		<string>9.9.9</string>
	</dict>
	<key>CFBundleShortVersionString</key>
	<string>{short}</string>
	<key>CFBundleVersion</key>
	<string>{build}</string>
</dict>
</plist>
"#
    )
}

/// A place whose version comes from `file` and that has landed once it sees version 1.2.0.
fn app_place(file: &str) -> String {
    format!(
        "[release.app]\nversion = \"{file}\"\npublish = \"false\"\nlanded = 'test \"$FEARLEZZ_VERSION\" = 1.2.0'\n"
    )
}

#[test]
fn an_app_takes_its_version_from_its_info_plist() {
    let repo = Repo::new(
        &app_place("Resources/Info.plist"),
        &[("Resources/Info.plist", &info_plist("1.2.0", "42"))],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("app: Widget 1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn an_xcode_app_takes_its_version_from_its_xcconfig() {
    let repo = Repo::new(
        &app_place("Config/Version.xcconfig"),
        &[(
            "Config/Version.xcconfig",
            "// The app's version, which release-please bumps.\nPRODUCT_NAME = Widget\nMARKETING_VERSION[config=Debug] = 0.0.0\nMARKETING_VERSION = 1.2.0 // x-release-please-version\nCURRENT_PROJECT_VERSION = 42\n",
        )],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("app: Widget 1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn an_info_plist_that_takes_its_version_from_a_build_setting_says_where_to_look() {
    let repo = Repo::new(
        &app_place("Info.plist"),
        &[(
            "Info.plist",
            &info_plist("$(MARKETING_VERSION)", "$(CURRENT_PROJECT_VERSION)"),
        )],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("MARKETING_VERSION") && out.stdout.contains(".xcconfig"),
        "{}",
        out.stdout
    );
}

#[test]
fn an_info_plist_holding_a_placeholder_asks_for_the_real_version() {
    let repo = Repo::new(
        &app_place("Info.plist"),
        &[("Info.plist", &info_plist("__VERSION__", "__VERSION__"))],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("__VERSION__ is not a version"),
        "{}",
        out.stdout
    );
}

#[test]
fn an_xcode_project_file_is_refused_for_an_xcconfig() {
    let repo = Repo::new(
        &app_place("Widget.xcodeproj/project.pbxproj"),
        &[(
            "Widget.xcodeproj/project.pbxproj",
            "// !$*UTF8*$!\n{\n\tMARKETING_VERSION = 1.2.0;\n}\n",
        )],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("move MARKETING_VERSION into an .xcconfig"),
        "{}",
        out.stdout
    );
}

#[test]
fn an_xcode_info_plist_names_the_app_by_its_folder_when_its_name_is_a_build_setting() {
    let plist = info_plist("<![CDATA[1.2.0]]>", "42")
        .replace(
            "<string>Widget</string>",
            "<string>$(PRODUCT_NAME)</string>",
        )
        .replace(
            "<string>widget</string>",
            "<string>$(EXECUTABLE_NAME)</string>",
        );
    let repo = Repo::new(
        &app_place("Gadget/Info.plist"),
        &[("Gadget/Info.plist", &plist)],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("app: Gadget 1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

#[test]
fn an_empty_marketing_version_is_said_to_be_empty() {
    for empty in ["<string/>", "<string></string>"] {
        let plist = info_plist("1.2.0", "42").replace("<string>1.2.0</string>", empty);
        let repo = Repo::new(&app_place("Info.plist"), &[("Info.plist", &plist)]);
        let out = repo.fz(&["run", "--release"]);
        assert!(!out.ok, "{}", out.stdout);
        assert!(
            out.stdout
                .contains("its CFBundleShortVersionString is empty"),
            "{empty}: {}",
            out.stdout
        );
    }
}

#[test]
fn an_xcconfig_that_inherits_its_version_asks_for_the_version_itself() {
    let repo = Repo::new(
        &app_place("Version.xcconfig"),
        &[(
            "Version.xcconfig",
            "#include \"Base.xcconfig\"\nMARKETING_VERSION = $(inherited)\n",
        )],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("set the version itself here"),
        "{}",
        out.stdout
    );
}

#[test]
fn an_xcconfig_without_a_product_name_is_named_by_its_file() {
    let repo = Repo::new(
        &app_place("Widget.xcconfig"),
        &[("Widget.xcconfig", "MARKETING_VERSION = 1.2.0\n")],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("app: Widget 1.2.0 is already there"),
        "{}",
        out.stdout
    );
}

/// A place of its own for widget 1.2.0 that has it once `.<name>` is there, and says in
/// `.order` when it publishes. `more` holds its other fields.
fn shop(name: &str, publish: &str, more: &str) -> String {
    format!(
        "[release.{name}]\npublish = \"echo {name} >> .order; {publish}\"\nlanded = \"test -f .{name}\"\nversion = \"Cargo.toml\"\nwait = 0\n{more}\n"
    )
}

/// The places that published, in the order they did.
fn order(repo: &Repo) -> Vec<String> {
    std::fs::read_to_string(repo.path(".order"))
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

/// A repository of widget 1.2.0 with these places, whose origin has these tags.
fn tagged(config: &str, tags: &[&str]) -> (Repo, tempfile::TempDir) {
    let repo = Repo::new(config, &[("Cargo.toml", CARGO), (".gitignore", ".*\n")]);
    let origin = tempfile::tempdir().unwrap();
    let url = origin.path().to_str().unwrap();
    repo.git(&["init", "-q", "--bare", url]);
    repo.git(&["remote", "add", "origin", url]);
    for tag in tags {
        repo.git(&["push", "-q", "origin", &format!("HEAD:refs/tags/{tag}")]);
    }
    (repo, origin)
}

#[test]
fn a_place_publishes_after_the_ones_it_names() {
    let config = [
        shop("a", "touch .a", "after = [\"b\"]"),
        shop("b", "touch .b", "after = [\"c\"]"),
        shop("c", "touch .c", ""),
    ]
    .concat();
    let repo = Repo::new(&config, &[("Cargo.toml", CARGO), (".gitignore", ".*\n")]);
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(order(&repo), ["c", "b", "a"]);
}

#[test]
fn a_place_is_not_tried_until_the_ones_before_it_have_the_release() {
    let config = [
        shop("github", "test -f .fixed && touch .github", ""),
        shop("other", "touch .other", ""),
        shop("tap", "touch .tap", "after = [\"github\"]"),
        shop("site", "touch .site", "after = [\"tap\"]"),
    ]
    .concat();
    let repo = Repo::new(&config, &[("Cargo.toml", CARGO), (".gitignore", ".*\n")]);
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert_eq!(order(&repo), ["github", "other"]);
    for line in [
        "tap: not tried: github does not have its release yet",
        "site: not tried: tap does not have its release yet",
    ] {
        assert!(out.stdout.contains(line), "{}", out.stdout);
    }

    // The cause fixed, running it again finishes the release from where it stopped.
    repo.write(".fixed", "");
    let again = repo.fz(&["run", "--release"]);
    assert!(again.ok, "{}\n{}", again.stdout, again.stderr);
    assert_eq!(order(&repo), ["github", "other", "github", "tap", "site"]);
}

#[test]
fn an_order_that_cannot_be_is_an_error_before_anything_publishes() {
    for (config, why) in [
        (
            shop("tap", "touch .tap", "after = [\"githbu\"]"),
            "release.tap: after names \"githbu\", which is no place of [release]; places are tap",
        ),
        (
            [
                shop("a", "touch .a", "after = [\"b\"]"),
                shop("b", "touch .b", "after = [\"a\"]"),
                shop("c", "touch .c", ""),
            ]
            .concat(),
            "release: a, b wait for each other through after; drop one of them",
        ),
    ] {
        let repo = Repo::new(&config, &[("Cargo.toml", CARGO), (".gitignore", ".*\n")]);
        let out = repo.fz(&["run", "--release"]);
        assert!(!out.ok, "{}", out.stdout);
        assert!(out.stderr.contains(why), "{}", out.stderr);
        assert_eq!(order(&repo), Vec::<String>::new());
    }
}

#[test]
fn a_place_that_keeps_the_newest_stays_when_an_older_release_is_built_again() {
    let config = [
        shop("files", "touch .files", ""),
        shop(
            "tap",
            "touch .tap",
            "keeps = \"newest\"\nafter = [\"files\"]",
        ),
        shop("site", "touch .site", "after = [\"tap\"]"),
    ]
    .concat();
    // 1.10.0 is newer than 1.2.0 by its numbers, not its letters; the other tags are of
    // something else.
    let (repo, _origin) = tagged(
        &config,
        &["v1.2.0", "v1.10.0", "v1", "other-v9.0.0", "vnext"],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("tap: stays as it is: v1.10.0 is newer than v1.2.0"),
        "{}",
        out.stdout
    );
    // A place that stays has what it should, so the one after it goes on.
    assert_eq!(order(&repo), ["files", "site"]);
}

#[test]
fn a_place_that_keeps_the_newest_follows_the_newest_release() {
    let config = shop("tap", "touch .tap", "keeps = \"newest\"");
    let (repo, _origin) = tagged(&config, &["v1.1.0", "v1.2.0"]);
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(order(&repo), ["tap"]);
}

#[test]
fn a_place_that_keeps_the_newest_never_guesses_what_the_newest_is() {
    let config = shop("tap", "touch .tap", "keeps = \"newest\"");
    let (repo, origin) = tagged(&config, &["v1.2.0"]);
    drop(origin);
    let out = repo.fz(&["run", "--release"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("tap: asking origin for its tags"),
        "{}",
        out.stdout
    );
    assert_eq!(order(&repo), Vec::<String>::new());
}

#[test]
fn a_release_plan_says_what_each_place_has_and_publishes_nothing() {
    let reg = FakeRegistry::start();
    let tar = "the binary";
    reg.put(RELEASE_PATH, &github_release(&[]));
    let config = [
        github_place(&reg, "echo github >> .order"),
        shop("shelf", "touch .shelf", ""),
        shop("tap", "touch .tap", "after = [\"github\"]"),
    ]
    .concat();
    let repo = Repo::new(
        &config,
        &[
            ("Cargo.toml", CARGO),
            (".gitignore", ".*\n"),
            ("dist/widget.tar.gz", tar),
        ],
    );
    repo.write(".shelf", "");
    let before = repo.git(&["status", "--porcelain", "--ignored"]);
    let plan = || {
        repo.fz_env(
            &["run", "--release", "--plan"],
            &[("GITHUB_REPOSITORY", "acme/widget")],
        )
    };
    let out = plan();
    assert!(!out.ok, "{}", out.stdout);
    for line in [
        "github: widget v1.2.0 is not there: widget.tar.gz is not there",
        "shelf: widget 1.2.0 is already there",
        "tap: widget 1.2.0 is not there, and goes after github",
    ] {
        assert!(out.stdout.contains(line), "{}", out.stdout);
    }
    assert_eq!(
        out.last_line(),
        "next: not released yet: github, tap; the release workflow publishes with fearlezz run --release"
    );
    assert_eq!(order(&repo), Vec::<String>::new());
    assert_eq!(before, repo.git(&["status", "--porcelain", "--ignored"]));

    // Once every place has it, the plan says so and passes.
    reg.put(
        RELEASE_PATH,
        &github_release(&[("widget.tar.gz", &sha256(tar.as_bytes()))]),
    );
    repo.write(".tap", "");
    let done = plan();
    assert!(done.ok, "{}\n{}", done.stdout, done.stderr);
    assert_eq!(done.last_line(), "next: every place has its release");
}

#[test]
fn a_release_plan_that_cannot_ask_a_place_says_so() {
    let config = shop("tap", "touch .tap", "keeps = \"newest\"");
    let (repo, origin) = tagged(&config, &["v1.2.0"]);
    drop(origin);
    let out = repo.fz(&["run", "--release", "--plan"]);
    assert!(!out.ok, "{}", out.stdout);
    assert_eq!(
        out.last_line(),
        "next: fix what could not be asked, then fearlezz run --release --plan again"
    );
}

#[test]
fn a_plan_belongs_to_a_proof_or_a_release() {
    let repo = Repo::new("", &[]);
    let out = repo.fz(&["run", "--plan"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stderr.contains("--ci") && out.stderr.contains("--release"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_flag_of_another_run_never_publishes() {
    let repo = Repo::new(
        &shop("tap", "touch .tap", ""),
        &[("Cargo.toml", CARGO), (".gitignore", ".*\n")],
    );
    for flags in [
        &["--gate", "."][..],
        &["--leg", "linux"],
        &["--proof", "out"],
        &["--reuse", "."],
        &["--scheduled"],
        &["--no-run"],
        &["--reason", "why"],
    ] {
        let out = repo.fz(&[&["run", "--release"], flags].concat());
        assert!(!out.ok, "{flags:?}: {}", out.stdout);
        assert_eq!(order(&repo), Vec::<String>::new(), "{flags:?}");
    }
}

#[test]
fn a_prerelease_is_never_the_newest() {
    let config = shop("tap", "touch .tap", "keeps = \"newest\"");
    let (repo, _origin) = tagged(
        &config,
        &["v1.2.0", "v1.3.0-rc.1", "v1.3.0-rc.2", "v2024-01-01", "v7"],
    );
    let out = repo.fz(&["run", "--release"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(order(&repo), ["tap"]);

    // Released itself, it leaves the place to the newest release.
    repo.write("Cargo.toml", &CARGO.replace("1.2.0", "1.3.0-rc.1"));
    repo.remove(".tap");
    let pre = repo.fz(&["run", "--release"]);
    assert!(pre.ok, "{}\n{}", pre.stdout, pre.stderr);
    assert!(
        pre.stdout
            .contains("tap: stays as it is: v1.3.0-rc.1 is a prerelease"),
        "{}",
        pre.stdout
    );
    assert_eq!(order(&repo), ["tap"]);
}

#[test]
fn a_place_that_keeps_the_newest_needs_the_release_tagged_by_its_own_pattern() {
    let config = shop("tap", "touch .tap", "keeps = \"newest\"");
    let (repo, _origin) = tagged(&config, &["cli-v1.2.0", "cli-v1.10.0"]);
    let why = "origin has no tag v1.2.0, so whether it is the newest release is unknown; \
               set tag in [release.tap] to how the release is tagged";
    for (args, start) in [
        (&["run", "--release"][..], "tap: "),
        (
            &["run", "--release", "--plan"],
            "tap: widget 1.2.0 is not there: ",
        ),
    ] {
        let out = repo.fz(args);
        assert!(!out.ok, "{}", out.stdout);
        assert!(
            out.stdout.contains(&format!("{start}{why}")),
            "{}",
            out.stdout
        );
        assert_eq!(order(&repo), Vec::<String>::new());
    }
}

/// The formula a project keeps, with what each release fills in.
const FORMULA: &str = r##"class Widget < Formula
  version "{{version}}"
  url "https://example.com/{{tag}}/widget.tar.gz"
  sha256 "{{sha256 widget.tar.gz}}"

  test do
    assert_match "widget #{version}", shell_output("#{bin}/widget")
  end
end
"##;

/// A project that releases to a Homebrew tap, and GitHub with that tap in a folder.
struct TapWorld {
    repo: Repo,
    _origin: tempfile::TempDir,
    dir: tempfile::TempDir,
    api: FakeRegistry,
    /// The tap's repository, `owner/name`.
    name: String,
}

impl TapWorld {
    /// Homebrew's place for widget 1.2.0, in the tap `acme/homebrew-tap`.
    fn new(formula: &str, tags: &[&str]) -> TapWorld {
        let config = "[release.homebrew]\nversion = \"Cargo.toml\"\ntap = \"acme/homebrew-tap\"\nformula = \"packaging/widget.rb\"\nfiles = [\"dist/*.tar.gz\"]\nwait = 0\n";
        let world = TapWorld::of(config, "acme/homebrew-tap", tags);
        world.repo.write("packaging/widget.rb", formula);
        world.repo.write("dist/widget.tar.gz", "the binary");
        world
    }

    /// A project with `config`, and GitHub's tap `name` in a folder.
    fn of(config: &str, name: &str, tags: &[&str]) -> TapWorld {
        let (repo, origin) = tagged(config, tags);
        let dir = tempfile::tempdir().unwrap();
        let tap = dir.path().join(format!("taps/{name}.git"));
        std::fs::create_dir_all(&tap).unwrap();
        repo.git(&["init", "-q", "--bare", "-b", "main", tap.to_str().unwrap()]);
        // A tap has a README before its first formula.
        let seed = dir.path().join("seed");
        repo.git(&["clone", "-q", tap.to_str().unwrap(), seed.to_str().unwrap()]);
        std::fs::write(seed.join("README.md"), "The tap.\n").unwrap();
        let at = seed.to_str().unwrap();
        repo.git(&["-C", at, "add", "-A"]);
        repo.git(&[
            "-C",
            at,
            "-c",
            "user.name=Dev",
            "-c",
            "user.email=dev@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "a tap",
        ]);
        repo.git(&["-C", at, "push", "-q", "origin", "HEAD:main"]);
        // GitHub over ssh: notes how it was called, then serves the tap from its folder.
        let ssh = dir.path().join("bin/ssh");
        std::fs::create_dir_all(ssh.parent().unwrap()).unwrap();
        std::fs::write(
            &ssh,
            r#"#!/usr/bin/env bash
while [ $# -gt 1 ]; do
  case "$1" in
    -i) key=$2; shift 2 ;;
    -F) shift 2 ;;
    -o) case "$2" in UserKnownHostsFile=*) hosts=${2#*=} ;; Global*) echo "$2" > "$SSH_SEEN.global" ;; esac; shift 2 ;;
    *) host=$1; shift ;;
  esac
done
{ echo "to $host"; stat -c "key mode %a" "$key" 2>/dev/null || stat -f "key mode %Lp" "$key"; cat "$key" "$hosts"; } > "$SSH_SEEN"
cd "$TAPS" && exec sh -c "$1"
"#,
        )
        .unwrap();
        std::fs::set_permissions(&ssh, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let api = FakeRegistry::start();
        api.put("meta", r#"{"ssh_keys": ["ssh-ed25519 AAAAhost"]}"#);
        TapWorld {
            repo,
            _origin: origin,
            dir,
            api,
            name: name.to_string(),
        }
    }

    fn release(&self, more: &[&str]) -> common::Output {
        self.release_env(more, &[])
    }

    fn release_env(&self, more: &[&str], env: &[(&str, &str)]) -> common::Output {
        let at = |p: &str| self.dir.path().join(p).to_str().unwrap().to_string();
        let path = format!("{}:{}", at("bin"), std::env::var("PATH").unwrap());
        let (taps, seen) = (at("taps"), at("seen"));
        let mut all = vec![
            ("PATH", path.as_str()),
            ("TAPS", &taps),
            ("SSH_SEEN", &seen),
            ("GITHUB_API_URL", &self.api.url),
            (
                "HOMEBREW_TAP_DEPLOY_KEY",
                "-----KEY-----\nc2VjcmV0\n-----END-----",
            ),
        ];
        all.extend_from_slice(env);
        self.repo
            .fz_env(&[&["run", "--release"], more].concat(), &all)
    }

    fn tap(&self, args: &[&str]) -> String {
        let tap = self.dir.path().join(format!("taps/{}.git", self.name));
        self.repo
            .git(&[&["-C", tap.to_str().unwrap()], args].concat())
    }

    fn commits(&self) -> usize {
        self.tap(&["log", "--format=%s", "main"]).lines().count()
    }
}

#[test]
fn a_homebrew_tap_gets_the_formula_of_the_release() {
    let world = TapWorld::new(FORMULA, &["v1.2.0"]);
    let out = world.release(&[]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("homebrew: widget 1.2.0 landed"),
        "{}",
        out.stdout
    );
    let formula = world.tap(&["show", "main:Formula/widget.rb"]);
    let expected = FORMULA
        .replace("{{version}}", "1.2.0")
        .replace("{{tag}}", "v1.2.0")
        .replace("{{sha256 widget.tar.gz}}", &sha256(b"the binary"));
    assert_eq!(formula.trim_end(), expected.trim_end());
    assert_eq!(
        world.tap(&["log", "-1", "--format=%s", "main"]).trim_end(),
        "widget 1.2.0"
    );
    // The rest of the tap stays, and GitHub is reached with the deploy key alone, checked
    // against the host keys GitHub says it has.
    assert!(
        world
            .tap(&["ls-tree", "--name-only", "main"])
            .contains("README.md")
    );
    let seen = std::fs::read_to_string(world.dir.path().join("seen")).unwrap();
    let machine = std::fs::read_to_string(world.dir.path().join("seen.global"));
    assert_eq!(
        machine.unwrap_or_default().trim_end(),
        "GlobalKnownHostsFile=/dev/null",
        "the machine's own host keys count too"
    );
    assert_eq!(
        seen,
        "to git@github.com\nkey mode 600\n-----KEY-----\nc2VjcmV0\n-----END-----\ngithub.com ssh-ed25519 AAAAhost\n"
    );
    assert!(!out.stdout.contains("c2VjcmV0") && !out.stderr.contains("c2VjcmV0"));

    let again = world.release(&[]);
    assert!(again.ok, "{}\n{}", again.stdout, again.stderr);
    assert!(
        again
            .stdout
            .contains("homebrew: widget 1.2.0 is already there"),
        "{}",
        again.stdout
    );
    assert_eq!(world.commits(), 2);
}

#[test]
fn a_release_built_again_with_other_bytes_updates_the_tap() {
    let world = TapWorld::new(FORMULA, &["v1.2.0"]);
    assert!(world.release(&[]).ok);
    world.repo.write("dist/widget.tar.gz", "other bytes");
    let out = world.release(&[]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        world
            .tap(&["show", "main:Formula/widget.rb"])
            .contains(&sha256(b"other bytes"))
    );
}

#[test]
fn a_tap_is_only_read_by_a_plan_and_never_goes_back() {
    let world = TapWorld::new(FORMULA, &["v1.2.0"]);
    let plan = world.release(&["--plan"]);
    assert!(!plan.ok, "{}", plan.stdout);
    assert!(
        plan.stdout.contains(
            "homebrew: widget 1.2.0 is not there: acme/homebrew-tap has no Formula/widget.rb"
        ),
        "{}",
        plan.stdout
    );
    assert_eq!(world.commits(), 1);

    let old = TapWorld::new(FORMULA, &["v1.2.0", "v1.3.0"]);
    let out = old.release(&[]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("homebrew: stays as it is"),
        "{}",
        out.stdout
    );
    assert_eq!(old.commits(), 1);
}

#[test]
fn a_formula_that_cannot_be_filled_in_never_reaches_the_tap() {
    for (formula, why) in [
        (
            "sha256 \"{{sha256 widget-mac.tar.gz}}\"\n",
            "packaging/widget.rb names widget-mac.tar.gz, which is none of its files: widget.tar.gz",
        ),
        (
            "version \"{{verison}}\"\n",
            "packaging/widget.rb has {{verison}}; Fearlezz fills in {{version}}, {{tag}} and {{sha256 <file>}}",
        ),
    ] {
        let world = TapWorld::new(formula, &["v1.2.0"]);
        let out = world.release(&[]);
        assert!(!out.ok, "{}", out.stdout);
        assert!(out.stdout.contains(why), "{}", out.stdout);
        assert_eq!(world.commits(), 1);
    }
}

#[test]
fn a_place_says_how_it_publishes_or_names_a_tap() {
    for (place, why) in [
        (
            "version = \"Cargo.toml\"\n",
            "release.shop: it needs publish and landed, or tap and formula",
        ),
        (
            "tap = \"acme/homebrew-tap\"\nversion = \"Cargo.toml\"\n",
            "release.shop: a tap needs formula, the formula's file in this repository",
        ),
        (
            "tap = \"homebrew-tap\"\nformula = \"w.rb\"\nversion = \"Cargo.toml\"\n",
            "release.shop: tap = \"homebrew-tap\" is no GitHub repository, such as acme/homebrew-tap",
        ),
        (
            "formula = \"w.rb\"\npublish = \"true\"\nlanded = \"true\"\nversion = \"Cargo.toml\"\n",
            "release.shop: formula needs tap, the tap's repository on GitHub",
        ),
        (
            "tap = \"acme/homebrew-tap\"\nformula = \"w.rb\"\npublish = \"true\"\nversion = \"Cargo.toml\"\n",
            "release.shop: a tap has its own publish and landed; drop them",
        ),
    ] {
        let repo = Repo::new(
            &format!("[release.shop]\n{place}"),
            &[("Cargo.toml", CARGO)],
        );
        let out = repo.fz(&["run", "--release"]);
        assert!(!out.ok, "{}", out.stdout);
        assert!(out.stderr.contains(why), "{}", out.stderr);
    }
}

/// Whoever runs the release may have git set up for work of their own: a repository in the
/// environment, as a git hook has, and other line ends. Neither reaches the tap.
#[test]
fn a_tap_is_written_whatever_repository_the_caller_is_in() {
    let world = TapWorld::new(FORMULA, &["v1.2.0"]);
    let config = world.dir.path().join("gitconfig");
    std::fs::write(&config, "[core]\n\tautocrlf = true\n").unwrap();
    let head = world.repo.git(&["rev-parse", "HEAD"]);
    let own = world.repo.path(".git");
    let env = [
        ("GIT_CONFIG_GLOBAL", config.to_str().unwrap()),
        ("GIT_DIR", own.to_str().unwrap()),
        ("GIT_WORK_TREE", world.repo.root.to_str().unwrap()),
    ];
    for says in ["widget 1.2.0 landed", "widget 1.2.0 is already there"] {
        let out = world.release_env(&[], &env);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert!(out.stdout.contains(says), "{}", out.stdout);
    }
    assert_eq!(world.commits(), 2);
    assert_eq!(world.repo.git(&["rev-parse", "HEAD"]), head);
}

#[test]
fn a_tap_is_not_reached_without_the_host_keys_github_says() {
    let world = TapWorld::new(FORMULA, &["v1.2.0"]);
    world.api.put("meta.status", "403");
    let out = world.release(&[]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("answered 403 without GitHub's ssh host keys"),
        "{}",
        out.stdout
    );
    assert_eq!(world.commits(), 1);
}

/// Fearlezz's own release, with the places and the formula this repository holds: its hidden
/// release gets its files and becomes public, then the major version tag and the tap follow, and
/// a plan sees it all there.
#[test]
fn fearlezz_releases_itself_to_every_place() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
    let own: toml::Table = toml::from_str(&read("fearlezz.toml")).unwrap();
    let mut config = toml::Table::new();
    config.insert("use".into(), vec!["github"].into());
    config.insert("release".into(), own["release"].clone());
    config["release"]["github"]
        .as_table_mut()
        .unwrap()
        .insert("wait".into(), 2.into());
    let world = TapWorld::of(
        &toml::to_string(&config).unwrap(),
        "fearlezz-dev/homebrew-tap",
        &["v1.1.0", "v1.2.0"],
    );
    let repo = &world.repo;
    repo.write(
        "crates/fearlezz/Cargo.toml",
        &CARGO.replace("widget", "fearlezz"),
    );
    repo.write("packaging/fearlezz.rb", &read("packaging/fearlezz.rb"));
    let targets = [
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "aarch64-unknown-linux-musl",
        "x86_64-unknown-linux-musl",
    ];
    let mut assets = Vec::new();
    for target in targets {
        for end in ["tar.gz", "tar.gz.sha256"] {
            let (name, bytes) = (
                format!("fearlezz-{target}.{end}"),
                format!("{target} {end}"),
            );
            repo.write(&format!("dist/{name}"), &bytes);
            assets.push((name, sha256(bytes.as_bytes())));
        }
    }
    let there: Vec<(&str, &str)> = assets.iter().map(|(n, d)| (&**n, &**d)).collect();
    hidden_release(
        &world.dir.path().join("bin"),
        &world.api,
        "repos/fearlezz-dev/fearlezz/releases/tags/v1.2.0",
        &github_release(&there),
        true,
    );
    // The newest release has a commit of its own, so the major version tag has to move.
    repo.git(&["push", "-q", "origin", "HEAD:refs/tags/v1"]);
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "release 1.2.0"]);
    repo.git(&["tag", "v1.2.0"]);
    repo.git(&["push", "-q", "-f", "origin", "refs/tags/v1.2.0"]);
    let at = |tag: &str| {
        let line = repo.git(&["ls-remote", "origin", &format!("refs/tags/{tag}")]);
        line.split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string()
    };
    let env = [("GITHUB_REPOSITORY", "fearlezz-dev/fearlezz")];

    let old = at("v1");
    let plan = world.release_env(&["--plan"], &env);
    assert!(!plan.ok, "{}", plan.stdout);
    assert!(
        plan.stdout
            .contains("not released yet: github, homebrew, major-tag;"),
        "{}\n{}",
        plan.stdout,
        plan.stderr
    );
    assert_eq!((at("v1"), world.commits()), (old, 1));

    let out = world.release_env(&[], &env);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert_eq!(at("v1"), at("v1.2.0"));
    let formula = world.tap(&["show", "main:Formula/fearlezz.rb"]);
    assert!(!formula.contains("{{"), "{formula}");
    for (name, digest) in there.iter().filter(|(n, _)| n.ends_with(".tar.gz")) {
        let url = format!("/releases/download/v1.2.0/{name}\"\n      sha256 \"{digest}\"");
        assert!(formula.contains(&url), "{url} is not in {formula}");
    }
    let plan = world.release_env(&["--plan"], &env);
    assert!(plan.ok, "{}\n{}", plan.stdout, plan.stderr);
}

/// An origin that does not answer says nothing of where the major version tag is.
#[test]
fn the_major_version_tag_is_not_there_when_origin_does_not_answer() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let own: toml::Table =
        toml::from_str(&std::fs::read_to_string(root.join("fearlezz.toml")).unwrap()).unwrap();
    let (repo, origin) = tagged("", &["v1.2.0", "v1"]);
    let landed = || {
        std::process::Command::new("sh")
            .args([
                "-c",
                own["release"]["major-tag"]["landed"].as_str().unwrap(),
            ])
            .current_dir(repo.path("."))
            .env("FEARLEZZ_TAG", "v1.2.0")
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(landed());
    drop(origin);
    assert!(!landed());
}
