//! An early yes: a person says a still of a local run looks right, and it counts once CI took
//! exactly the same before and after itself and GitHub says again that the person may write the
//! repository. Everything that is not certain leaves the picture waiting for a look.

use super::github::Failure;
use super::notes::{ask, cli_token};
use super::*;

const REPO: &str = "owner/early";

/// A browser's session for `login`, whom GitHub signs in by a code of their own.
fn session(login: &str) -> String {
    let code = format!("{login}-early-code");
    world().github.take_login(&code, login);
    sign_in(&code, "/")
}

/// What comparing a changed still found: a spot per word of `changes`, one below another.
fn compared(changes: &[&str]) -> Value {
    let spots: Vec<Value> = changes
        .iter()
        .enumerate()
        .map(|(i, change)| json!({"change": change, "boxes": [[10, 10 + 40 * i, 30, 20]]}))
        .collect();
    json!({
        "verdict": "changed",
        "still": true,
        "size_before": [640, 400],
        "size_after": [640, 400],
        "total_before": 0.0,
        "total_after": 0.0,
        "max_shift": 0.0,
        "max_shift_at": null,
        "states_before": 1,
        "states_after": 1,
        "moments": [],
        "pairs": [],
        "spots": spots,
    })
}

/// The look of check `screens` with one changed still that says what changed on it, and its files.
fn one_still(before: &[u8], after: &[u8]) -> (Value, Vec<(&'static str, Vec<u8>)>) {
    let (mut look, files) = super::one_still(before, after);
    look["items"][0]["comparison"] = compared(&["button"]);
    (look, files)
}

/// The look of check `screens` with two stills, on each of which `changes` say what changed.
fn two_stills(
    first: (&[u8], &[&str]),
    second: (&[u8], &[&str]),
) -> (Value, Vec<(&'static str, Vec<u8>)>) {
    const PATHS: [[&str; 3]; 2] = [
        [
            "card/light.png",
            "looks/screens/before/card/light.png",
            "looks/screens/after/card/light.png",
        ],
        [
            "list/light.png",
            "looks/screens/before/list/light.png",
            "looks/screens/after/list/light.png",
        ],
    ];
    let mut items = Vec::new();
    let mut files = Vec::new();
    for ([name, before, after], (bytes, changes)) in PATHS.into_iter().zip([first, second]) {
        let mut item = still(name, "changed", Some(before), Some(after));
        item["comparison"] = compared(changes);
        items.push(item);
        files.push((before, [bytes, b" before"].concat()));
        files.push((after, [bytes, b" after"].concat()));
    }
    (look_of("screens", &items), files)
}

/// A finished local run of `branch` whose check `screens` took one changed still.
fn local(branch: &str, before: &[u8], after: &[u8]) -> String {
    let job = Job::local(REPO, branch, &cli_token("writer"));
    let (look, files) = one_still(before, after);
    proven(&job, &look, &files, &json!({}))
}

/// A finished CI run of pull request `pull` from `branch` with one changed still.
fn on_ci(pull: u64, branch: &str, before: &[u8], after: &[u8]) -> String {
    let job = Job::pull(REPO, pull, branch).at(&commit(&format!("e{pull}")), pull);
    let (look, files) = one_still(before, after);
    proven(&job, &look, &files, &json!({}))
}

fn yes(run: &str, cookie: &str) {
    let answer = say(
        run,
        "verdicts",
        Some(cookie),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
}

fn page(pull: u64) -> Value {
    live(&format!("/{REPO}/pull/{pull}"), &[]).json()
}

/// Nothing counted for pull request `pull`: its picture waits for a look, as `why` says.
fn waits(pull: u64, why: &str) {
    let review = page(pull)["review"].clone();
    assert_eq!(review["state"], "waits", "{why}: {review:#}");
    assert!(
        review["pictures"][0]["verdict"].is_null(),
        "{why}: {review:#}"
    );
}

pub(crate) fn an_early_yes_counts_once_ci_takes_the_same_picture() {
    let run = local("early/same", b"same before", b"same after");
    let writer = session("early-counted");
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(
        answer.json()["early"]["by"],
        "early-counted",
        "{}",
        answer.text()
    );
    assert_eq!(
        answer.json()["early"]["run"],
        run.as_str(),
        "the run it was said on"
    );
    // Before CI it is shown and proves nothing: the work has no verdict and no review of it.
    let work = live(&format!("/{REPO}/work/early/same"), &[]).json();
    assert_eq!(work["early"][0]["picture"], "card/light.png", "{work:#}");
    assert!(work["verdicts"].is_null(), "{work:#}");
    assert!(work["review"].is_null(), "{work:#}");

    let asked = || {
        world().github.asked(
            "GET",
            "/repos/owner/early/collaborators/early-counted/permission",
        )
    };
    let before = asked();
    let ci = on_ci(201, "early/same", b"same before", b"same after");
    let review = page(201)["review"].clone();
    assert_eq!(review["state"], "approved", "{review:#}");
    let picture = &review["pictures"][0];
    assert_eq!(picture["early"], true, "{review:#}");
    assert_eq!(picture["verdict"]["by"], "early-counted", "{review:#}");
    assert_eq!(picture["verdict"]["run"], run.as_str(), "{review:#}");
    assert_eq!(
        page(201)["early"][0]["counted"],
        json!([ci]),
        "it counts for that run alone"
    );
    assert_eq!(asked(), before + 1, "GitHub is asked again as CI ends");

    // A later push is settled by itself: asked again, and only while the picture is the same.
    let next = |head: &str, after: &[u8]| {
        let job = Job::pull(REPO, 201, "early/same").at(&commit(head), 9201);
        let (look, files) = one_still(b"same before", after);
        proven(&job, &look, &files, &json!({}));
        page(201)["review"]["state"].clone()
    };
    assert_eq!(
        next("f201", b"same after"),
        "approved",
        "the same picture again"
    );
    assert_eq!(asked(), before + 2, "asked for each CI run");
    assert_eq!(next("g201", b"another after"), "waits", "another picture");
    assert_eq!(asked(), before + 2, "nothing to settle, nobody asked");
}

pub(crate) fn an_early_yes_never_counts_for_what_ci_shows_otherwise() {
    let writer = session("writer");
    let cases: [(u64, &str, &[u8], &[u8]); 2] = [
        (
            202,
            "another before",
            b"other before, moved",
            b"other after",
        ),
        (203, "another after", b"other before", b"other after, moved"),
    ];
    for (pull, why, before, after) in cases {
        let branch = format!("early/other-{pull}");
        yes(&local(&branch, b"other before", b"other after"), &writer);
        on_ci(pull, &branch, before, after);
        waits(pull, why);
    }
    // The same files on another branch: another work, which nobody said anything about.
    on_ci(204, "early/other-work", b"other before", b"other after");
    waits(204, "another work");

    // The same files, compared with another result: the page pointed the person elsewhere.
    let elsewhere: [(u64, &str, Value); 3] = [
        (205, "change", json!("unreadable")),
        (223, "comparison", compared(&["button", "title"])),
        (224, "summary", json!("card/light.png changed elsewhere")),
    ];
    for (pull, part, other) in elsewhere {
        let branch = format!("early/pointed-{pull}");
        let (mut look, files) = one_still(b"pointed before", b"pointed after");
        let job = Job::local(REPO, &branch, &cli_token("writer"));
        yes(&proven(&job, &look, &files, &json!({})), &writer);
        look["items"][0][part] = other;
        let job = Job::pull(REPO, pull, &branch).at(&commit(&format!("e{pull}")), pull);
        proven(&job, &look, &files, &json!({}));
        waits(pull, part);
    }
}

pub(crate) fn an_early_yes_needs_write_access_again_when_ci_ends() {
    // They lost access after they said it.
    yes(
        &local("early/revoked", b"revoked before", b"revoked after"),
        &session("early-leaver"),
    );
    world().github.stop_reading(REPO, "early-leaver");
    on_ci(206, "early/revoked", b"revoked before", b"revoked after");
    waits(206, "access revoked");

    // Their login now names someone else, who may write.
    yes(
        &local("early/renamed", b"renamed before", b"renamed after"),
        &session("early-mover"),
    );
    world().github.rename("early-mover", "early-moved");
    on_ci(207, "early/renamed", b"renamed before", b"renamed after");
    waits(207, "another person of that login");

    // GitHub does not answer: what is not known does not count, and the run still ends.
    let silent = session("early-silent");
    for (pull, how) in [
        (208, Failure::Down),
        (214, Failure::Empty),
        (215, Failure::Limited),
    ] {
        let branch = format!("early/silent-{pull}");
        yes(&local(&branch, b"silent before", b"silent after"), &silent);
        let failing = world().github.fail(
            "/repos/owner/early/collaborators/early-silent/permission",
            how,
        );
        on_ci(pull, &branch, b"silent before", b"silent after");
        drop(failing);
        waits(pull, "GitHub did not say");
    }
}

pub(crate) fn an_early_yes_never_counts_for_a_fork_or_another_event() {
    let writer = session("writer");
    // A fork whose branch has the name of the work's: its CI is not of the work the person saw.
    yes(&local("early/fork", b"fork before", b"fork after"), &writer);
    let mut fork = pull_request("opened", 209, "early/fork", &commit("e209"));
    fork["pull_request"]["head"]["repo"]["full_name"] = json!("stranger/early");
    fork["repository"]["full_name"] = json!(REPO);
    webhook("pull_request", &fork);
    on_ci(209, "early/fork", b"fork before", b"fork after");
    waits(209, "a fork's pull request");

    // An event that may check out a fork's code while its token names a branch here.
    yes(
        &local("early/event", b"event before", b"event after"),
        &writer,
    );
    let (look, files) = one_still(b"event before", b"event after");
    let state =
        || live(&format!("/{REPO}/work/early/event"), &[]).json()["review"]["state"].clone();
    let job = Job::push(REPO, "early/event");
    for event in ["pull_request_target", "workflow_dispatch"] {
        let head = commit(&format!("e210{}", event.len()));
        let job = job.at(&head, 210 + event.len() as u64).by(event);
        proven(&job, &look, &files, &json!({}));
        assert_eq!(state(), "waits", "{event}");
    }
    let job = job.at(&commit("e211"), 299);
    proven(&job, &look, &files, &json!({}));
    assert_eq!(state(), "approved", "a push of the branch");
}

pub(crate) fn an_early_yes_taken_back_counts_no_more() {
    let writer = session("writer");
    let body = looks_right("card/light.png");
    let run = local("early/undo", b"undone before", b"undone after");
    yes(&run, &writer);
    let answer = withdraw(&run, Some(&writer), &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let ci = on_ci(212, "early/undo", b"undone before", b"undone after");
    waits(212, "taken back before CI");

    // Given again it does not reach back to a run that ended before it; a verdict does.
    yes(&run, &writer);
    waits(212, "CI ended before it");
    let again = Job::pull(REPO, 212, "early/undo").at(&commit("f212"), 9212);
    let (look, files) = one_still(b"undone before", b"undone after");
    let later = proven(&again, &look, &files, &json!({}));
    assert_eq!(
        page(212)["review"]["state"],
        "approved",
        "counted for the later run"
    );
    assert_ne!(ci, later, "a rerun is a run of its own");
    // Taken back on the CI run it counts for, it is gone everywhere.
    let answer = withdraw(&later, Some(&writer), &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    waits(212, "taken back on CI");
    assert!(page(212)["early"].is_null(), "nothing of it stays");
}

pub(crate) fn undoing_ones_last_takes_ones_own_early_yeses_too() {
    let (writer, other) = (session("writer"), session("early-counted"));
    let (card, list): (&[&str], &[&str]) = (&["button", "title"], &["button"]);
    let (look, files) = two_stills((b"mine card", card), (b"mine list", list));
    let undo = |run: &str, cookie: &str, picture: &str| {
        let back = json!({"check": "screens", "picture": picture, "say": "take_back", "own": true, "mine": true});
        let answer = say(run, "said", Some(cookie), &[], &json!({ "said": [back] }));
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(answer.json()["refused"], json!([]), "{}", answer.text());
    };
    let standing = |pull: u64| {
        let review = page(pull)["review"].clone();
        let pictures = review["pictures"].as_array().unwrap().clone();
        ["card/light.png", "list/light.png"].map(|name| {
            let found = pictures.iter().find(|p| p["name"] == name).unwrap();
            found["standing"].as_str().unwrap().to_owned()
        })
    };
    let job = Job::local(REPO, "early/undo-mine", &cli_token("writer"));
    let run = proven(&job, &look, &files, &json!({}));
    yes(&run, &writer);
    assert_eq!(
        yes_by_looking_at_the_card(&run, &writer).status,
        201,
        "the list by its card"
    );
    let ci = Job::pull(REPO, 225, "early/undo-mine").at(&commit("e225"), 225);
    let run = proven(&ci, &look, &files, &json!({}));
    assert_eq!(standing(225), ["looks_right", "looks_right"], "both count");

    // Another person's Undo leaves the writer's.
    undo(&run, &other, "card/light.png");
    assert_eq!(standing(225), ["looks_right", "looks_right"], "not theirs");
    // The writer's own takes the early yes on the card, and the one that leans on it.
    yes(&run, &writer);
    undo(&run, &writer, "card/light.png");
    assert_eq!(standing(225), ["waits", "waits"], "none comes back");
    assert!(page(225)["early"].is_null(), "nothing of them stays");
}

pub(crate) fn a_note_outweighs_an_early_yes() {
    let writer = session("writer");
    let run = local("early/noted", b"noted before", b"noted after");
    let note = |words: &str| {
        let body = ask("card/light.png", "after", [0.1, 0.1, 0.2, 0.2], words);
        let answer = say(&run, "notes", Some(&writer), &[], &body);
        assert_eq!(answer.status, 201, "{}", answer.text());
        answer.json()["note"]["id"].as_str().unwrap().to_owned()
    };
    let origin = world().worker.url.clone();
    let resolve = |id: &str| {
        let answer = request(
            "POST",
            &format!("/api/v2/notes/{id}/resolve"),
            &[
                ("Origin", &origin),
                ("Content-Type", "application/json"),
                ("Cookie", &writer),
            ],
            Some(b"{}".to_vec()),
        );
        assert_eq!(answer.status, 200, "{}", answer.text());
    };
    // An open note is not settled by an early yes, as a verdict would: it is refused.
    let first = note("Too tight");
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(answer.text().contains("note"), "{}", answer.text());
    resolve(&first);
    yes(&run, &writer);
    // A note made after takes the yes back, and resolving it does not bring it again.
    let second = note("Still too tight");
    resolve(&second);
    on_ci(213, "early/noted", b"noted before", b"noted after");
    waits(213, "a note took it back");
}

pub(crate) fn an_early_yes_is_only_a_persons_on_a_finished_still() {
    let run = local("early/guards", b"guards before", b"guards after");
    let writer = session("writer");
    let reader = session("reader");
    let body = looks_right("card/light.png");
    let answer = say(&run, "verdicts", None, &[], &body);
    assert_eq!(answer.status, 401, "no session: {}", answer.text());
    let answer = say(&run, "verdicts", Some(&reader), &[], &body);
    assert_eq!(answer.status, 403, "a reader: {}", answer.text());
    let bearer = format!("Bearer {}", cli_token("writer"));
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[("Authorization", &bearer)],
        &body,
    );
    assert_eq!(answer.status, 403, "a token: {}", answer.text());
    let elsewhere = [("Origin", "https://elsewhere.test")];
    let answer = say(&run, "verdicts", Some(&writer), &elsewhere, &body);
    assert_eq!(answer.status, 403, "another site: {}", answer.text());

    // While the run goes its pictures may still be sent again, unseen.
    let job = Job::local(REPO, "early/going", &cli_token("writer"));
    let (look, files) = one_still(b"going before", b"going after");
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    let going = job.open(&["screens"]);
    let answer = job.finished_with_look(&going.id, &entry("screens", "passed"), &files, &look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in &files {
        job.send(bytes);
    }
    let answer = say(&going.id, "verdicts", Some(&writer), &[], &body);
    assert_eq!(answer.status, 409, "still running: {}", answer.text());
    assert!(answer.text().contains("finished"), "{}", answer.text());

    // A film is not compared exactly, so it waits for CI.
    let (look, files) = film_look(b"early film", &[1]);
    let job = Job::local(REPO, "early/film", &cli_token("writer"));
    let film = proven(&job, &look, &files, &json!({}));
    let answer = say(
        &film,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("checkout.webm"),
    );
    assert_eq!(answer.status, 409, "a film: {}", answer.text());
    assert!(answer.text().contains("still"), "{}", answer.text());
}

/// Says `list/light.png` of local run `run` looks right after looking at `card/light.png`.
fn yes_by_looking_at_the_card(run: &str, cookie: &str) -> Answer {
    let mut body = looks_right("list/light.png");
    body["looked"] = json!("card/light.png");
    say(run, "verdicts", Some(cookie), &[], &body)
}

pub(crate) fn an_early_yes_on_a_group_needs_ci_to_take_the_still_looked_at_too() {
    let writer = session("writer");
    let job = |branch: &str| Job::local(REPO, branch, &cli_token("writer"));
    let ci = |pull: u64, branch: &str| {
        Job::pull(REPO, pull, branch).at(&commit(&format!("e{pull}")), pull)
    };
    let standing = |pull: u64, picture: &str| {
        let review = page(pull)["review"].clone();
        let pictures = review["pictures"].as_array().unwrap().clone();
        let found = pictures.iter().find(|p| p["name"] == picture);
        found.unwrap_or_else(|| panic!("no {picture}: {review:#}"))["standing"].clone()
    };
    let (card, list): (&[&str], &[&str]) = (&["button", "title"], &["button"]);

    let (look, files) = two_stills((b"both card", card), (b"both list", list));
    let run = proven(&job("early/both"), &look, &files, &json!({}));
    yes(&run, &writer);
    let answer = yes_by_looking_at_the_card(&run, &writer);
    assert_eq!(answer.status, 201, "{}", answer.text());
    proven(&ci(216, "early/both"), &look, &files, &json!({}));
    assert_eq!(
        page(216)["review"]["state"],
        "approved",
        "both were taken as seen"
    );

    // CI took the list as it was, but not the card the person looked at in its place.
    let run = proven(&job("early/other-card"), &look, &files, &json!({}));
    yes(&run, &writer);
    assert_eq!(
        yes_by_looking_at_the_card(&run, &writer).status,
        201,
        "taken on the local run"
    );
    let (other, other_files) = two_stills((b"other card", card), (b"both list", list));
    proven(
        &ci(217, "early/other-card"),
        &other,
        &other_files,
        &json!({}),
    );
    assert_eq!(
        standing(217, "list/light.png"),
        "waits",
        "the card it leans on changed"
    );

    // The yes on the card was taken back, or someone else gave it: the list has none to lean on.
    let run = proven(&job("early/no-card"), &look, &files, &json!({}));
    yes(&run, &writer);
    assert_eq!(
        yes_by_looking_at_the_card(&run, &writer).status,
        201,
        "taken on the local run"
    );
    let answer = withdraw(&run, Some(&writer), &looks_right("card/light.png"));
    assert_eq!(answer.status, 200, "{}", answer.text());
    proven(&ci(218, "early/no-card"), &look, &files, &json!({}));
    assert_eq!(standing(218, "list/light.png"), "waits", "no yes on it");
    yes(&run, &session("early-counted"));
    let later = ci(218, "early/no-card").at(&commit("f218"), 9218);
    proven(&later, &look, &files, &json!({}));
    assert_eq!(
        standing(218, "card/light.png"),
        "looks_right",
        "their own yes"
    );
    assert_eq!(standing(218, "list/light.png"), "waits", "another person's");

    // The same when the other person's was there first.
    let run = proven(&job("early/their-card"), &look, &files, &json!({}));
    yes(&run, &session("early-counted"));
    assert_eq!(
        yes_by_looking_at_the_card(&run, &writer).status,
        201,
        "taken on the local run"
    );
    proven(&ci(222, "early/their-card"), &look, &files, &json!({}));
    assert_eq!(
        standing(222, "card/light.png"),
        "looks_right",
        "their own yes"
    );
    assert_eq!(
        standing(222, "list/light.png"),
        "waits",
        "they never looked"
    );

    // Both count, and then the one on the card is taken back: the list was never looked at.
    let run = proven(&job("early/late-undo"), &look, &files, &json!({}));
    yes(&run, &writer);
    assert_eq!(
        yes_by_looking_at_the_card(&run, &writer).status,
        201,
        "taken on the local run"
    );
    let later = proven(&ci(221, "early/late-undo"), &look, &files, &json!({}));
    assert_eq!(
        standing(221, "list/light.png"),
        "looks_right",
        "it leans on the card"
    );
    let answer = withdraw(&later, Some(&writer), &looks_right("card/light.png"));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(standing(221, "card/light.png"), "waits", "taken back");
    assert_eq!(
        standing(221, "list/light.png"),
        "waits",
        "nothing to lean on"
    );

    // The card does not show all that changed on the list.
    let (look, files) = two_stills((b"less card", list), (b"more list", card));
    let run = proven(&job("early/less"), &look, &files, &json!({}));
    yes(&run, &writer);
    let answer = yes_by_looking_at_the_card(&run, &writer);
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(answer.text().contains("changed"), "{}", answer.text());
}

pub(crate) fn a_local_run_never_changes_what_it_showed_before_an_early_yes() {
    let writer = session("writer");
    let screens = entry("screens", "passed");
    let (look, shown) = one_still(b"swap before", b"swap after");
    let (_, other) = one_still(b"swap before", b"swap after, another");
    let (_, another_before) = one_still(b"swap before, another", b"swap after");
    let mut elsewhere = look.clone();
    elsewhere["items"][0]["comparison"] = compared(&["title"]);
    let refs = |files: &[(&'static str, Vec<u8>)]| files.to_vec();
    // What the run says after it showed the picture, as the check's end again or as another's.
    let cases: [(&str, Value, Vec<_>, &str); 5] = [
        ("after", look.clone(), refs(&other), "screens"),
        ("before", look.clone(), refs(&another_before), "screens"),
        ("comparison", elsewhere.clone(), refs(&shown), "screens"),
        ("gone and back", look.clone(), Vec::new(), "screens"),
        ("another check", Value::Null, refs(&other), "pages"),
    ];
    for (why, then, files, check) in cases {
        let job = Job::local(
            REPO,
            &format!("early/swap-{}", why.replace(' ', "-")),
            &cli_token("writer"),
        );
        let run = job.open(&["screens"]).id;
        let shown: Vec<(&str, &[u8])> = shown.iter().map(|(p, b)| (*p, b.as_slice())).collect();
        let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
        assert_eq!(
            job.finished_with_look(&run, &screens, &shown, &look).status,
            200,
            "the first end is taken"
        );
        for (_, bytes) in &shown {
            job.send(bytes);
        }
        let swapped = if then.is_null() {
            job.finished(&run, &entry(check, "passed"), &files)
        } else {
            job.finished_with_look(&run, &screens, &files, &then)
        };
        assert_eq!(swapped.status, 409, "{why}: {}", swapped.text());
        assert!(
            swapped.text().contains("already showed"),
            "{why}: {}",
            swapped.text()
        );
        // What it showed first is what it ends with, and what the yes is on.
        let answer = job.close_with(
            &run,
            std::slice::from_ref(&screens),
            std::slice::from_ref(&look),
            &shown,
            &json!({}),
        );
        assert_eq!(answer.status, 200, "{why}: {}", answer.text());
        yes(&run, &writer);
    }

    // Swapped only as the run ends.
    let shown: Vec<(&str, &[u8])> = shown.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    let other: Vec<(&str, &[u8])> = other.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    for (branch, last, files) in [
        ("early/swap-done-file", &look, &other),
        ("early/swap-done-look", &elsewhere, &shown),
    ] {
        let job = Job::local(REPO, branch, &cli_token("writer"));
        let run = job.open(&["screens"]).id;
        assert_eq!(
            job.finished_with_look(&run, &screens, &shown, &look).status,
            200,
            "the first end is taken"
        );
        for (_, bytes) in &shown {
            job.send(bytes);
        }
        let close = || {
            job.close_with(
                &run,
                std::slice::from_ref(&screens),
                std::slice::from_ref(last),
                files,
                &json!({}),
            )
        };
        // The host first says which bytes it lacks.
        let mut answer = close();
        if answer.status == 409 {
            for (_, bytes) in files {
                job.send(bytes);
            }
            answer = close();
        }
        assert_eq!(answer.status, 409, "{branch}: {}", answer.text());
        assert!(
            answer.text().contains("already showed"),
            "{branch}: {}",
            answer.text()
        );
    }

    // A film beside the still, whose times lose their last digit on the way to done: no swap.
    let (film, film_files) = film_look(b"swap film", &[1]);
    let with_film = |at: f64| {
        let mut both = look.clone();
        let mut film = film["items"][0].clone();
        film["comparison"]["pairs"][1]["before_at"] = json!(at);
        both["items"].as_array_mut().unwrap().push(film);
        both
    };
    let job = Job::local(REPO, "early/swap-film", &cli_token("writer"));
    let run = job.open(&["screens"]).id;
    let mut all = shown.clone();
    all.extend(film_files.iter().map(|(p, b)| (*p, b.as_slice())));
    let ended = job.finished_with_look(&run, &screens, &all, &with_film(0.233_333_333_333_333_34));
    assert_eq!(ended.status, 200, "{}", ended.text());
    for (_, bytes) in &all {
        job.send(bytes);
    }
    let answer = job.close_with(
        &run,
        std::slice::from_ref(&screens),
        &[with_film(0.233_333_333_333_333_36)],
        &all,
        &json!({}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    yes(&run, &writer);

    // The same check's end sent twice, as a retry does, swaps nothing.
    let job = Job::local(REPO, "early/swap-none", &cli_token("writer"));
    let run = job.open(&["screens"]).id;
    for _ in 0..2 {
        assert_eq!(
            job.finished_with_look(&run, &screens, &shown, &look).status,
            200,
            "the first end is taken"
        );
    }
    let answer = job.close_with(
        &run,
        std::slice::from_ref(&screens),
        std::slice::from_ref(&look),
        &shown,
        &json!({}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    yes(&run, &writer);
}

pub(crate) fn an_early_yes_is_never_on_a_picture_shown_in_the_place_of_another() {
    let writer = session("writer");
    let screens = entry("screens", "passed");
    // A browser asks for `x/../y` at `y`, so the page would show that file and not the one named.
    let (look, files) = one_still(b"path before", b"path after");
    let job = Job::local(REPO, "early/paths", &cli_token("writer"));
    let run = job.open(&["screens"]).id;
    for path in [
        "looks/screens/after/x/../card/light.png",
        "looks/screens/after/./card/light.png",
        "looks/screens/after//card/light.png",
        "looks/screens/after/card/light.png\0",
    ] {
        let mut bad = look.clone();
        bad["items"][0]["after"] = json!(path);
        let named = [(files[0].0, files[0].1.as_slice()), (path, &files[1].1)];
        let good: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
        for (look, files) in [(&bad, &good[..]), (&look, &named[..])] {
            let answer = job.finished_with_look(&run, &screens, files, look);
            assert_eq!(
                answer.status,
                400,
                "a check's end, {path:?}: {}",
                answer.text()
            );
            let answer = job.close_with(
                &run,
                std::slice::from_ref(&screens),
                std::slice::from_ref(look),
                files,
                &json!({}),
            );
            assert_eq!(answer.status, 400, "done, {path:?}: {}", answer.text());
        }
    }

    // Two pictures of one name: which one the person means is not known.
    let (mut look, files) = two_stills((b"twin one", &["button"]), (b"twin two", &["title"]));
    look["items"][1]["name"] = json!("card/light.png");
    let job = Job::local(REPO, "early/twins", &cli_token("writer"));
    let run = proven(&job, &look, &files, &json!({}));
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(answer.text().contains("more than one"), "{}", answer.text());
}

pub(crate) fn giving_an_early_yes_asks_github_and_not_the_cache() {
    let fresh = session("early-fresh");
    let first = local("early/fresh", b"fresh before", b"fresh after");
    // GitHub's word that they may write is kept for minutes from here on.
    yes(&first, &fresh);
    world().github.stop_reading(REPO, "early-fresh");
    let answer = say(
        &first,
        "verdicts",
        Some(&fresh),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 403, "{}", answer.text());
}

pub(crate) fn a_run_ends_once_so_an_early_yes_is_settled_once() {
    // Two ends of one run at once, as a retry and its first try: one ends it, and only what that
    // one shows is settled.
    let branch = "early/once";
    yes(
        &local(branch, b"once before", b"once after"),
        &session("writer"),
    );
    let job = Job::pull(REPO, 219, branch).at(&commit("e219"), 219);
    let run = job.open(&["screens"]).id;
    let screens = entry("screens", "passed");
    let ends = [b"once after".as_slice(), b"once after, moved"]
        .map(|after| one_still(b"once before", after));
    for (_, bytes) in ends.iter().flat_map(|(_, files)| files) {
        job.send(bytes);
    }
    let end = |(look, files): &(Value, Vec<(&'static str, Vec<u8>)>)| {
        let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
        job.finished_with_look(&run, &screens, &files, look);
        for (_, bytes) in &files {
            job.send(bytes);
        }
        let close = || {
            job.close_with(
                &run,
                std::slice::from_ref(&screens),
                std::slice::from_ref(look),
                &files,
                &json!({}),
            )
        };
        close().status
    };
    let mut said = std::thread::scope(|s| {
        let both: Vec<_> = ends.iter().map(|e| s.spawn(|| end(e))).collect();
        both.into_iter()
            .map(|t| t.join().unwrap())
            .collect::<Vec<_>>()
    });
    said.sort_unstable();
    assert_eq!(said, [200, 409], "one ends it");
    let snapshot = page(219);
    let shows = snapshot["runs"][0]["checks"][0]["keys"]["card/light.png"].clone();
    let counts = snapshot["review"]["state"] == "approved";
    assert_eq!(counts, shows == sha256(b"once after"), "{snapshot:#}");
}

pub(crate) fn an_early_yes_counts_only_when_each_leg_took_the_picture_seen() {
    let branch = "early/legs";
    yes(
        &local(branch, b"legs before", b"legs after"),
        &session("writer"),
    );
    let linux = Job::pull(REPO, 220, branch)
        .at(&commit("e220"), 220)
        .on("runner-linux");
    let (look, files) = one_still(b"legs before", b"legs after");
    let took = proven(&linux, &look, &files, &json!({}));
    assert_eq!(
        page(220)["review"]["state"],
        "approved",
        "the only leg there is took it"
    );
    // The other leg ends with the same picture, from another before.
    let (look, files) = one_still(b"legs before, moved", b"legs after");
    proven(&linux.on("runner-macos"), &look, &files, &json!({}));
    assert_eq!(
        page(220)["early"][0]["counted"],
        json!([took]),
        "the leg that took it"
    );
    waits(220, "one leg took another before");
}
