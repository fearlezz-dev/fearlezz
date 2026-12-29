//! The look at a change: stills and films compared with the same check run on the base.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use std::path::PathBuf;

use common::{Repo, executable, runs};

const RECORD: &str = r#"set -e
echo run >> "$COUNTER"
still() {
  ffmpeg -v error -nostdin -f lavfi -i "color=c=$2:s=64x48" -frames:v 1 "$FEARLEZZ_OUT/$1.png"
  echo "{\"kind\":\"still\",\"file\":\"$1.png\"}" >> "$FEARLEZZ_OUT/proof.jsonl"
}
still home "$(cat src/color.txt)"
still about white
if [ -e src/extra ]; then still extra green; fi
"#;

const CONFIG: &str = r#"
[check.screens]
run = "sh record.sh"
stage = "look"
inputs = ["src/**", "record.sh"]
env = ["COUNTER"]
"#;

fn repo() -> (Repo, String) {
    let repo = Repo::new(
        CONFIG,
        &[
            (".gitignore", ".runs/\n"),
            ("record.sh", RECORD),
            ("src/color.txt", "red"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    let counter = repo.path(".runs/screens").to_string_lossy().to_string();
    repo.branch("feat/blue");
    repo.write("src/color.txt", "blue");
    repo.write("src/extra", "");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    (repo, counter)
}

/// The before and after files a run or status names for picture `name`, when it names them.
fn files_of(out: &common::Output, name: &str) -> (Option<PathBuf>, Option<PathBuf>) {
    let lines = out.lines();
    let at = lines
        .iter()
        .position(|l| l.trim_start().starts_with(&format!("{name}:")))
        .unwrap_or_else(|| panic!("no line for {name}: {}", out.stdout));
    let mut files = (None, None);
    for line in lines.iter().skip(at + 1) {
        let line = line.trim();
        if let Some(path) = line.strip_prefix("before: ") {
            files.0 = Some(PathBuf::from(path));
        } else if let Some(path) = line.strip_prefix("after: ") {
            files.1 = Some(PathBuf::from(path));
        } else {
            break;
        }
    }
    files
}

#[test]
fn run_compares_stills_with_the_base_and_names_their_files() {
    let (repo, counter) = repo();
    let out = repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("look screens: 1 changed, 1 new, 1 same"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("home.png: changed"), "{}", out.stdout);
    let (before, after) = files_of(&out, "home.png");
    let (before, after) = (before.expect("a before"), after.expect("an after"));
    assert!(before.is_file() && after.is_file(), "{}", out.stdout);
    assert_ne!(
        std::fs::read(&before).unwrap(),
        std::fs::read(&after).unwrap()
    );
    let (none, extra) = files_of(&out, "extra.png");
    assert!(
        none.is_none(),
        "a new picture has no before: {}",
        out.stdout
    );
    assert!(extra.unwrap().is_file(), "{}", out.stdout);
    // Pictures that stay the same are counted, not listed.
    assert!(!out.stdout.contains("about.png:"), "{}", out.stdout);
    // Only the host has a page.
    assert!(!out.stdout.contains("report"), "{}", out.stdout);
    assert!(
        !after
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("index.html")
            .exists()
    );
    // The check ran once here and once on the base.
    assert_eq!(runs(std::path::Path::new(&counter)), 2);
}

#[test]
fn the_base_run_and_the_comparison_are_reused() {
    let (repo, counter) = repo();
    repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    let again = repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    assert!(
        again.stdout.contains("look screens: 1 changed"),
        "{}",
        again.stdout
    );
    assert_eq!(runs(std::path::Path::new(&counter)), 2);
}

#[test]
fn a_broken_look_needs_a_new_comparison_instead_of_reading_ok() {
    let (repo, counter) = repo();
    let out = repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    let after = files_of(&out, "home.png").1.expect("an after");
    // A look written in part, as a crash while writing it leaves it.
    let look = after.parent().unwrap().parent().unwrap().join("look.json");
    std::fs::write(&look, "{\"check\":").unwrap();
    let status = repo.fz_env(&[], &[("COUNTER", &counter)]);
    assert!(
        status
            .stdout
            .contains("not compared with this base commit yet"),
        "{}",
        status.stdout
    );
    let again = repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    assert!(
        again.stdout.contains("look screens: 1 changed"),
        "{}",
        again.stdout
    );
}

#[test]
fn status_names_the_changed_pictures_with_their_files() {
    let (repo, counter) = repo();
    repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    let status = repo.fz_env(&[], &[("COUNTER", &counter)]);
    assert!(
        status
            .stdout
            .contains("look screens: 1 changed, 1 new, 1 same"),
        "{}",
        status.stdout
    );
    let (before, after) = files_of(&status, "home.png");
    assert!(before.unwrap().is_file(), "{}", status.stdout);
    assert!(after.unwrap().is_file(), "{}", status.stdout);
    assert!(!status.stdout.contains("approv"), "{}", status.stdout);
    assert_eq!(
        status.last_line(),
        "next: when ready: fearlezz run --stage merge",
        "{}",
        status.stdout
    );
}

#[test]
fn the_final_stage_is_ready_with_changed_pictures_and_names_them() {
    let (repo, counter) = repo();
    repo.commit("blue");
    ran(&repo, &counter, &["run", "--stage", "merge", "--no-run"]);
    let out = ran(&repo, &counter, &["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("2 pictures changed (screens): a person reviews them on the pull request"),
        "{}",
        out.stdout
    );
    assert_eq!(
        out.last_line(),
        "next: all proof is in: ready to merge",
        "{}",
        out.stdout
    );
    let status = ran(&repo, &counter, &[]);
    assert!(
        status
            .stdout
            .contains("2 pictures changed (screens): a person reviews them on the pull request"),
        "{}",
        status.stdout
    );
    assert_eq!(status.last_line(), "next: all proof is in: ready to merge");
}

/// A picture that could not be compared is still one a person looks at, but it is not called
/// changed: a comparison that failed in ffmpeg once read as twenty changed pictures.
#[test]
fn a_picture_that_cannot_be_compared_is_not_called_changed() {
    let (repo, counter) = repo();
    let record = format!(
        "{RECORD}echo 'not a picture' > \"$FEARLEZZ_OUT/broken.png\"\n\
         echo '{{\"kind\":\"still\",\"file\":\"broken.png\"}}' >> \"$FEARLEZZ_OUT/proof.jsonl\"\n"
    );
    repo.commit("blue");
    // On both sides, so the base has a before that cannot be read either.
    repo.git(&["switch", "-q", "main"]);
    repo.write("record.sh", &record);
    repo.commit("a broken picture");
    repo.git(&["switch", "-q", "feat/blue"]);
    repo.git(&["merge", "-q", "--no-edit", "main"]);
    ran(&repo, &counter, &["run", "--stage", "merge", "--no-run"]);
    let out = ran(&repo, &counter, &["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("1 unreadable"), "{}", out.stdout);
    assert!(
        out.stdout.contains(
            "2 pictures changed and 1 could not be compared (screens): a person reviews them \
             on the pull request"
        ),
        "{}",
        out.stdout
    );
}

#[test]
fn say_approve_is_gone() {
    let (repo, counter) = repo();
    ran(&repo, &counter, &["run"]);
    for args in [
        vec!["say", "approve", "screens", "--said", "looks good"],
        vec!["say", "approve", "screens", "--github"],
    ] {
        assert!(!ran(&repo, &counter, &args).ok, "{args:?}");
    }
}

#[test]
fn a_check_that_fails_on_the_base_says_there_is_no_before() {
    let repo = Repo::new(
        CONFIG,
        &[
            (".gitignore", ".runs/\n"),
            ("record.sh", "exit 3\n"),
            ("src/color.txt", "red"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    let counter = repo.path(".runs/screens").to_string_lossy().to_string();
    repo.branch("feat/fix-recorder");
    repo.write("record.sh", RECORD);
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    assert!(out.ok, "{}", out.stderr);
    assert!(
        out.stdout
            .contains("no before (the check fails on the base commit"),
        "{}",
        out.stdout
    );
    // Without a before every picture is new, so nobody merges them unseen.
    assert!(out.stdout.contains("2 new"), "{}", out.stdout);
    let status = repo.fz_env(&[], &[("COUNTER", &counter)]);
    let (before, after) = files_of(&status, "home.png");
    assert!(before.is_none(), "{}", status.stdout);
    assert!(after.unwrap().is_file(), "{}", status.stdout);
}

fn ran(repo: &Repo, counter: &str, args: &[&str]) -> common::Output {
    repo.fz_env(args, &[("COUNTER", counter)])
}

#[test]
fn a_base_another_command_uses_is_not_removed() {
    let (repo, counter) = repo();
    repo.commit("blue");
    let base = |repo: &Repo| repo.git(&["merge-base", "HEAD", "main"])[..12].to_string();
    let run = |repo: &Repo| {
        let out = repo.fz_env(&["run"], &[("COUNTER", &counter)]);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    };
    // Moves the base: a new commit on main, merged into the branch.
    let advance = |repo: &Repo, n: usize| {
        repo.git(&["checkout", "--quiet", "main"]);
        repo.write(&format!("src/n{n}.txt"), "x");
        repo.commit("more");
        repo.git(&["checkout", "--quiet", "feat/blue"]);
        repo.git(&["merge", "--quiet", "--no-edit", "main"]);
    };
    run(&repo);
    let first = base(&repo);
    let bases = repo.bases();
    let held = bases.join("holds").join(&first);
    let hold = std::fs::File::open(&held).unwrap();
    hold.lock_shared().unwrap();

    // Three newer bases would push it out, but another command still holds it.
    for n in 0..3 {
        advance(&repo, n);
        run(&repo);
    }
    let dir = bases.join("checkouts").join(&first);
    assert!(dir.exists(), "a held base was removed");

    drop(hold);
    advance(&repo, 3);
    run(&repo);
    assert!(
        !dir.exists(),
        "a base nobody holds stays after three newer ones"
    );
}

#[test]
fn the_base_checkout_lives_outside_the_repository() {
    // Tools refuse files below `.git` (Vite's dev server answers 403 there), so a base
    // checkout there would take no pictures.
    let (repo, counter) = repo();
    repo.write(
        "record.sh",
        &format!("case \"$PWD\" in */.git/*) exit 9;; esac\n{RECORD}"),
    );
    repo.commit("guard");
    repo.git(&["checkout", "--quiet", "main"]);
    repo.write(
        "record.sh",
        &format!("case \"$PWD\" in */.git/*) exit 9;; esac\n{RECORD}"),
    );
    repo.commit("guard");
    repo.git(&["checkout", "--quiet", "feat/blue"]);
    repo.git(&["merge", "--quiet", "--no-edit", "main"]);
    let out = repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("look screens: 1 changed, 1 new, 1 same"),
        "{}",
        out.stdout
    );
    let checkouts: Vec<_> = std::fs::read_dir(repo.bases().join("checkouts"))
        .unwrap()
        .collect();
    assert_eq!(checkouts.len(), 1, "one base checkout in the user cache");
    assert!(!repo.path(".git/fearlezz/base").exists());
}

#[test]
fn a_base_that_passed_without_pictures_is_called_suspicious() {
    let repo = Repo::new(
        CONFIG,
        &[
            (".gitignore", ".runs/\n"),
            ("record.sh", "echo run >> \"$COUNTER\"\n"),
            ("src/color.txt", "red"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    let counter = repo.path(".runs/screens").to_string_lossy().to_string();
    repo.branch("feat/record");
    repo.write("record.sh", RECORD);
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz_env(&["run"], &[("COUNTER", &counter)]);
    assert!(out.ok, "{}", out.stderr);
    assert!(out.stdout.contains("look screens: 2 new"), "{}", out.stdout);
    assert!(
        out.stdout
            .contains("the base run passed without any pictures"),
        "{}",
        out.stdout
    );
}

/// Films a tool writes into a folder, such as Playwright videos.
const WRITE_FILMS: &str = r#"set -e
mkdir -p "$FEARLEZZ_OUT/films/home"
ffmpeg -v error -nostdin -f lavfi -i "color=c=white:s=64x48:r=10:d=1" -vf "drawbox=x=$(cat src/x.txt):y=10:w=20:h=20:color=blue:t=fill" "$FEARLEZZ_OUT/films/home/video.gif"
"#;

#[test]
fn films_can_be_named_by_a_glob_in_the_proof_folder() {
    let repo = Repo::new(
        r#"
[check.screens]
run = "sh record.sh"
stage = "look"
inputs = ["src/**", "record.sh"]
films = "films/**/*.gif"
"#,
        &[("record.sh", WRITE_FILMS), ("src/x.txt", "5")],
    );
    repo.branch("feat/move");
    repo.write("src/x.txt", "35");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look screens: 1 changed"),
        "{}",
        out.stdout
    );
    // A film keeps its extension in the look, so a still of the same screen never shares its
    // name, nor its verdicts and notes.
    assert!(
        out.stdout.contains("home/video.gif: changed"),
        "{}",
        out.stdout
    );
    let status = repo.fz(&["--check", "screens"]);
    assert!(
        status.stdout.contains("\"id\": \"home/video\"")
            && status.stdout.contains("\"kind\": \"film\""),
        "{}",
        status.stdout
    );
}

/// A film whose box shows after a load that takes `src/load.txt` seconds, with a mark where the
/// load ends when `src/mark.txt` says `yes`, or the load a free span when it says `free`, which
/// ends a sixth of the load before the box shows.
const WRITE_MARKED_FILM: &str = r#"set -e
mkdir -p "$FEARLEZZ_OUT/films/home"
load=$(cat src/load.txt)
ffmpeg -v error -nostdin -f lavfi -i "color=c=white:s=64x48:r=10:d=$(awk "BEGIN{print $load + 1}")" -vf "drawbox=x=5:y=10:w=20:h=20:color=blue:t=fill:enable='gte(t,$load)'" "$FEARLEZZ_OUT/films/home/video.gif"
if [ "$(cat src/mark.txt)" = yes ]; then
  echo "{\"kind\":\"mark\",\"film\":\"films/home/video.gif\",\"name\":\"loaded\",\"at\":$load}" >> "$FEARLEZZ_OUT/proof.jsonl"
fi
if [ "$(cat src/mark.txt)" = free ]; then
  echo "{\"kind\":\"span\",\"film\":\"films/home/video.gif\",\"name\":\"loading\",\"start\":0,\"end\":$(awk "BEGIN{print $load * 5 / 6}"),\"timing\":\"free\"}" >> "$FEARLEZZ_OUT/proof.jsonl"
fi
"#;

fn marked_film_after(load: &str, mark: &str) -> String {
    let repo = Repo::new(
        r#"
[check.screens]
run = "sh record.sh"
stage = "look"
inputs = ["src/**", "record.sh"]
films = "films/**/*.gif"
"#,
        &[
            ("record.sh", WRITE_MARKED_FILM),
            ("src/load.txt", "0.3"),
            ("src/mark.txt", mark),
        ],
    );
    repo.branch("feat/slow");
    repo.write("src/load.txt", load);
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    out.stdout
}

#[test]
fn a_film_that_loads_longer_before_its_mark_looks_the_same() {
    let unmarked = marked_film_after("0.8", "no");
    assert!(
        unmarked.contains("look screens: 1 timing"),
        "without a mark the late box is a change of timing: {unmarked}"
    );
    let marked = marked_film_after("0.8", "yes");
    assert!(
        marked.contains("look screens: 1 same"),
        "timed from its mark the film is the same: {marked}"
    );
}

/// What the final stage says when the box of the marked film shows after a load of `load`
/// seconds instead of 0.3, with what `mark` makes its recorder say of the load.
fn final_stage_with_load(load: &str, mark: &str) -> String {
    let repo = Repo::new(
        r#"
[check.screens]
run = "sh record.sh"
stage = "look"
inputs = ["src/**", "record.sh"]
films = "films/**/*.gif"
"#,
        &[
            ("record.sh", WRITE_MARKED_FILM),
            ("src/load.txt", "0.3"),
            ("src/mark.txt", mark),
        ],
    );
    repo.branch("feat/slow");
    repo.write("src/load.txt", load);
    repo.commit("slower");
    repo.fz(&["run", "--stage", "merge", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    out.stdout
}

#[test]
fn a_film_only_a_little_late_waits_for_nobody_and_a_much_slower_one_does() {
    let late = final_stage_with_load("0.8", "no");
    assert!(late.contains("look screens: 1 timing"), "{late}");
    assert!(
        !late.contains("a person reviews them"),
        "half a second later is within the timing budget: {late}"
    );
    let slow = final_stage_with_load("1.8", "no");
    assert!(slow.contains("look screens: 1 timing"), "{slow}");
    assert!(
        slow.contains("1 picture changed (screens): a person reviews them on the pull request"),
        "a second and a half later is past the budget: {slow}"
    );
    let free = final_stage_with_load("1.8", "free");
    assert!(free.contains("look screens: 1 timing"), "{free}");
    assert!(
        free.contains("1.30 s to 2.80 s, +0.25 s outside free spans"),
        "it says how much of that is no load: {free}"
    );
    assert!(
        !free.contains("a person reviews them"),
        "a load the check called free makes no film late: {free}"
    );
}

#[test]
fn flaky_pictures_are_shown_apart() {
    let repo = Repo::new(
        &format!("{CONFIG}flaky = [\"home.png\"]\n"),
        &[
            (".gitignore", ".runs/\n"),
            ("record.sh", RECORD),
            ("src/color.txt", "red"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    let counter = repo.path(".runs/screens").to_string_lossy().to_string();
    repo.branch("feat/blue");
    repo.write("src/color.txt", "blue");
    repo.commit("blue");
    ran(&repo, &counter, &["run", "--stage", "merge", "--no-run"]);
    let out = ran(&repo, &counter, &["run"]);
    assert!(
        out.stdout.contains("look screens: 1 same, 1 flaky"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("home.png (flaky): changed"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("pictures changed"), "{}", out.stdout);
    assert_eq!(
        out.last_line(),
        "next: all proof is in: ready to merge",
        "{}",
        out.stdout
    );
}

/// Stands in for Playwright: `toHaveScreenshot` writes each still under the snapshot path the
/// project's config points into `$FEARLEZZ_OUT`, and the JUnit reporter counts the tests.
const FAKE_PLAYWRIGHT: &str = r#"#!/bin/sh
set -e
echo "$*" >> "$FEARLEZZ_OUT/args"
mkdir -p "$FEARLEZZ_OUT/stills/desktop"
ffmpeg -v error -nostdin -f lavfi -i "color=c=$(cat src/color.css):s=64x48" -frames:v 1 "$FEARLEZZ_OUT/stills/desktop/home.png"
# The junit reporter's outputFile, as the piece's playwright.config lines set it.
echo '<testsuites><testsuite tests="1"><testcase name="home"/></testsuite></testsuites>' > "$FEARLEZZ_OUT/junit.xml"
"#;

#[test]
fn the_playwright_piece_compares_the_stills_playwright_writes() {
    let repo = Repo::new(
        "use = [\"playwright\"]\n",
        &[
            (".gitignore", "node_modules/\n"),
            ("src/color.css", "red"),
            ("package-lock.json", "{}"),
        ],
    );
    // Installed in the main checkout only, as npm does; the piece clones it into the base.
    executable(&repo.path("node_modules/.bin/playwright"), FAKE_PLAYWRIGHT);
    repo.branch("feat/blue");
    repo.write("src/color.css", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look playwright: 1 changed"),
        "{}",
        out.stdout
    );
    let status = repo.fz(&["--check", "playwright"]);
    assert!(status.stdout.contains("\"tests\": 1"), "{}", status.stdout);
    // A plain tool command: the reporters live in playwright.config, not in shell syntax.
    let result: serde_json::Value = serde_json::from_str(&status.stdout).unwrap();
    let args = result["dir"]
        .as_str()
        .map(|dir| std::fs::read_to_string(std::path::Path::new(dir).join("args")).unwrap());
    assert_eq!(
        args.as_deref(),
        Some("test --update-snapshots=all\n"),
        "{}",
        status.stdout
    );
    assert!(
        status.stdout.contains("\"id\": \"desktop/home\""),
        "{}",
        status.stdout
    );
}

/// A tool that writes its pictures into a folder (Playwright's `toHaveScreenshot` with its
/// snapshot path in `$FEARLEZZ_OUT`) needs no `proof.jsonl`: `stills` names them by glob.
const WRITE_FILES: &str = r#"set -e
still() {
  mkdir -p "$(dirname "$FEARLEZZ_OUT/stills/$1")"
  ffmpeg -v error -nostdin -f lavfi -i "color=c=$2:s=64x48" -frames:v 1 "$FEARLEZZ_OUT/stills/$1.png"
}
still desktop/home "$(cat src/color.txt)"
still mobile/home white
if [ -e src/extra ]; then still desktop/extra green; fi
"#;

#[test]
fn stills_can_be_named_by_a_glob_in_the_proof_folder() {
    let repo = Repo::new(
        r#"
[check.screens]
run = "sh record.sh"
stage = "look"
inputs = ["src/**", "record.sh"]
stills = "stills/**/*.png"
"#,
        &[("record.sh", WRITE_FILES), ("src/color.txt", "red")],
    );
    repo.branch("feat/blue");
    repo.write("src/color.txt", "blue");
    repo.write("src/extra", "");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("look screens: 1 changed, 1 new, 1 same"),
        "{}",
        out.stdout
    );
    let status = repo.fz(&["--check", "screens"]);
    // Named by the path below the glob's fixed part, without the extension.
    for id in ["desktop/home", "mobile/home", "desktop/extra"] {
        assert!(
            status.stdout.contains(&format!("\"id\": \"{id}\"")),
            "{id}: {}",
            status.stdout
        );
    }
}

/// The stills check of `stills_can_be_named_by_a_glob_in_the_proof_folder`, with `stills`.
fn stills_config(stills: &str) -> String {
    format!(
        "\n[check.screens]\nrun = \"sh record.sh\"\nstage = \"look\"\ninputs = [\"src/**\", \
         \"record.sh\"]\n{stills}\n"
    )
}

/// A repository whose check writes stills named by `stills/**/*.png`, on a branch.
fn stills_repo() -> Repo {
    let repo = Repo::new(
        &stills_config("stills = \"stills/**/*.png\""),
        &[("record.sh", WRITE_FILES), ("src/color.txt", "red")],
    );
    repo.branch("feat/change");
    repo
}

/// `fearlezz.toml` with `stills` as given, as `Repo::new` writes it.
fn write_config(repo: &Repo, stills: &str) {
    repo.write(
        "fearlezz.toml",
        &format!(
            "{}\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
            stills_config(stills)
        ),
    );
}

#[test]
fn changing_only_the_stills_glob_runs_the_check_again() {
    let repo = stills_repo();
    repo.write("src/color.txt", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let first = repo.fz(&["run"]);
    assert!(first.ok, "{}\n{}", first.stdout, first.stderr);
    write_config(&repo, "stills = \"stills/desktop/*.png\"");
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains(", 0 reused"), "{}", out.stdout);
    let status = repo.fz(&["--check", "screens"]);
    assert!(
        !status.stdout.contains("\"id\": \"mobile/home\""),
        "{}",
        status.stdout
    );
}

#[test]
fn a_change_that_removes_every_picture_shows_them_gone() {
    let repo = stills_repo();
    repo.write("record.sh", "true\n");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look screens: 2 gone"),
        "{}",
        out.stdout
    );
    let status = repo.fz(&[]);
    let (before, after) = files_of(&status, "desktop/home");
    assert!(before.unwrap().is_file(), "{}", status.stdout);
    assert!(after.is_none(), "{}", status.stdout);
}

#[test]
fn a_picture_whose_name_does_not_fit_its_checks_pattern_is_a_finding() {
    // `mobile/home` does not start with `desktop/`.
    let names = "stills = \"stills/**/*.png\"\nnames = \"desktop/{screen}\"";
    let repo = Repo::new(
        &stills_config(names),
        &[("record.sh", WRITE_FILES), ("src/color.txt", "red")],
    );
    repo.branch("feat/change");
    repo.write("src/color.txt", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "a flag never fails: {}\n{}", out.stdout, out.stderr);
    let line = out
        .lines()
        .into_iter()
        .find(|l| l.contains("  names  "))
        .unwrap_or_else(|| panic!("no names finding: {}", out.stdout));
    assert!(line.contains("flag fearlezz.toml"), "{line}");
    assert!(line.contains("mobile/home"), "{line}");
    assert!(line.contains("desktop/{screen}"), "{line}");
    assert!(
        out.stdout.contains("rename the picture"),
        "the fix says what to do: {}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("desktop/home does not fit"),
        "{}",
        out.stdout
    );

    // The level is the project's, by `[lints.fearlezz] names`.
    write_config(&repo, names);
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &format!("{config}\n[lints.fearlezz]\nnames = \"gate\"\n"),
    );
    let out = repo.fz(&["run"]);
    assert!(!out.ok, "a gate fails: {}", out.stdout);
    assert!(out.stdout.contains("gate fearlezz.toml"), "{}", out.stdout);
}

#[test]
fn a_check_without_pictures_whose_base_cannot_run_says_nothing_of_a_look() {
    let repo = Repo::new(
        &format!(
            "{}\n[env]\nprepare = \"test ! -e src/broken\"\n",
            stills_config("stills = \"stills/**/*.png\"")
        ),
        &[
            ("record.sh", "true\n"),
            ("src/color.txt", "red"),
            ("src/broken", "\n"),
        ],
    );
    repo.branch("feat/change");
    repo.remove("src/broken");
    repo.write("src/color.txt", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("look screens"), "{}", out.stdout);
}

#[test]
fn a_check_without_pictures_on_the_same_inputs_as_the_base_says_nothing_of_a_look() {
    let repo = Repo::new(
        &stills_config("stills = \"stills/**/*.png\""),
        &[("record.sh", "true\n"), ("src/color.txt", "red")],
    );
    repo.branch("feat/change");
    repo.write("notes.txt", "\n");
    let out = repo.fz(&["run", "screens"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("look screens"), "{}", out.stdout);
}

#[test]
fn a_rebase_onto_a_new_base_compares_the_pictures_again() {
    let repo = stills_repo();
    repo.write("src/color.txt", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let first = repo.fz(&["run"]);
    assert!(first.ok, "{}\n{}", first.stdout, first.stderr);
    repo.commit("feat: blue");
    // The base branch moves on without touching what the check reads.
    repo.git(&["switch", "-q", "main"]);
    repo.write("README", "\n");
    repo.commit("Add a readme");
    repo.git(&["switch", "-q", "feat/change"]);
    repo.git(&["rebase", "-q", "main"]);
    let status = repo.fz(&[]);
    assert!(
        status.last_line().starts_with("next: fearlezz run"),
        "{}",
        status.stdout
    );
    let again = repo.fz(&["run"]);
    assert!(again.ok, "{}\n{}", again.stdout, again.stderr);
    assert!(
        again.stdout.contains("look screens: 1 changed"),
        "{}",
        again.stdout
    );
}

#[test]
fn dropping_the_stills_glob_weakens_the_proof() {
    let repo = stills_repo();
    write_config(&repo, "");
    repo.commit("drop the stills");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("it no longer takes stills by stills/**/*.png"),
        "{}",
        out.stdout
    );
}

#[test]
fn narrowing_the_stills_glob_weakens_the_proof() {
    let repo = stills_repo();
    write_config(&repo, "stills = \"stills/desktop/*.png\"");
    repo.commit("fewer stills");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(
            "it takes stills by another glob (stills/**/*.png, now stills/desktop/*.png)"
        ),
        "{}",
        out.stdout
    );
}

#[test]
fn lowering_the_level_of_names_that_do_not_fit_weakens_the_proof() {
    let names = |level: &str| {
        format!(
            "{}\n[lints.fearlezz]\nnames = \"{level}\"\n\n[settings.skill]\nagents = \
             []\n\n[settings.hooks]\nagents = []\n",
            stills_config("stills = \"stills/**/*.png\"\nnames = \"{viewport}/{screen}\"")
        )
    };
    let repo = Repo::with_skill(
        &names("gate"),
        &[("record.sh", WRITE_FILES), ("src/color.txt", "red")],
    );
    repo.branch("feat/milder");
    repo.write("fearlezz.toml", &names("hint"));
    repo.commit("names hint");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("a picture name that does not fit names goes from gate to hint"),
        "{}",
        out.stdout
    );
}

#[test]
fn another_pattern_while_names_that_do_not_fit_fail_weakens_the_proof() {
    let config = |pattern: &str| {
        format!(
            "{}\n[lints.fearlezz]\nnames = \"gate\"\n\n[settings.skill]\nagents = \
             []\n\n[settings.hooks]\nagents = []\n",
            stills_config(&format!(
                "stills = \"stills/**/*.png\"\nnames = \"{pattern}\""
            ))
        )
    };
    let repo = Repo::with_skill(
        &config("{viewport}/{screen}"),
        &[("record.sh", WRITE_FILES), ("src/color.txt", "red")],
    );
    repo.branch("feat/looser");
    repo.write("fearlezz.toml", &config("{screen}"));
    repo.commit("any name fits");
    let out = repo.fz(&["run", "--ci"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(
            "it names its pictures by another pattern ({viewport}/{screen}, now {screen})"
        ),
        "{}",
        out.stdout
    );
}

#[test]
fn the_base_commit_is_prepared_with_its_own_env_for_the_look() {
    let repo = stills_repo();
    // The change adds a prepare step that needs a folder only the change has.
    repo.write(
        "fearlezz.toml",
        &format!(
            "{}\n[env]\nprepare = \"test -d newdir\"\n\n[settings.skill]\nagents = \
             []\n\n[settings.hooks]\nagents = []\n",
            stills_config("stills = \"stills/**/*.png\"")
        ),
    );
    repo.write("newdir/keep", "\n");
    repo.write("src/color.txt", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look screens: 1 changed"),
        "{}",
        out.stdout
    );
}

#[test]
fn the_base_commit_runs_in_its_own_shell_for_the_look() {
    let repo = stills_repo();
    // The change adds a shell that needs a folder only the change has.
    repo.write(
        "fearlezz.toml",
        &format!(
            "{}\n[env]\nshell = \"test -d newdir &&\"\n\n[settings.skill]\nagents = \
             []\n\n[settings.hooks]\nagents = []\n",
            stills_config("stills = \"stills/**/*.png\"")
        ),
    );
    repo.write("newdir/keep", "\n");
    repo.write("src/color.txt", "blue");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look screens: 1 changed"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_push_to_the_default_branch_sends_its_pictures_as_taken() {
    let repo = Repo::new(
        CONFIG,
        &[
            (".gitignore", ".runs/\n"),
            ("record.sh", RECORD),
            ("src/color.txt", "red"),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    let counter = repo.path(".runs/screens").to_string_lossy().to_string();
    // The merged pull request lands on main: the push's base is its own commit.
    repo.write("src/color.txt", "blue");
    repo.commit("feat: blue");
    let event = repo.path(".runs/event.json");
    std::fs::write(
        &event,
        serde_json::json!({"repository": {"default_branch": "main"}}).to_string(),
    )
    .unwrap();
    let proof_dir = repo.path(".runs/proof");
    let out = repo.fz_env(
        &["run", "--ci", "--proof", proof_dir.to_str().unwrap()],
        &[
            ("COUNTER", &counter),
            ("GITHUB_EVENT_NAME", "push"),
            ("GITHUB_REF", "refs/heads/main"),
            ("GITHUB_EVENT_PATH", event.to_str().unwrap()),
        ],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("look screens: a push to main, its pictures sent as taken; 2 new"),
        "{}",
        out.stdout
    );
    // The pull request already showed what changed: nothing runs on a base.
    assert_eq!(runs(std::path::Path::new(&counter)), 1);
    let proof: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(proof_dir.join("proof.json")).unwrap())
            .unwrap();
    let items = proof["looks"][0]["items"].as_array().expect("a look");
    let names: Vec<&str> = items.iter().filter_map(|i| i["name"].as_str()).collect();
    assert_eq!(names, ["about.png", "home.png"], "{proof:#}");
    for item in items {
        assert!(
            item["after"].is_string(),
            "each picture as taken: {proof:#}"
        );
        assert!(item["before"].is_null(), "no before: {proof:#}");
    }
}

#[test]
fn a_push_to_another_branch_still_compares_with_its_base() {
    let (repo, counter) = repo();
    repo.commit("feat: blue");
    let event = repo.path(".runs/event.json");
    std::fs::write(
        &event,
        serde_json::json!({"repository": {"default_branch": "main"}}).to_string(),
    )
    .unwrap();
    let out = repo.fz_env(
        &["run", "--ci"],
        &[
            ("COUNTER", &counter),
            ("GITHUB_EVENT_NAME", "push"),
            ("GITHUB_REF", "refs/heads/feat/blue"),
            ("GITHUB_EVENT_PATH", event.to_str().unwrap()),
        ],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("look screens: 1 changed, 1 new, 1 same"),
        "{}",
        out.stdout
    );
}

// Which ffmpeg compares

/// A check that writes one still without ffmpeg: 64 by 48 pixels of the colour
/// `src/color.txt` names, as a plain PPM.
const PIXEL: &str = r#"
[check.screens]
run = "{ printf 'P3\\n64 48\\n255\\n'; yes \"$(cat src/color.txt)\" | head -n 3072; } > \"$FEARLEZZ_OUT/home.ppm\" && echo '{\"kind\":\"still\",\"file\":\"home.ppm\"}' >> \"$FEARLEZZ_OUT/proof.jsonl\""
stage = "look"
"#;

/// A repository whose change turns the still from red to blue, ready to run the look.
fn pixel_repo(config: &str, env: &[(&str, &str)]) -> Repo {
    let repo = Repo::new(config, &[("src/color.txt", "255 0 0")]);
    repo.branch("feat/blue");
    repo.write("src/color.txt", "0 0 255");
    repo.fz_env(&["run", "--stage", "look", "--no-run"], env);
    repo
}

/// Where `tool` is on the test's own PATH.
fn on_path(tool: &str) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    std::env::split_paths(&path)
        .map(|dir| dir.join(tool))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("{tool} is needed for this test"))
}

/// A folder with `script` as an executable called `name`.
fn tool(dir: &std::path::Path, name: &str, script: &str) {
    let path = dir.join(name);
    executable(&path, script);
}

/// A folder holding ffmpeg and ffprobe that run `before`, then the real program, and `calls`,
/// the file each call is written to.
fn wrapped(before: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let calls = dir.path().join("calls");
    for name in ["ffmpeg", "ffprobe"] {
        tool(
            dir.path(),
            name,
            &format!(
                "#!/bin/sh\n{before}\necho \"{name} $*\" >> '{}'\nexec '{}' \"$@\"\n",
                calls.display(),
                on_path(name).display()
            ),
        );
    }
    (dir, calls)
}

/// A shell that puts `dir` in front of PATH.
fn shell_with(dir: &std::path::Path) -> String {
    format!("\n[env]\nshell = 'env \"PATH={}:$PATH\"'\n", dir.display())
}

/// Asserts the look compared with the ffmpeg whose calls are written to `calls`.
fn compared_with(out: &common::Output, calls: &std::path::Path) {
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look screens: 1 changed"),
        "{}",
        out.stdout
    );
    let calls = std::fs::read_to_string(calls).unwrap_or_default();
    assert!(calls.contains("ffprobe -v error"), "{calls}");
    assert!(calls.contains("ffmpeg -v error -i"), "{calls}");
}

/// A devenv project keeps ffmpeg in its shell, not on the PATH Fearlezz runs with; Fearlezz
/// asks the shell once and compares with that ffmpeg.
#[test]
fn pictures_are_compared_with_the_ffmpeg_of_the_project_shell() {
    let (tools, calls) = wrapped("");
    let repo = pixel_repo(&format!("{PIXEL}{}", shell_with(tools.path())), &[]);
    compared_with(&repo.fz(&["run"]), &calls);
}

/// A shell may print a banner of its own before the answer, such as a path it entered.
#[test]
fn a_shell_that_prints_a_banner_still_names_its_ffmpeg() {
    let (tools, calls) = wrapped("");
    tool(
        tools.path(),
        "banner",
        &format!(
            "#!/bin/sh\necho /nix/store/the-shell-banner\necho entering the shell\nPATH='{}':\"$PATH\" exec \"$@\"\n",
            tools.path().display()
        ),
    );
    let config = format!(
        "{PIXEL}\n[env]\nshell = '{}'\n",
        tools.path().join("banner").display()
    );
    let repo = pixel_repo(&config, &[]);
    compared_with(&repo.fz(&["run"]), &calls);
}

/// The project chooses which ffmpeg runs, so that ffmpeg sees what a check sees and never
/// Fearlezz's own secrets.
#[test]
fn the_project_ffmpeg_never_sees_the_secrets_fearlezz_holds() {
    let seen = tempfile::tempdir().unwrap();
    let env_file = seen.path().join("env");
    let (tools, calls) = wrapped(&format!("env >> '{}'", env_file.display()));
    let repo = pixel_repo(&format!("{PIXEL}{}", shell_with(tools.path())), &[]);
    let out = repo.fz_env(
        &["run"],
        &[
            ("OP_SERVICE_ACCOUNT_TOKEN", "op-token-of-fearlezz"),
            ("ACTIONS_ID_TOKEN_REQUEST_TOKEN", "oidc-token-of-fearlezz"),
        ],
    );
    compared_with(&out, &calls);
    let env = std::fs::read_to_string(&env_file).unwrap();
    assert!(env.contains("PATH="), "{env}");
    assert!(!env.contains("op-token-of-fearlezz"), "{env}");
    assert!(!env.contains("oidc-token-of-fearlezz"), "{env}");
}

/// A PATH of only the programs the pixel check and git need, with no ffmpeg.
fn bare_path() -> (tempfile::TempDir, String) {
    let bin = tempfile::tempdir().unwrap();
    for name in ["sh", "git", "cat", "env", "yes", "head"] {
        std::os::unix::fs::symlink(on_path(name), bin.path().join(name)).unwrap();
    }
    let path = bin.path().to_str().unwrap().to_string();
    (bin, path)
}

/// A shell that fails when Fearlezz asks it for ffmpeg says why in the error, not only that
/// ffmpeg is missing.
#[test]
fn a_shell_that_fails_to_answer_says_why() {
    let (bin, path) = bare_path();
    // Starts the checks, which get FEARLEZZ_OUT, and fails for Fearlezz's own question.
    tool(
        bin.path(),
        "picky",
        "#!/bin/sh\n[ -n \"$FEARLEZZ_OUT\" ] || { echo 'picky: no environment to open' >&2; exit 3; }\nexec \"$@\"\n",
    );
    let env = [("PATH", path.as_str())];
    let repo = pixel_repo(&format!("{PIXEL}\n[env]\nshell = \"picky\"\n"), &env);
    let out = repo.fz_env(&["run"], &env);
    let all = format!("{}\n{}", out.stdout, out.stderr);
    assert!(all.contains("picky: no environment to open"), "{all}");
    assert!(all.contains("nor on PATH"), "{all}");
}

/// With no ffmpeg in the project's shell or on PATH, the look says what to do.
#[test]
fn a_look_without_ffmpeg_says_to_add_it_to_the_shell() {
    let (_bin, path) = bare_path();
    let env = [("PATH", path.as_str())];
    let repo = pixel_repo(&format!("{PIXEL}\n[env]\nshell = \"env\"\n"), &env);
    let out = repo.fz_env(&["run"], &env);
    let all = format!("{}\n{}", out.stdout, out.stderr);
    assert!(
        all.contains("found them neither in the project's shell (`env`) nor on PATH"),
        "{all}"
    );
    assert!(
        all.contains("add ffmpeg to the project's shell, or install it"),
        "{all}"
    );
}

#[test]
fn two_pictures_of_one_name_fail_the_check() {
    let repo = Repo::new(
        r#"
[check.screens]
run = "sh shoot.sh"
stage = "working"
stills = "stills/*"
"#,
        &[(
            "shoot.sh",
            "mkdir -p \"$FEARLEZZ_OUT/stills\" && printf a > \"$FEARLEZZ_OUT/stills/home.png\" && printf b > \"$FEARLEZZ_OUT/stills/home.jpg\"\n",
        )],
    );
    let out = repo.fz(&["run", "screens"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("two pictures are both named home: give each its own file name"),
        "{}",
        out.stdout
    );
}

/// Three stills of buttons: `one` and `two` with a button at other places, `three` with one
/// more button below it. The change recolours every button and, in `three`, the button below
/// too.
const BUTTONS: &str = r#"set -e
button() {
  ffmpeg -v error -nostdin -f lavfi -i "color=c=white:s=200x120,drawbox=x=$2:y=20:w=40:h=20:color=$3:t=fill$4" \
    -frames:v 1 "$FEARLEZZ_OUT/$1.png"
  echo "{\"kind\":\"still\",\"file\":\"$1.png\"}" >> "$FEARLEZZ_OUT/proof.jsonl"
}
c="$(cat src/button.txt)"
below="$(cat src/below.txt)"
button one 20 "$c" ""
button two 130 "$c" ""
button three 20 "$c" ",drawbox=x=20:y=80:w=40:h=20:color=$below:t=fill"
"#;

/// The still on which most changed says which others a look at it answers for, and they name it,
/// so a person judges them once.
#[test]
fn stills_one_look_answers_for_are_named_together() {
    let repo = Repo::new(
        "[check.screens]\nrun = \"sh buttons.sh\"\nstage = \"look\"\n",
        &[
            ("buttons.sh", BUTTONS),
            ("src/button.txt", "red"),
            ("src/below.txt", "black"),
        ],
    );
    repo.branch("feat/blue");
    repo.write("src/button.txt", "blue");
    repo.write("src/below.txt", "green");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look screens: 3 changed"),
        "{}",
        out.stdout
    );
    let line = |name: &str| {
        out.lines()
            .into_iter()
            .find(|l| l.trim_start().starts_with(&format!("{name}:")))
            .unwrap_or_else(|| panic!("no line for {name}: {}", out.stdout))
    };
    assert!(
        line("three.png").ends_with("; also shows all that changed on one.png and two.png"),
        "{}",
        out.stdout
    );
    for less in ["one.png", "two.png"] {
        assert!(
            line(less).ends_with("; all that changed on it shows on three.png"),
            "{}",
            out.stdout
        );
    }
}

/// A check that ends well and lists `line` after a picture that can be read.
fn listing(line: &str) -> Repo {
    let repo = Repo::new(
        "[check.screens]\nrun = \"sh list.sh\"\nstage = \"working\"\n",
        &[
            (
                "list.sh",
                "echo shot > \"$FEARLEZZ_OUT/home.txt\"\n\
                 echo '{\"kind\":\"text\",\"file\":\"home.txt\"}' > \"$FEARLEZZ_OUT/proof.jsonl\"\n\
                 cat line.txt >> \"$FEARLEZZ_OUT/proof.jsonl\"\n",
            ),
            ("line.txt", "\n"),
        ],
    );
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("line.txt", line);
    repo
}

/// The picture it names would be missing without a word.
#[test]
fn a_proof_line_nobody_can_read_fails_the_check() {
    for line in [
        "{\"kind\":\"still\",\"file\":\"ab",
        "[]",
        "{\"file\":\"about.png\"}",
        "{\"kind\":\"still\"}",
        "{\"kind\":\"film\",\"file\":3}",
        "{\"kind\":\"text\",\"path\":\"about.txt\"}",
    ] {
        let out = listing(line).fz(&["run", "screens"]);
        assert!(!out.ok, "{line}: {}", out.stdout);
        assert!(
            out.stdout.contains("fail screens: proof.jsonl line 2: "),
            "{line}: {}",
            out.stdout
        );
    }
}

#[test]
fn proof_lines_of_other_kinds_and_empty_ones_pass() {
    for line in [
        "",
        "\n\n",
        "{\"kind\":\"trace\"}\n",
        "{\"kind\":\"start\",\"film\":\"a.webm\",\"wall\":1}\n",
    ] {
        let out = listing(line).fz(&["run", "screens"]);
        assert!(out.ok, "{line}: {}\n{}", out.stdout, out.stderr);
    }
}

/// A Fearlezz from before such a line failed its check kept the run as a pass.
#[test]
fn a_kept_pass_with_a_proof_line_nobody_can_read_is_not_reused() {
    let repo = listing("{\"kind\":\"still\",\"file\":\"ab");
    assert!(!repo.fz(&["run", "screens"]).ok);
    let mut kept = 0;
    for key in std::fs::read_dir(repo.path(".git/fearlezz/results")).unwrap() {
        for file in std::fs::read_dir(key.unwrap().path()).into_iter().flatten() {
            let file = file.unwrap().path();
            if file.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let mut run: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            if run["outcome"] == "failed" {
                run["outcome"] = "passed".into();
                run["why"] = serde_json::Value::Null;
                std::fs::write(&file, run.to_string()).unwrap();
                kept += 1;
            }
        }
    }
    assert_eq!(kept, 1);
    let out = repo.fz(&["run", "screens"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("fail screens: proof.jsonl line 2: "),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("unstable"), "{}", out.stdout);
}

/// The change that repairs a broken line asks nobody to look at the pictures beside it.
#[test]
fn a_proof_line_nobody_can_read_on_the_base_leaves_its_other_pictures_to_compare() {
    let repo = listing("");
    repo.git(&["switch", "-q", "main"]);
    repo.write("line.txt", "{\"kind\":\"still\",\"file\":\"ab");
    repo.commit("a list that breaks off");
    repo.branch("fix/list");
    repo.write("line.txt", "\n");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let out = repo.fz(&["run", "screens"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("look screens: 1 same"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("no before"), "{}", out.stdout);
}

/// Nor does a JUnit report cut short there take the pictures beside it away.
#[test]
fn a_junit_report_cut_short_on_the_base_leaves_its_pictures_to_compare() {
    let repo = listing("");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let list = std::fs::read_to_string(repo.path("list.sh")).unwrap();
    let tests = |end: &str| {
        format!("{list}\necho '<testsuite><testcase name=\"a\"/>{end}' > $FEARLEZZ_OUT/junit.xml\n")
    };
    repo.git(&["switch", "-q", "main"]);
    let counted = config.replace("stage = ", "tests = \"junit\"\nstage = ");
    repo.write("fearlezz.toml", &counted);
    repo.write("list.sh", &tests(""));
    repo.commit("a test report that breaks off");
    repo.branch("fix/report");
    repo.write("list.sh", &tests("</testsuite>"));
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let out = repo.fz(&["run", "screens"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let look = "look screens: 1 same";
    assert!(out.stdout.contains(look), "{}", out.stdout);
}
