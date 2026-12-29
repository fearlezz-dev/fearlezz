//! A film that varies by itself: when a film would ask for a person's look, CI compares it with
//! the film main's own CI saved of the very same base commit. Only when that one shows the same
//! as the change does the film go to the agent. Everything else still asks a person.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;
use serde_json::{Value, json};

const CONFIG: &str = r#"
[platform.linux]
runs-on = "ubuntu-latest"
default = true

[check.screens]
run = "sh record.sh"
stage = "look"
env = ["TAKES"]
"#;

/// Films what `$TAKES/<take>` draws on a white page of five seconds: `saved` on main, `change`
/// on the branch, and `base` for the run on the base commit, whose checkout has no `.runs`. So
/// one commit can look different each time it is filmed, as a page that varies does.
const RECORD: &str = r#"set -e
take=base
if [ -e .runs ]; then take=$(cat src/side); fi
ffmpeg -v error -nostdin -f lavfi -i "color=c=white:s=160x120:r=10:d=5" -vf "$(cat "$TAKES/$take")" "$FEARLEZZ_OUT/home.gif"
if [ "$take" = change ] && [ -e .runs/over ]; then cp "$FEARLEZZ_OUT/home.gif" "$(cat .runs/over)"; fi
echo '{"kind":"film","file":"home.gif"}' >> "$FEARLEZZ_OUT/proof.jsonl"
"#;

const OWN: &str = "acme/widget";

/// The place that varies, in `colour` from second 1 to 2.
fn varies(colour: &str) -> String {
    drawn("x=10:y=10:w=60:h=40", colour, "between(t,1,2)")
}

fn drawn(place: &str, colour: &str, when: &str) -> String {
    format!("drawbox={place}:color={colour}:t=fill:enable='{when}'")
}

/// A pull request whose base main's CI already proved and filmed.
struct Work {
    repo: Repo,
    /// What the gate of main wrote, before a test edits it.
    proof: Value,
}

impl Work {
    /// Main films `saved`; its bundle is in `.runs/base`, as the action hands it to a leg.
    fn new(saved: &str) -> Work {
        let repo = Repo::new(
            CONFIG,
            &[
                (".gitignore", ".runs/\n"),
                ("record.sh", RECORD),
                ("src/side", "saved\n"),
            ],
        );
        std::fs::create_dir_all(repo.path(".runs/takes")).unwrap();
        repo.write(
            ".runs/push.json",
            r#"{"repository":{"default_branch":"main"}}"#,
        );
        repo.write(
            ".runs/pull.json",
            r#"{"pull_request":{"number":7,"title":"feat: x","head":{"sha":"abc","ref":"feat/x"}}}"#,
        );
        let mut work = Work {
            repo,
            proof: Value::Null,
        };
        work.take("saved", saved);
        let push = [
            ("GITHUB_EVENT_NAME", "push"),
            ("GITHUB_REF", "refs/heads/main"),
            ("GITHUB_RUN_ID", "41"),
        ];
        work.leg("push.json", &push);
        let legs = work.at("legs");
        let out = work.ci(
            &["--gate", &legs, "--proof", &work.at("base")],
            "push.json",
            &push,
        );
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        let bytes = std::fs::read(work.repo.path(".runs/base/proof.json")).unwrap();
        work.proof = serde_json::from_slice(&bytes).unwrap();
        work.repo.branch("feat/x");
        work.repo.write("src/side", "change\n");
        work.repo.commit("feat: x");
        work
    }

    fn at(&self, name: &str) -> String {
        let path = self.repo.path(&format!(".runs/{name}"));
        path.to_str().unwrap().to_string()
    }

    fn take(&self, name: &str, drawn: &str) {
        self.repo.write(&format!(".runs/takes/{name}"), drawn);
    }

    /// `fearlezz run --ci` with `args`, on GitHub as `event` started it.
    fn ci(&self, args: &[&str], event: &str, env: &[(&str, &str)]) -> common::Output {
        let mut all = vec!["run", "--ci"];
        all.extend(args);
        let (takes, event) = (self.at("takes"), self.at(event));
        let (base, summary) = (self.at("base"), self.at("summary.md"));
        let mut with = vec![
            ("TAKES", takes.as_str()),
            ("GITHUB_EVENT_PATH", event.as_str()),
            ("GITHUB_REPOSITORY", OWN),
            ("GITHUB_SERVER_URL", "https://github.com"),
            ("GITHUB_RUN_ID", "42"),
            ("GITHUB_STEP_SUMMARY", summary.as_str()),
            ("FEARLEZZ_BASE_PROOF", base.as_str()),
        ];
        with.extend(env);
        self.repo.fz_env(&all, &with)
    }

    /// Runs the one leg on a machine that ran nothing before, as each CI job is. What it said.
    fn leg(&self, event: &str, env: &[(&str, &str)]) -> String {
        for old in [".git/fearlezz/results", ".git/fearlezz/looks", ".runs/legs"] {
            let old = self.repo.path(old);
            if old.exists() {
                std::fs::remove_dir_all(&old).unwrap();
            }
        }
        let to = self.at("legs/linux");
        let out = self.ci(&["--leg", "linux", "--proof", &to], event, env);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        out.stdout
    }

    /// The film of the pull request in its leg's proof, when it films `change` and the base
    /// commit films `base` this time, with what the leg said.
    fn film(&self, base: &str, change: &str) -> (Value, String) {
        self.take("base", base);
        self.take("change", change);
        let said = self.leg("pull.json", &[("GITHUB_EVENT_NAME", "pull_request")]);
        let bytes = std::fs::read(self.repo.path(".runs/legs/linux/proof.json")).unwrap();
        let proof: Value = serde_json::from_slice(&bytes).unwrap();
        (proof["looks"][0]["items"][0].clone(), said)
    }

    /// Whether a person is asked to look, checked in the proof, the terminal and the summary.
    fn asks(&self, base: &str, change: &str) -> bool {
        let (film, said) = self.film(base, change);
        let to_agent = film.get("varies").is_some();
        assert_eq!(said.contains("varies by itself"), to_agent, "{said}");
        let legs = self.at("legs");
        let summary = self.repo.path(".runs/summary.md");
        std::fs::write(&summary, "").unwrap();
        let pull = [("GITHUB_EVENT_NAME", "pull_request")];
        let out = self.ci(&["--gate", &legs], "pull.json", &pull);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        let text = std::fs::read_to_string(&summary).unwrap();
        assert_eq!(text.contains("#### Varies by itself"), to_agent, "{text}");
        assert_eq!(text.contains("#### Changed looks"), !to_agent, "{text}");
        let run = "https://github.com/acme/widget/actions/runs/41";
        assert_eq!(text.contains(run), to_agent, "{text}");
        let fix = "Fix: freeze what varies there";
        assert_eq!(text.contains(fix), to_agent, "{text}");
        // The proof host checks the evidence itself, so what it asks of a person comes first.
        let host = "unless the proof host asks for one";
        assert_eq!(text.contains(host), to_agent, "{text}");
        !to_agent
    }

    /// Writes main's proof as `edit` leaves it.
    fn edit(&self, edit: impl FnOnce(&mut Value)) {
        let mut proof = self.proof.clone();
        edit(&mut proof);
        self.repo.write(".runs/base/proof.json", &proof.to_string());
    }

    /// The film main saved.
    fn saved_film(&self) -> std::path::PathBuf {
        let rel = self.proof["looks"][0]["items"][0]["after"].as_str();
        self.repo
            .path(".runs/base")
            .join(rel.expect("main keeps its film"))
    }
}

/// The SHA-256 of the file at `path`, as the proof host names it.
fn print(path: &std::path::Path) -> String {
    use sha2::{Digest as _, Sha256};
    hex::encode(Sha256::digest(std::fs::read(path).unwrap()))
}

/// Whether `area` is around what was `drawn`: a comparison leaves up to 8 pixels beside it.
fn around(area: &[i64], drawn: [i64; 4]) -> bool {
    let out = |i: usize| {
        if i < 2 {
            drawn[i] - area[i]
        } else {
            area[i] - drawn[i]
        }
    };
    area.len() == 4 && (0..4).all(|i| (0..=8).contains(&out(i)))
}

#[test]
fn a_film_that_shows_what_main_saved_of_the_same_commit_goes_to_the_agent() {
    let work = Work::new(&varies("blue"));
    let (film, said) = work.film(&varies("red"), &varies("blue"));
    // It stays a changed film with both files, so nothing of it is hidden.
    assert_eq!(film["change"], "changed", "{film:#}");
    assert!(film["before"].is_string() && film["after"].is_string());
    // Which run and commit show it, and both comparisons it rests on.
    let base = work.proof["head"].clone();
    assert_eq!(film["varies"]["run"], 41, "{film:#}");
    assert_eq!(film["varies"]["commit"], base, "{film:#}");
    assert_eq!(film["varies"]["shows"]["verdict"], "same", "{film:#}");
    assert_eq!(film["varies"]["differs"]["verdict"], "changed", "{film:#}");
    // Each of the three films by exactly what is in its file, in the proof that is sent.
    let leg = work.repo.path(".runs/legs/linux");
    let (before, after) = (&film["before"], &film["after"]);
    let films = json!({
        "saved": print(&work.saved_film()),
        "before": print(&leg.join(before.as_str().unwrap())),
        "after": print(&leg.join(after.as_str().unwrap())),
    });
    assert_eq!(film["varies"]["films"], films, "{film:#}");
    let moment = &film["varies"]["differs"]["moments"][0];
    let at = moment["before"][0].as_f64().unwrap();
    assert!((0.8..=1.2).contains(&at), "{film:#}");
    let place: Vec<i64> = moment["box"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap())
        .collect();
    assert!(around(&place, [10, 10, 70, 50]), "{place:?}");
    // The agent reads where and when, what shows it, and what to do.
    assert!(said.contains("look screens: 1 varying"), "{said}");
    let line = said
        .lines()
        .find(|l| l.contains("varies by itself"))
        .unwrap();
    assert!(line.trim_start().starts_with("home.gif:"), "{line}");
    assert!(line.contains(" s to ") && line.contains("x "), "{line}");
    assert!(line.contains("Actions run 41"), "{line}");
    assert!(said.contains("fix: freeze what varies there"), "{said}");
    assert!(!work.asks(&varies("red"), &varies("blue")));
}

/// The rule's whole safety: a place that varies hides no change made in it.
#[test]
fn a_real_change_where_the_page_varies_asks_a_person() {
    let work = Work::new(&varies("blue"));
    let small = drawn("x=30:y=20:w=16:h=16", "black", "between(t,1,2)");
    for (what, change) in [
        ("something neither film of the base shows", varies("green")),
        (
            "a small thing on what main saved",
            format!("{},{small}", varies("blue")),
        ),
        ("what varies is gone", "null".into()),
        (
            "the same thing at another moment",
            drawn("x=10:y=10:w=60:h=40", "blue", "between(t,3.5,4.5)"),
        ),
        (
            "the same thing for much longer",
            drawn("x=10:y=10:w=60:h=40", "blue", "gte(t,1)"),
        ),
    ] {
        assert!(work.asks(&varies("red"), &change), "{what}");
    }
}

/// One lasting difference that main did not save keeps the whole film with a person.
#[test]
fn a_real_change_beside_what_varies_asks_a_person() {
    let work = Work::new(&varies("blue"));
    let beside = drawn("x=100:y=70:w=40:h=30", "black", "gte(t,0)");
    let (film, said) = work.film(&varies("red"), &format!("{},{beside}", varies("blue")));
    assert!(film.get("varies").is_none(), "{film:#}");
    // What changed at one time is one moment, around both places.
    let area = &film["comparison"]["moments"][0]["box"];
    let area: Vec<i64> = area
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_i64().unwrap())
        .collect();
    assert!(around(&area, [10, 10, 140, 100]), "{area:?}");
    assert!(said.contains("look screens: 1 changed"), "{said}");
}

/// The base looked the same both times, so the change did it.
#[test]
fn a_change_both_films_of_the_base_do_not_show_asks_a_person() {
    let work = Work::new(&varies("red"));
    assert!(work.asks(&varies("red"), &varies("blue")));
}

/// A film past the time a film may be late still asks, whatever else main's film explains.
#[test]
fn a_film_that_is_too_late_asks_a_person() {
    let work = Work::new(&varies("blue"));
    let late = "tpad=stop_mode=clone:stop_duration=2";
    assert!(work.asks(&varies("red"), &format!("{},{late}", varies("blue"))));
    // Also when it shows no other picture than the base.
    assert!(work.asks(&varies("red"), &format!("{},{late}", varies("red"))));
}

/// Another film of the same size, length and number of states stands in for main's: only what
/// main saved is evidence, not what lies at its place once the change's own check ran.
#[test]
fn a_film_put_over_main_s_is_no_evidence() {
    // The base looks the same both times, so only the change shows blue.
    let work = Work::new(&varies("red"));
    let saved = work.saved_film();
    let mains = std::fs::read(&saved).unwrap();
    work.repo.write(".runs/over", saved.to_str().unwrap());
    let (film, said) = work.film(&varies("red"), &varies("blue"));
    assert_ne!(std::fs::read(&saved).unwrap(), mains, "it was put over");
    assert!(film.get("varies").is_none(), "{film:#}");
    assert!(
        said.contains("is not the film the base branch saved"),
        "{said}"
    );
    // Nothing was compared, so the log does not say it was.
    assert!(!said.contains("compared with the film of"), "{said}");
}

type Edit = fn(&mut Value);

/// Main's film is evidence only when it is surely one of the exact base commit, by a check that
/// read the same and passed there by itself.
#[test]
fn main_s_film_counts_only_when_it_is_surely_the_same() {
    let work = Work::new(&varies("blue"));
    let ask = || work.asks(&varies("red"), &varies("blue"));
    let edits: [(&str, Edit); 19] = [
        ("a run of another repository", |p| {
            p["run_url"] = json!("https://github.com/acme/other/actions/runs/41");
        }),
        ("a run on another server", |p| {
            p["run_url"] = json!("https://example.com/acme/widget/actions/runs/41");
        }),
        ("a run without a number", |p| {
            p["run_url"] = json!("https://github.com/acme/widget/actions/runs/+41");
        }),
        ("no known run", |p| p["run_url"] = Value::Null),
        ("two sets of its pictures", |p| {
            let again = p["looks"][0].clone();
            p["looks"].as_array_mut().unwrap().push(again);
        }),
        ("another commit", |p| p["head"] = json!("0".repeat(40))),
        ("a pull request", |p| {
            p["pull"] = json!({"number": 3, "title": "feat: y"});
        }),
        ("another repository", |p| {
            p["repository"] = json!("acme/other");
        }),
        ("no repository", |p| p["repository"] = Value::Null),
        ("one leg of a run", |p| p["leg"] = json!("linux")),
        ("other inputs", |p| p["checks"][0]["key"] = json!("other")),
        ("no known inputs", |p| p["checks"][0]["key"] = Value::Null),
        ("another platform", |p| {
            p["checks"][0]["platform"] = json!("mac");
        }),
        (
            "two platforms, whose one set of pictures may be either's",
            |p| {
                let mut other = p["checks"][0].clone();
                other["platform"] = json!("mac");
                p["checks"].as_array_mut().unwrap().push(other);
            },
        ),
        ("a failed check", |p| {
            p["checks"][0]["outcome"] = json!("failed");
        }),
        ("an unstable check", |p| {
            p["checks"][0]["unstable"] = json!(true);
        }),
        ("a pass it only kept", |p| {
            p["checks"][0]["reused"] = json!("https://github.com/acme/widget/actions/runs/1");
        }),
        ("another film", |p| {
            p["looks"][0]["items"][0]["name"] = json!("other.gif");
        }),
        ("marks the others do not have", |p| {
            p["looks"][0]["items"][0]["marks"] =
                json!({"marks": [{"name": "saved", "at": 1.0}], "spans": []});
        }),
    ];
    for (what, edit) in edits {
        work.edit(edit);
        assert!(ask(), "{what}");
    }
    // Unedited it does count, so each edit above is what made it ask.
    work.edit(|_| {});
    assert!(!ask());
}

#[test]
fn a_missing_or_broken_film_of_main_asks_a_person() {
    let work = Work::new(&varies("blue"));
    let ask = || work.asks(&varies("red"), &varies("blue"));
    let film = work.saved_film();
    std::fs::write(&film, "not a film").unwrap();
    assert!(ask(), "a film nothing can read");
    std::fs::remove_file(&film).unwrap();
    assert!(ask(), "no film");
    work.repo.write(".runs/base/proof.json", "{\"schema\": 1, ");
    assert!(ask(), "a proof nothing can read");
    // The plan keeps the proof of an older commit apart, for passes only.
    let older = work.repo.path(".runs/base/older");
    std::fs::create_dir_all(&older).unwrap();
    std::fs::write(older.join("proof.json"), work.proof.to_string()).unwrap();
    std::fs::remove_file(work.repo.path(".runs/base/proof.json")).unwrap();
    assert!(ask(), "only an older proof");
    std::fs::remove_dir_all(work.repo.path(".runs/base")).unwrap();
    assert!(ask(), "no proof at all");
}

/// The proof names its pictures; none of those names leads out of the bundle.
#[test]
fn a_film_outside_main_s_bundle_is_never_read() {
    let work = Work::new(&varies("blue"));
    let outside = work.repo.path(".runs/outside.gif");
    std::fs::copy(work.saved_film(), &outside).unwrap();
    let link = work.repo.path(".runs/base/looks/link.gif");
    std::os::unix::fs::symlink(&outside, link).unwrap();
    for path in [
        "../outside.gif",
        outside.to_str().unwrap(),
        "looks/link.gif",
    ] {
        let mut proof = work.proof.clone();
        proof["looks"][0]["items"][0]["after"] = json!(path);
        work.repo.write(".runs/base/proof.json", &proof.to_string());
        assert!(work.asks(&varies("red"), &varies("blue")), "{path}");
    }
}

/// Only a film that would ask is compared with main's: one that waits for nobody costs nothing.
#[test]
fn a_film_that_asks_nobody_is_not_compared_with_main_s() {
    let work = Work::new(&varies("blue"));
    let (film, said) = work.film(&varies("red"), &varies("red"));
    assert_eq!(film["change"], "same", "{film:#}");
    assert!(film.get("varies").is_none(), "{film:#}");
    assert!(!said.contains("film of the base branch"), "{said}");
    // One that asks says how long that took.
    let (_, said) = work.film(&varies("red"), &varies("blue"));
    assert!(
        said.contains("compared with the film of the base branch"),
        "{said}"
    );
}

/// The run of the action's step `name`, as a script.
fn step(name: &str) -> (String, String) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let action = std::fs::read_to_string(root.join("action.yml")).unwrap();
    let (_, rest) = action.split_once(&format!("- name: {name}\n")).unwrap();
    let step = rest.split("\n    - ").next().unwrap().to_string();
    let script = step
        .split_once("run: |\n")
        .map_or(String::new(), |(_, run)| {
            run.lines()
                .take_while(|l| l.starts_with("        ") || l.is_empty())
                .fold(String::new(), |all, l| {
                    all + l.trim_start_matches("        ") + "\n"
                })
        });
    (step, script)
}

/// Only a leg with films to compare reads them, from the proof main already keeps: the plan's
/// artifact, which the gate downloads too, holds none, and the checks never see the token.
#[test]
fn the_action_takes_main_s_films_only_to_the_leg_that_needs_them() {
    let (kept, _) = step("Keep the base's proof for the gate");
    assert!(!kept.contains("/fearlezz-base/looks"), "{kept}");
    let (used, _) = step("The base's proof the plan used");
    assert!(used.contains("if: inputs.gate == 'true'\n"), "{used}");
    let (films, _) = step("The base's films");
    assert!(
        films.contains("if: contains(inputs.leg, '\"base-films\"')\n"),
        "{films}"
    );
    assert!(films.contains("continue-on-error: true\n"), "{films}");
    let (run, _) = step("Fearlezz");
    assert!(
        run.contains("FEARLEZZ_BASE_PROOF: ${{ runner.temp }}/fearlezz-films\n"),
        "{run}"
    );
    assert!(!run.contains("github.token"), "{run}");
}

/// The plan's entry of each leg for the pull request.
fn planned(work: &Work) -> Vec<Value> {
    let out = work.ci(
        &["--plan", "--reuse", &work.at("base")],
        "pull.json",
        &[("GITHUB_EVENT_NAME", "pull_request")],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    serde_json::from_str(out.stdout.trim()).unwrap()
}

#[test]
fn the_plan_names_main_s_run_only_in_the_leg_that_has_films_to_compare() {
    let work = Work::new(&varies("blue"));
    // Another job, whose check has no pictures.
    work.repo.write(
        "fearlezz.toml",
        &format!("{CONFIG}\n[check.unit]\nrun = \"true\"\nstage = \"working\"\njob = \"unit\"\n"),
    );
    work.repo.commit("feat: another job");
    let named = || -> Vec<(String, Value)> {
        planned(&work)
            .iter()
            .map(|l| {
                (
                    l["leg"].as_str().unwrap().to_string(),
                    l["base-films"].clone(),
                )
            })
            .collect()
    };
    let none = |leg: &str| (leg.to_string(), Value::Null);
    assert_eq!(
        named(),
        [("linux".to_string(), json!("41")), none("linux/unit")]
    );
    // Evidence a leg would refuse is not worth a download.
    let refused: [(&str, Edit); 5] = [
        ("another commit", |p| p["head"] = json!("0".repeat(40))),
        ("a pull request", |p| {
            p["pull"] = json!({ "number": 3, "title": "feat: y" });
        }),
        ("other inputs", |p| p["checks"][0]["key"] = json!("other")),
        ("another repository", |p| {
            p["repository"] = json!("acme/other");
        }),
        ("only a still", |p| {
            p["looks"][0]["items"][0]["kind"] = json!("still");
        }),
    ];
    for (why, edit) in refused {
        work.edit(edit);
        assert_eq!(named(), [none("linux"), none("linux/unit")], "{why}");
    }
    std::fs::remove_file(work.repo.path(".runs/base/proof.json")).unwrap();
    assert_eq!(named(), [none("linux"), none("linux/unit")], "no proof");
}

/// How GitHub's storage answers a request for part of a proof.
#[derive(Clone, Copy, PartialEq)]
enum Storage {
    Parts,
    /// It sends the whole file whatever was asked, as GitHub's does for some requests.
    Whole,
    Refuses,
}

/// GitHub's API and its storage on this machine, with the proof `zip` run 41 kept. Every
/// request, and how many bytes of the proof went out, is in `asked`.
struct GitHub {
    at: String,
    asked: std::sync::Arc<std::sync::Mutex<Vec<(String, u64)>>>,
}

impl GitHub {
    fn new(zip: Vec<u8>, storage: Storage) -> GitHub {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (here, log) = (at.clone(), std::sync::Arc::clone(&asked));
        // It ends with the test's process.
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                answer(stream.unwrap(), &here, &zip, storage, &log);
            }
        });
        GitHub { at, asked }
    }

    fn sent(&self) -> u64 {
        self.asked.lock().unwrap().iter().map(|(_, n)| n).sum()
    }
}

fn answer(
    mut stream: std::net::TcpStream,
    here: &str,
    zip: &[u8],
    storage: Storage,
    log: &std::sync::Mutex<Vec<(String, u64)>>,
) {
    use std::io::{BufRead as _, Write as _};
    let mut head = String::new();
    let mut lines = std::io::BufReader::new(stream.try_clone().unwrap()).lines();
    while let Some(Ok(line)) = lines
        .next()
        .filter(|l| l.as_ref().is_ok_and(|l| !l.is_empty()))
    {
        head.extend([line.as_str(), "\n"]);
    }
    let path = head.split(' ').nth(1).unwrap_or_default().to_string();
    let header = |name: &str| {
        head.lines()
            .find_map(|l| l.strip_prefix(&format!("{name}: ")).map(str::to_string))
    };
    let mut body = Vec::new();
    let said = if path.starts_with("/storage") {
        assert!(
            header("Authorization").is_none(),
            "the storage got the token"
        );
        let range = header("Range").unwrap();
        let (from, to) = range
            .strip_prefix("bytes=")
            .unwrap()
            .split_once('-')
            .unwrap();
        let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
        match storage {
            Storage::Parts => {
                body = zip[from..=to].to_vec();
                format!(
                    "206 Partial Content\r\nContent-Range: bytes {from}-{to}/{}",
                    zip.len()
                )
            }
            Storage::Whole => {
                // Said and not sent, so a reader that waits for it would time out.
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", zip.len());
                drop(stream.write_all(head.as_bytes()));
                log.lock().unwrap().push((path, 0));
                return;
            }
            Storage::Refuses => "403 Forbidden".to_string(),
        }
    } else {
        assert_eq!(
            header("Authorization").as_deref(),
            Some("Bearer secret-token")
        );
        if path == "/repos/acme/widget/actions/runs/41/artifacts?name=fearlezz-proof" {
            body = br#"{"artifacts":[{"id":7,"name":"fearlezz-proof","expired":false}]}"#.to_vec();
            "200 OK".to_string()
        } else if path == "/repos/acme/widget/actions/artifacts/7/zip" {
            format!("302 Found\r\nLocation: {here}/storage?sig=secret-address")
        } else {
            "404 Not Found".to_string()
        }
    };
    let sent = if path.starts_with("/storage") {
        body.len() as u64
    } else {
        0
    };
    log.lock().unwrap().push((path, sent));
    let head = format!(
        "HTTP/1.1 {said}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    drop(stream.write_all(head.as_bytes()));
    drop(stream.write_all(&body));
}

/// The folder `dir` zipped as GitHub keeps an artifact.
fn zipped(dir: &std::path::Path) -> Vec<u8> {
    let zip = dir.with_extension("zip");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    files.sort();
    let made = std::process::Command::new("python3")
        .args(["-m", "zipfile", "-c"])
        .arg(&zip)
        .args(files)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(made.success());
    std::fs::read(zip).unwrap()
}

/// Runs the action's own step for the leg `entry`; what it printed.
fn takes(work: &Work, github: &GitHub, entry: &Value) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (_, script) = step("The base's films");
    let out = std::process::Command::new("bash")
        .args(["-eo", "pipefail", "-c", &script])
        .env("GITHUB_ACTION_PATH", root)
        .env("GITHUB_API_URL", &github.at)
        .env("GITHUB_REPOSITORY", OWN)
        .env("GH_TOKEN", "secret-token")
        .env("LEG", serde_json::to_string_pretty(entry).unwrap())
        .env("RUNNER_TEMP", work.repo.path(".runs"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(!said.contains("secret"), "{said}");
    said.into_owned()
}

/// The bytes of the films and little else: the rest of main's proof is never sent.
#[test]
fn a_leg_reads_only_its_films_out_of_main_s_proof() {
    let work = Work::new(&varies("blue"));
    // What else a proof holds, bigger than all a leg may read, and a film of another check.
    let noise = |seed: u64| -> Vec<u8> {
        let mut x = seed;
        std::iter::repeat_with(|| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x.to_le_bytes()[0]
        })
        .take(1_500_000)
        .collect()
    };
    let base = work.repo.path(".runs/base");
    std::fs::create_dir_all(base.join("looks/other")).unwrap();
    std::fs::write(base.join("looks/other/still.png"), noise(1)).unwrap();
    std::fs::write(base.join("looks/other/film.webm"), noise(2)).unwrap();
    work.edit(|p| {
        let mut look = p["looks"][0].clone();
        look["check"] = json!("other");
        look["items"][0]["after"] = json!("looks/other/film.webm");
        p["looks"].as_array_mut().unwrap().push(look);
    });
    let entry = planned(&work).remove(0);
    let zip = zipped(&base);
    let github = GitHub::new(zip.clone(), Storage::Parts);
    let said = takes(&work, &github, &entry);
    assert!(said.contains("Took 1 films"), "{said}");
    let films = work.repo.path(".runs/fearlezz-films");
    let film = work.proof["looks"][0]["items"][0]["after"]
        .as_str()
        .unwrap();
    assert_eq!(
        std::fs::read(films.join(film)).unwrap(),
        std::fs::read(base.join(film)).unwrap()
    );
    assert!(!films.join("looks/other").exists());
    // The list of files is read with a set margin before it; the noise is 3 MB.
    let size = std::fs::metadata(base.join(film)).unwrap().len();
    assert!(
        github.sent() < size + 400_000,
        "{} of {}",
        github.sent(),
        zip.len()
    );

    // The leg then judges by them just as it does by the whole proof.
    let there = films.to_str().unwrap().to_string();
    work.take("base", &varies("red"));
    work.take("change", &varies("blue"));
    let said = work.leg(
        "pull.json",
        &[
            ("GITHUB_EVENT_NAME", "pull_request"),
            ("FEARLEZZ_BASE_PROOF", &there),
        ],
    );
    assert!(said.contains("varies by itself"), "{said}");
}

/// A film an earlier download left in the folder is not the one this proof names.
#[test]
fn a_film_left_in_the_folder_never_stands_in_for_one_the_proof_lacks() {
    let work = Work::new(&varies("red"));
    let entry = planned(&work).remove(0);
    let rel = work.proof["looks"][0]["items"][0]["after"].clone();
    let left = work
        .repo
        .path(".runs/fearlezz-films")
        .join(rel.as_str().unwrap());
    std::fs::create_dir_all(left.parent().unwrap()).unwrap();
    // The film the change shows, which main never did.
    work.film(&varies("red"), &varies("blue"));
    let change = work.repo.path(".runs/legs/linux");
    let proof: Value =
        serde_json::from_slice(&std::fs::read(change.join("proof.json")).unwrap()).unwrap();
    let after = proof["looks"][0]["items"][0]["after"].as_str().unwrap();
    std::fs::copy(change.join(after), &left).unwrap();
    std::fs::remove_file(work.saved_film()).unwrap();
    let github = GitHub::new(zipped(&work.repo.path(".runs/base")), Storage::Parts);
    takes(&work, &github, &entry);
    assert!(!left.exists(), "it is still there");
    let there = work.at("fearlezz-films");
    let said = work.leg(
        "pull.json",
        &[
            ("GITHUB_EVENT_NAME", "pull_request"),
            ("FEARLEZZ_BASE_PROOF", &there),
        ],
    );
    assert!(!said.contains("varies by itself"), "{said}");
}

/// Whatever goes wrong leaves no proof behind, so the film is left to a person.
#[test]
fn films_that_cannot_be_read_leave_a_person_to_look() {
    let work = Work::new(&varies("blue"));
    let entry = planned(&work).remove(0);
    let zip = zipped(&work.repo.path(".runs/base"));
    let mut broken = zip.clone();
    broken.truncate(zip.len() / 2);
    let mut other_run = entry.clone();
    other_run["base-films"] = json!("40");
    let mut no_run = entry.clone();
    no_run["base-films"] = json!("41/../42");
    for (why, zip, storage, entry) in [
        ("does not send parts", &zip, Storage::Whole, &entry),
        ("GitHub answered 403", &zip, Storage::Refuses, &entry),
        ("BadZipFile", &broken, Storage::Parts, &entry),
        ("GitHub answered 404", &zip, Storage::Parts, &other_run),
        ("the plan names no run", &zip, Storage::Parts, &no_run),
    ] {
        let github = GitHub::new(zip.clone(), storage);
        let said = takes(&work, &github, entry);
        assert!(
            said.contains("No films of the base commit's proof") && said.contains(why),
            "{why}: {said}"
        );
        let left = work.repo.path(".runs/fearlezz-films/proof.json");
        assert!(!left.exists(), "{why}");
    }
    let there = work.at("fearlezz-films");
    work.take("base", &varies("red"));
    work.take("change", &varies("blue"));
    let said = work.leg(
        "pull.json",
        &[
            ("GITHUB_EVENT_NAME", "pull_request"),
            ("FEARLEZZ_BASE_PROOF", &there),
        ],
    );
    assert!(!said.contains("varies by itself"), "{said}");
    assert!(
        said.contains("no film of the base branch to compare"),
        "{said}"
    );
}
