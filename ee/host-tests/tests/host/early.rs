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

pub fn an_early_yes_counts_once_ci_takes_the_same_picture() {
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
    assert_eq!(answer.json()["early"]["run"], run.as_str());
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
    assert_eq!(next("f201", b"same after"), "approved");
    assert_eq!(asked(), before + 2, "asked for each CI run");
    assert_eq!(next("g201", b"another after"), "waits");
    assert_eq!(asked(), before + 2, "nothing to settle, nobody asked");
}

pub fn an_early_yes_never_counts_for_what_ci_shows_otherwise() {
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
    let (mut look, files) = one_still(b"pointed before", b"pointed after");
    let job = Job::local(REPO, "early/pointed", &cli_token("writer"));
    yes(&proven(&job, &look, &files, &json!({})), &writer);
    look["items"][0]["change"] = json!("unreadable");
    let job = Job::pull(REPO, 205, "early/pointed").at(&commit("e205"), 205);
    proven(&job, &look, &files, &json!({}));
    waits(205, "compared otherwise");
}

pub fn an_early_yes_needs_write_access_again_when_ci_ends() {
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

pub fn an_early_yes_never_counts_for_a_fork_or_another_event() {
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

pub fn an_early_yes_taken_back_counts_no_more() {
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
    assert_eq!(page(212)["review"]["state"], "approved");
    assert_ne!(ci, later);
    // Taken back on the CI run it counts for, it is gone everywhere.
    let answer = withdraw(&later, Some(&writer), &body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    waits(212, "taken back on CI");
    assert!(page(212)["early"].is_null());
}

pub fn a_note_outweighs_an_early_yes() {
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

pub fn an_early_yes_is_only_a_persons_on_a_finished_still() {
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
