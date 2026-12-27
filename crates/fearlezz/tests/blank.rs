//! A picture or film with nothing on it is a warning: the proof still passes, and says that it
//! does not show the screen.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;

const CONFIG: &str = r#"
[check.screens]
run = "sh record.sh"
stage = "look"
"#;

/// Takes the pictures `src/pictures.sh` lists: `still <file> <colour> [filter]` and
/// `film <file> <colour> [filter]`, each a canvas of that colour with the filter drawn on it.
const RECORD: &str = r#"set -e
take() {
  ffmpeg -v error -nostdin -f lavfi -i "color=c=$3:s=160x120:r=10:d=$4" -vf "${5:-null}" $6 "$FEARLEZZ_OUT/$2"
  echo "{\"kind\":\"$1\",\"file\":\"$2\"}" >> "$FEARLEZZ_OUT/proof.jsonl"
}
still() { take still "$1" "$2" 1 "$3" "-frames:v 1"; }
film() { take film "$1" "$2" 1 "$3" ""; }
. ./src/pictures.sh
"#;

/// A screen with something on it, on both sides of every change here.
const HOME: &str = "still home.png white drawbox=x=20:y=30:w=50:h=40:color=blue:t=fill\n";

const HEAD: &str = "What this proof does not show";
const WHY: &str = "one colour from edge to edge, where the base has no picture or one with \
                   something on it";

/// A branch whose pictures are `after`, on a base that takes `before`.
fn repo(config: &str, before: &str, after: &str) -> Repo {
    let repo = Repo::new(
        config,
        &[
            (".gitignore", ".runs/\n"),
            ("record.sh", RECORD),
            ("src/pictures.sh", before),
        ],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("change");
    repo.write("src/pictures.sh", after);
    repo.commit("other pictures");
    repo
}

/// The proof of the commit, as CI makes it: what it printed and the job summary. A blank
/// picture never keeps the commit from being proven.
fn proven(repo: &Repo, env: &[(&str, &str)]) -> (String, String) {
    let summary = repo.path(".runs/summary.md");
    let mut all = vec![("GITHUB_STEP_SUMMARY", summary.to_str().unwrap())];
    all.extend(env);
    let out = repo.fz_env(&["run", "--ci"], &all);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let text = std::fs::read_to_string(&summary).unwrap();
    assert!(text.contains("**Proven**"), "{text}");
    (out.stdout, text)
}

/// What the proof says when the change takes `after` instead of `before`.
fn told(before: &str, after: &str) -> String {
    let (out, text) = proven(&repo(CONFIG, before, after), &[]);
    assert_eq!(out.contains(HEAD), text.contains(HEAD), "{out}\n{text}");
    out
}

#[test]
fn a_new_picture_and_a_new_film_with_nothing_on_them_are_told() {
    let after = format!("{HOME}still empty.png white\nfilm empty.gif white\n");
    let (out, text) = proven(&repo(CONFIG, HOME, &after), &[]);
    for said in [&out, &text] {
        assert!(said.contains(HEAD), "{said}");
        assert!(said.contains("2 pictures of `screens` are blank"), "{said}");
        assert!(said.contains(WHY), "{said}");
        for name in ["empty.gif", "empty.png"] {
            assert!(said.contains(&format!("`{name}`")), "{said}");
        }
        assert!(!said.contains("`home.png`"), "{said}");
    }
}

#[test]
fn a_picture_that_went_blank_is_told() {
    let out = told(HOME, "still home.png white\n");
    assert!(out.contains("1 picture of `screens` is blank"), "{out}");
    assert!(out.contains("look screens: 1 changed"), "{out}");
}

/// A blank picture never holds the work, and the agent reads of it before a person does.
#[test]
fn a_blank_picture_is_told_while_working_and_leaves_the_work_ready() {
    let repo = repo(CONFIG, HOME, &format!("{HOME}still empty.png white\n"));
    repo.fz(&["run", "--stage", "merge", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("1 picture of `screens` is blank"),
        "{}",
        out.stdout
    );
    assert_eq!(
        out.last_line(),
        "next: all proof is in: ready to merge",
        "{}",
        out.stdout
    );
}

/// A screen that is plain on purpose was plain before: it is said once, when it is new.
#[test]
fn a_picture_that_was_plain_before_is_not_told() {
    let plain = format!("{HOME}still plain.png white\nfilm plain.gif white\n");
    let other_colour = format!("{HOME}still plain.png gray\nfilm plain.gif gray\n");
    let out = told(&plain, &other_colour);
    assert!(out.contains("look screens: 2 changed, 1 same"), "{out}");
    assert!(!out.contains(HEAD), "{out}");
}

/// The least that can be on a screen still counts as something on it.
#[test]
fn a_nearly_plain_picture_is_not_told() {
    for (what, taken) in [
        (
            "a card a shade off the page",
            "still new.png 0xFFFFFF drawbox=x=20:y=30:w=50:h=40:color=0xFBFBFB:t=fill",
        ),
        (
            "a single dot",
            "still new.png white drawbox=x=80:y=60:w=1:h=1:color=black:t=fill",
        ),
        (
            "a drawing told from its ground only by what is see through",
            "still new.png black@0.0 format=rgba,drawbox=x=20:y=30:w=50:h=40:color=black@1.0:t=fill:replace=1",
        ),
        (
            "a film with something on it for a tenth of a second",
            "film new.gif white drawbox=x=20:y=30:w=50:h=40:color=blue:t=fill:enable='between(n,4,4)'",
        ),
    ] {
        let out = told(HOME, &format!("{HOME}{}\n", quoted(taken)));
        assert!(out.contains("look screens: 1 new, 1 same"), "{what}: {out}");
        assert!(!out.contains(HEAD), "{what}: {out}");
    }
}

/// The line with its filter, the fourth word, quoted for the shell.
fn quoted(line: &str) -> String {
    let words: Vec<&str> = line.splitn(4, ' ').collect();
    let [kind, file, colour, filter] = words[..] else {
        panic!("not four words: {line}");
    };
    format!("{kind} {file} {colour} \"{filter}\"")
}

/// Compression leaves a little noise on a film with nothing on it.
#[test]
fn a_compressed_film_with_nothing_on_it_is_told() {
    let out = told(HOME, &format!("{HOME}film empty.webm 0x3A7BD5\n"));
    assert!(out.contains("1 picture of `screens` is blank"), "{out}");
}

#[test]
fn a_flaky_picture_is_not_told() {
    let config = format!("{CONFIG}flaky = [\"empty.png\"]\n");
    let repo = repo(&config, HOME, &format!("{HOME}still empty.png white\n"));
    let (out, text) = proven(&repo, &[]);
    assert!(out.contains("1 flaky"), "{out}");
    assert!(!out.contains(HEAD) && !text.contains(HEAD), "{out}\n{text}");
}

/// Its pull request showed what is new, so a push to the default branch repeats nothing of it.
#[test]
fn a_push_to_the_default_branch_does_not_tell_of_plain_pictures() {
    let repo = repo(CONFIG, HOME, &format!("{HOME}still plain.png white\n"));
    repo.git(&["switch", "-q", "main"]);
    repo.git(&["merge", "-q", "--ff-only", "change"]);
    let event = repo.path(".runs/event.json");
    let pushed = serde_json::json!({"repository": {"default_branch": "main"}});
    std::fs::write(&event, pushed.to_string()).unwrap();
    let (out, text) = proven(
        &repo,
        &[
            ("GITHUB_EVENT_NAME", "push"),
            ("GITHUB_REF", "refs/heads/main"),
            ("GITHUB_EVENT_PATH", event.to_str().unwrap()),
        ],
    );
    assert!(out.contains("its pictures sent as taken; 2 new"), "{out}");
    assert!(!out.contains(HEAD) && !text.contains(HEAD), "{out}\n{text}");
}

/// When the check fails on the base there is nothing to say a blank picture was plain before:
/// often its first run, where the app never started.
#[test]
fn a_blank_picture_without_a_base_to_compare_with_is_told() {
    let out = told("exit 3\n", &format!("{HOME}still empty.png white\n"));
    assert!(
        out.contains("no before (the check fails on the base"),
        "{out}"
    );
    assert!(out.contains("1 picture of `screens` is blank"), "{out}");
}

/// What Fearlezz cannot read it does not call blank, and says that it could not tell.
#[test]
fn a_new_picture_that_cannot_be_read_is_not_called_blank() {
    let broken = "echo 'not a picture' > \"$FEARLEZZ_OUT/broken.png\"\n\
                  echo '{\"kind\":\"still\",\"file\":\"broken.png\"}' >> \"$FEARLEZZ_OUT/proof.jsonl\"\n";
    let repo = repo(CONFIG, HOME, &format!("{HOME}{broken}"));
    let out = repo.fz_env(&["run", "--ci"], &[]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains(HEAD), "{}", out.stdout);
    let all = format!("{}\n{}", out.stdout, out.stderr);
    assert!(
        all.contains("could not tell whether broken.png is blank"),
        "{all}"
    );
}
