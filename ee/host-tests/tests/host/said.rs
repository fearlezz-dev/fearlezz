//! What a person says of many pictures at once: quick presses a page gathered into one ask, and
//! everything that was left. One ask is one write, whatever it holds; what no longer fits is
//! refused by itself.

use super::*;

/// Nothing was refused.
const NONE: [u64; 0] = [];

/// The look of check `screens` with `count` changed stills, each with bytes of its own named by
/// `tag`, and its files.
fn stills(tag: &str, count: usize) -> (Value, Vec<(String, Vec<u8>)>) {
    let mut items = Vec::new();
    let mut files = Vec::new();
    for k in 0..count {
        let name = picture(k);
        let before = format!("looks/screens/before/{name}");
        let after = format!("looks/screens/after/{name}");
        items.push(still(&name, "changed", Some(&before), Some(&after)));
        files.push((before, format!("{tag} before {k}").into_bytes()));
        files.push((after, format!("{tag} after {k}").into_bytes()));
    }
    (look_of("screens", &items), files)
}

fn picture(k: usize) -> String {
    format!("screen-{k:03}/light.png")
}

/// A finished run of `job` with `count` changed stills of `tag`.
fn proven_stills(job: &Job, tag: &str, count: usize) -> String {
    let (look, files) = stills(tag, count);
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(p, b)| (p.as_str(), b.clone())).collect();
    proven(job, &look, &files, &json!({}))
}

fn right(k: usize, tag: &str) -> Value {
    let key = sha256(format!("{tag} after {k}").as_bytes());
    json!({"check": "screens", "picture": picture(k), "say": "looks_right", "key": key})
}

fn back(k: usize) -> Value {
    json!({"check": "screens", "picture": picture(k), "say": "take_back"})
}

/// The person's Undo of what they said last.
fn mine(k: usize) -> Value {
    json!({"check": "screens", "picture": picture(k), "say": "take_back", "own": true, "mine": true})
}

fn snapshot(pull: u64) -> Value {
    live(&format!("/owner/review/pull/{pull}"), &[]).json()
}

/// The pictures that look right on the work, by name.
fn rights(snapshot: &Value) -> Vec<String> {
    let mut names: Vec<String> = snapshot["verdicts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v["picture"].as_str().map(str::to_owned))
        .collect();
    names.sort();
    names
}

fn refused(answer: &Answer) -> Vec<u64> {
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = answer.json();
    let refused = answer["refused"].as_array().cloned().unwrap_or_default();
    refused.iter().filter_map(|r| r["at"].as_u64()).collect()
}

fn note(run: &str, cookie: &str, k: usize, also: &[usize]) {
    let also: Vec<String> = also.iter().map(|k| picture(*k)).collect();
    let body = json!({
        "check": "screens", "picture": picture(k), "side": "after",
        "region": {"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2}, "words": "Too tight", "also": also,
    });
    let answer = say(run, "notes", Some(cookie), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
}

/// Every saying of an ask was taken.
fn all_taken(answer: &Answer) {
    assert_eq!(refused(answer), NONE, "{}", answer.text());
}

/// Exactly the pictures `names` look right on the work `snapshot` is of.
fn right_on(snapshot: &Value, names: &[String]) {
    assert_eq!(rights(snapshot), names, "{:#}", snapshot["verdicts"]);
}

/// The review of pull request `pull` stands at `state`.
fn review_is(pull: u64, state: &str) {
    let review = review_of(pull);
    assert_eq!(review["state"], state, "{review:#}");
}

pub(crate) fn a_burst_is_one_write_that_holds_after_a_reload() {
    let job = Job::pull("owner/review", 171, "review/burst").at(&commit("a171"), 1171);
    let run = proven_stills(&job, "burst", 60);
    let writer = sign_in("writer-code", "/");
    let seq = |s: &Value| s["seq"].as_u64().unwrap_or_default();
    review_is(171, "waits");
    let before = snapshot(171);

    let said: Vec<Value> = (0..60).map(|k| right(k, "burst")).collect();
    let answer = say(&run, "said", Some(&writer), &[], &json!({ "said": said }));
    all_taken(&answer);
    let after = snapshot(171);
    assert_eq!(
        rights(&after).len(),
        60,
        "every picture of the burst looks right"
    );
    assert_eq!(after["verdicts"][0]["by"], "writer", "{after:#}");
    // One event for what was said and one for the review it moved, not one per picture.
    assert_eq!(
        seq(&after) - seq(&before),
        2,
        "one event for the burst and one for its review"
    );
    review_is(171, "approved");

    let said: Vec<Value> = (0..60).map(back).collect();
    let answer = say(&run, "said", Some(&writer), &[], &json!({ "said": said }));
    all_taken(&answer);
    right_on(&snapshot(171), &[]);
    review_is(171, "waits");
}

pub(crate) fn sayings_hold_in_order_and_settle_notes_as_each_alone() {
    let job = Job::pull("owner/review", 172, "review/sayings").at(&commit("a172"), 1172);
    let run = proven_stills(&job, "order", 5);
    let writer = sign_in("writer-code", "/");
    note(&run, &writer, 0, &[]);
    note(&run, &writer, 1, &[2, 3]);
    let said = json!([
        right(0, "order"),
        back(0),
        right(2, "order"),
        back(4),
        right(4, "order")
    ]);
    let answer = say(&run, "said", Some(&writer), &[], &json!({ "said": said }));
    all_taken(&answer);
    let snapshot = snapshot(172);
    right_on(&snapshot, &[picture(2), picture(4)]);
    // The note on the first is settled though its looks right was taken back; the one made on the
    // second only let go of the third.
    let notes = snapshot["notes"].as_array().cloned().unwrap_or_default();
    assert_eq!(notes.len(), 1, "{snapshot:#}");
    assert_eq!(
        notes[0]["picture"],
        picture(1),
        "the note made on the second stays"
    );
    assert_eq!(
        notes[0]["also"],
        json!([picture(3)]),
        "it let go of the third only"
    );
}

pub(crate) fn a_saying_that_no_longer_fits_is_refused_by_itself() {
    let job = Job::pull("owner/review", 173, "review/stale").at(&commit("a173"), 1173);
    let run = proven_stills(&job, "stale", 3);
    let writer = sign_in("writer-code", "/");
    let said = json!([
        right(0, "stale"),
        right(1, "what it showed before"),
        right(9, "stale"),
        right(2, "stale")
    ]);
    let answer = say(&run, "said", Some(&writer), &[], &json!({ "said": said }));
    assert_eq!(refused(&answer), [1, 2], "{}", answer.text());
    assert!(
        answer.text().contains("something else than you saw"),
        "{}",
        answer.text()
    );
    right_on(&snapshot(173), &[picture(0), picture(2)]);
}

pub(crate) fn everything_left_leaves_notes_and_others_words_alone() {
    let job = Job::pull("owner/review", 174, "review/rest").at(&commit("a174"), 1174);
    let run = proven_stills(&job, "rest", 5);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    note(&run, &writer, 0, &[1]);
    let one = json!({ "said": [right(2, "rest")] });
    all_taken(&say(&run, "said", Some(&admin), &[], &one));

    let said: Vec<Value> = (0..5).map(|k| right(k, "rest")).collect();
    let all = json!({ "said": said, "rest": true });
    let answer = say(&run, "said", Some(&writer), &[], &all);
    assert_eq!(refused(&answer), [0, 1, 2], "{}", answer.text());
    let now = snapshot(174);
    right_on(&now, &[picture(2), picture(3), picture(4)]);
    assert_eq!(now["notes"].as_array().map(Vec::len), Some(1), "{now:#}");
    let theirs = now["verdicts"]
        .as_array()
        .and_then(|all| all.iter().find(|v| v["picture"] == picture(2)));
    assert_eq!(
        theirs.map(|v| v["by"].clone()),
        Some(json!("admin")),
        "another person's word stays theirs"
    );
    // What it said is not said again, and nothing left is no failure.
    let seq = now["seq"].clone();
    let answer = say(&run, "said", Some(&writer), &[], &all);
    assert_eq!(refused(&answer), [0, 1, 2, 3, 4], "{}", answer.text());
    assert_eq!(
        snapshot(174)["seq"],
        seq,
        "nothing new was said, so nothing was written"
    );
    review_is(174, "needs_change");
}

pub(crate) fn everything_left_is_of_the_newest_head_only() {
    let first = Job::pull("owner/review", 182, "review/moved").at(&commit("a182"), 1182);
    let run = proven_stills(&first, "moved", 2);
    let writer = sign_in("writer-code", "/");
    let second = first.at(&commit("b182"), 2182);
    let newer = proven_stills(&second, "moved on", 2);
    let said = json!([right(0, "moved"), right(1, "moved")]);
    let answer = say(
        &run,
        "said",
        Some(&writer),
        &[],
        &json!({ "said": said, "rest": true }),
    );
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(answer.text().contains("newer push"), "{}", answer.text());
    right_on(&snapshot(182), &[]);

    // What was seen on the older push says nothing of the newer one, whose pictures show other.
    let answer = say(
        &newer,
        "said",
        Some(&writer),
        &[],
        &json!({ "said": said, "rest": true }),
    );
    assert_eq!(refused(&answer), [0, 1], "{}", answer.text());
    review_is(182, "waits");
}

pub(crate) fn many_at_once_need_what_one_verdict_needs() {
    let job = Job::pull("owner/review", 176, "review/limits").at(&commit("a176"), 1176);
    let run = proven_stills(&job, "limits", 2);
    let writer = sign_in("writer-code", "/");
    let reader = sign_in("reader-code", "/");
    let auth = format!("Bearer {}", job.token());
    let all = json!({ "said": [right(0, "limits"), right(1, "limits")], "rest": true });
    let status = |cookie: Option<&str>, headers: &[(&str, &str)], body: &Value| {
        say(&run, "said", cookie, headers, body).status
    };
    assert_eq!(status(None, &[], &all), 401, "without a session");
    assert_eq!(
        status(Some(&reader), &[], &all),
        403,
        "without write access"
    );
    assert_eq!(
        status(Some(&writer), &[("Origin", "https://elsewhere.test")], &all),
        403,
        "from another site"
    );
    assert_eq!(
        status(Some(&writer), &[("Authorization", &auth)], &all),
        403,
        "with a token"
    );
    assert_eq!(
        status(Some(&writer), &[], &json!({ "said": [] })),
        400,
        "of nothing"
    );
    let many: Vec<Value> = std::iter::repeat_n(right(0, "limits"), 1001).collect();
    assert_eq!(
        status(Some(&writer), &[], &json!({ "said": many })),
        400,
        "of too many"
    );
    // Everything left is looks right of what was seen, or that taken back, never both.
    let both = json!({ "said": [right(0, "limits"), back(1)], "rest": true });
    assert_eq!(status(Some(&writer), &[], &both), 400, "both at once");
    let mut unseen = right(0, "limits");
    if let Some(saying) = unseen.as_object_mut() {
        saying.remove("key");
    }
    let unseen = json!({ "said": [unseen], "rest": true });
    assert_eq!(
        status(Some(&writer), &[], &unseen),
        400,
        "of a picture not seen"
    );
    right_on(&snapshot(176), &[]);
}

pub(crate) fn a_local_run_takes_no_verdicts_at_once() {
    let job = Job::local("owner/early", "early/at-once", &notes::cli_token("writer"));
    let run = proven_stills(&job, "local", 1);
    let writer = sign_in("writer-code", "/");
    let body = json!({ "said": [right(0, "local")] });
    let answer = say(&run, "said", Some(&writer), &[], &body);
    assert_eq!(answer.status, 409, "{}", answer.text());
}

pub(crate) fn taking_everything_back_leaves_what_another_person_said() {
    let first = Job::pull("owner/review", 177, "review/undo-all").at(&commit("a177"), 1177);
    let run = proven_stills(&first, "undo", 3);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let said: Vec<Value> = (0..3).map(|k| right(k, "undo")).collect();
    let all = json!({ "said": said, "rest": true });
    all_taken(&say(&run, "said", Some(&writer), &[], &all));
    let one = json!({ "said": [right(1, "undo")] });
    all_taken(&say(&run, "said", Some(&admin), &[], &one));

    // A newer push does not keep a person from taking back what they said.
    proven_stills(&first.at(&commit("b177"), 2177), "undo", 3);
    let undo = json!({ "said": [back(0), back(1), back(2)], "rest": true });
    let answer = say(&run, "said", Some(&writer), &[], &undo);
    assert_eq!(refused(&answer), [1], "{}", answer.text());
    assert!(answer.text().contains("admin said"), "{}", answer.text());
    let now = snapshot(177);
    right_on(&now, &[picture(1)]);
    assert_eq!(now["verdicts"][0]["by"], "admin", "{now:#}");
}

pub(crate) fn everything_left_and_notes_at_once_never_settle_a_note() {
    let job = Job::pull("owner/review", 178, "review/race").at(&commit("a178"), 1178);
    let run = proven_stills(&job, "race", 12);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let said: Vec<Value> = (0..12).map(|k| right(k, "race")).collect();
    let all = json!({ "said": said, "rest": true });
    let status = std::thread::scope(|s| {
        let bulk = s.spawn(|| say(&run, "said", Some(&writer), &[], &all).status);
        for k in 0..6 {
            let (run, admin) = (&run, &admin);
            s.spawn(move || note(run, admin, k, &[]));
        }
        bulk.join().unwrap()
    });
    // Notes that kept coming in between ask the person to look again, and then nothing was said.
    assert!(status == 200 || status == 409, "{status}");
    let now = snapshot(178);
    assert_eq!(now["notes"].as_array().map(Vec::len), Some(6), "{now:#}");
    let unnoted: Vec<String> = (6..12).map(picture).collect();
    let expected = if status == 200 { unnoted } else { Vec::new() };
    right_on(&now, &expected);
}

pub(crate) fn a_page_that_does_not_know_many_at_once_opens_again() {
    let job = Job::pull("owner/review", 179, "review/older-page").at(&commit("a179"), 1179);
    let run = proven_stills(&job, "older", 3);
    let writer = sign_in("writer-code", "/");
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}/owner/review/pull/179", world().worker.url));
    browser.wait_for(
        "location.pathname === '/owner/review/pull/179' && document.readyState === 'complete'",
    );
    browser.eval(
        "Promise.all([['older', ''], ['newer', '?knows=said']].map(([name, query]) => new Promise((done) => { \
         const page = window[name] = { kinds: [] }; \
         const socket = new WebSocket(`ws://${location.host}/live/owner/review/pull/179${query}`); \
         socket.onmessage = (m) => { const said = JSON.parse(m.data); page.kinds.push(said.change?.kind ?? said.kind); done(true); }; \
         socket.onclose = (e) => { page.closed = e.code; }; })))",
    );
    // One alone is an event both know.
    let one = json!({ "said": [right(0, "older")] });
    say(&run, "said", Some(&writer), &[], &one);
    browser.wait_for("window.older.kinds.includes('verdict')");
    let two = json!({ "said": [right(1, "older"), right(2, "older")] });
    say(&run, "said", Some(&writer), &[], &two);
    browser.wait_for("window.newer.kinds.includes('said')");
    // Any code but 1008, on which a page says its work is gone.
    browser.wait_for("window.older.closed === 4000");
    assert_eq!(
        browser.eval("window.older.kinds.includes('said')"),
        json!(false),
        "a page that does not know the event never gets it"
    );
    assert_eq!(
        browser.eval("window.newer.closed ?? null"),
        json!(null),
        "a page that knows it stays open"
    );
}

pub(crate) fn a_late_ask_never_undoes_what_was_said_after_it() {
    let job = Job::pull("owner/review", 180, "review/late").at(&commit("a180"), 1180);
    let run = proven_stills(&job, "late", 4);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let ask = |cookie: &str, body: &Value| refused(&say(&run, "said", Some(cookie), &[], body));

    // The page was left while its first ask was under way: an undo, a note and a looks right on
    // another picture reach the host before it.
    let undo = json!({ "said": [back(0)], "id": "second", "after": ["first"] });
    assert_eq!(ask(&writer, &undo), NONE, "the undo that came first");
    let noted = json!({
        "check": "screens", "picture": picture(1), "side": "after",
        "region": {"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2}, "words": "Too tight", "after": ["first"],
    });
    assert_eq!(
        say(&run, "notes", Some(&writer), &[], &noted).status,
        201,
        "the note that came first"
    );
    let first: Vec<Value> = (0..3).map(|k| right(k, "late")).collect();
    let first = json!({ "said": first, "id": "first" });
    assert_eq!(
        ask(&writer, &first),
        [0, 1],
        "the late ask says nothing of what was said after it"
    );
    let now = snapshot(180);
    right_on(&now, &[picture(2)]);
    assert_eq!(now["notes"].as_array().map(Vec::len), Some(1), "{now:#}");

    // In order it comes to the same, and what is said later still holds.
    let third = json!({ "said": [right(3, "late")], "id": "third" });
    assert_eq!(ask(&writer, &third), NONE, "a third in order");
    let undo = json!({ "said": [back(3)], "id": "fourth", "after": ["none", "third"] });
    assert_eq!(ask(&writer, &undo), NONE, "its undo in order");
    right_on(&snapshot(180), &[picture(2)]);
    let again = json!({ "said": [right(3, "late")], "id": "fifth" });
    assert_eq!(ask(&writer, &again), NONE, "said again later");

    // Everything that was left, arriving after its Undo, comes to nothing too; an id is only of
    // the person who gave it.
    let undo = json!({ "said": [back(0)], "rest": true, "after": ["sixth"] });
    assert_eq!(
        ask(&writer, &undo),
        NONE,
        "the undo of everything that was left, first"
    );
    let rest = json!({ "said": [right(0, "late")], "rest": true, "id": "sixth" });
    assert_eq!(ask(&writer, &rest), [0], "everything that was left, late");
    assert_eq!(ask(&admin, &rest), NONE, "an id is only of who gave it");
    let long = json!({ "said": [back(0)], "id": "x".repeat(65) });
    assert_eq!(
        say(&run, "said", Some(&writer), &[], &long).status,
        400,
        "an id too long"
    );
    let many = json!({ "said": [back(0)], "after": vec!["x"; 21] });
    assert_eq!(
        say(&run, "said", Some(&writer), &[], &many).status,
        400,
        "too many earlier asks"
    );
}

pub(crate) fn taking_everything_back_leaves_words_on_other_content() {
    let first = Job::pull("owner/review", 181, "review/undo-older").at(&commit("a181"), 1181);
    let run = proven_stills(&first, "older", 2);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let theirs = json!({ "said": [right(0, "older"), right(1, "older")] });
    all_taken(&say(&run, "said", Some(&admin), &[], &theirs));

    // The next push shows something else, which the writer says all looks right, and takes back.
    let run = proven_stills(&first.at(&commit("b181"), 2181), "newer", 2);
    let said = json!({ "said": [right(0, "newer"), right(1, "newer")], "rest": true });
    all_taken(&say(&run, "said", Some(&writer), &[], &said));
    assert_eq!(
        rights(&snapshot(181)).len(),
        4,
        "both words stand, each on its content"
    );
    let undo = json!({ "said": [back(0), back(1)], "rest": true });
    all_taken(&say(&run, "said", Some(&writer), &[], &undo));
    let now = snapshot(181);
    right_on(&now, &[picture(0), picture(1)]);
    let by: Vec<&Value> = now["verdicts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| &v["by"])
        .collect();
    assert_eq!(by, ["admin", "admin"], "{now:#}");
}

/// Who said each looks right that stands on the work, by its picture.
fn givers(snapshot: &Value) -> Vec<(String, String)> {
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let mut given: Vec<_> = snapshot["verdicts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| (word(&v["picture"]), word(&v["by"])))
        .collect();
    given.sort();
    given
}

pub(crate) fn undoing_ones_last_leaves_everyone_elses_and_nothing_of_ones_own() {
    let first = Job::pull("owner/review", 184, "review/undo-mine").at(&commit("a184"), 1184);
    let run = proven_stills(&first, "mine older", 3);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let ask = |run: &str, cookie: &str, said: Vec<Value>| {
        say(run, "said", Some(cookie), &[], &json!({ "said": said }))
    };
    // Before the push the admin said the first looks right, and the writer the second.
    all_taken(&ask(&run, &admin, vec![right(0, "mine older")]));
    all_taken(&ask(&run, &writer, vec![right(1, "mine older")]));

    // The writer says all three look right now, and the admin the third since.
    let run = proven_stills(&first.at(&commit("b184"), 2184), "mine", 3);
    let all = (0..3).map(|k| right(k, "mine")).collect();
    all_taken(&ask(&run, &writer, all));
    all_taken(&ask(&run, &admin, vec![right(2, "mine")]));

    let undo = || (0..3).map(mine).collect();
    all_taken(&ask(&run, &writer, undo()));
    let theirs = [0, 2].map(|k| (picture(k), "admin".to_owned()));
    let now = snapshot(184);
    assert_eq!(givers(&now), theirs, "{now:#}");
    // The older one holds for what the picture showed then alone.
    let standing: Vec<&Value> = (0..3)
        .map(|k| &now["review"]["pictures"][k]["standing"])
        .collect();
    assert_eq!(standing, ["waits", "waits", "looks_right"], "{now:#}");
    // With nothing of theirs left it changes nothing.
    all_taken(&ask(&run, &writer, undo()));
    assert_eq!(givers(&snapshot(184)), theirs, "said again");

    // The old pictures again: the admin's word on the first holds, and nothing of the writer's.
    proven_stills(&first.at(&commit("c184"), 3184), "mine older", 3);
    let now = snapshot(184);
    let standing: Vec<&Value> = (0..3)
        .map(|k| &now["review"]["pictures"][k]["standing"])
        .collect();
    assert_eq!(standing, ["looks_right", "waits", "waits"], "{now:#}");
}

pub(crate) fn a_looks_right_and_its_undo_in_one_ask_come_to_nothing() {
    let job = Job::pull("owner/review", 185, "review/undo-at-once").at(&commit("a185"), 1185);
    let run = proven_stills(&job, "at once", 2);
    let writer = sign_in("writer-code", "/");
    let both = json!({ "said": [right(0, "at once"), right(1, "at once"), mine(0)] });
    all_taken(&say(&run, "said", Some(&writer), &[], &both));
    right_on(&snapshot(185), &[picture(1)]);
    // Said again after its undo it stands.
    let again = json!({ "said": [mine(1), right(1, "at once")] });
    all_taken(&say(&run, "said", Some(&writer), &[], &again));
    right_on(&snapshot(185), &[picture(1)]);

    // Sent as the page is left, it holds though the looks right arrives after it.
    let undo = json!({ "said": [mine(0)], "id": "undo", "after": ["yes"] });
    all_taken(&say(&run, "said", Some(&writer), &[], &undo));
    let late = json!({ "said": [right(0, "at once")], "id": "yes" });
    assert_eq!(
        refused(&say(&run, "said", Some(&writer), &[], &late)),
        [0],
        "the undo came first"
    );
    right_on(&snapshot(185), &[picture(1)]);

    // `own` alone, as an older page says it of a film, never takes anything back on a still.
    let own = json!({ "said": [{"check": "screens", "picture": picture(1), "say": "take_back", "own": true}] });
    assert_eq!(
        refused(&say(&run, "said", Some(&writer), &[], &own)),
        [0],
        "`own` alone on a still"
    );
    right_on(&snapshot(185), &[picture(1)]);
}

/// What the page names a note in these words by (`fearlezz_proof::notes::words_key`).
const TOO_TIGHT: &str = "56552541b1b1eb65";

/// A looks right on picture `k` by a page that showed exactly `notes` on it.
fn right_showing(k: usize, tag: &str, notes: &Value) -> Value {
    let mut saying = right(k, tag);
    saying["notes"] = notes.clone();
    saying
}

/// The open notes of the work, by id: the words, and every picture each is on.
fn open_notes(snapshot: &Value) -> Vec<(String, String, Vec<String>)> {
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    snapshot["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| {
            let also = n["also"].as_array().into_iter().flatten().map(word);
            let on = std::iter::once(word(&n["picture"])).chain(also).collect();
            (word(&n["id"]), word(&n["words"]), on)
        })
        .collect()
}

pub(crate) fn a_looks_right_settles_only_the_notes_it_was_shown() {
    let job = Job::pull("owner/review", 270, "review/unseen-note").at(&commit("a270"), 1270);
    let run = proven_stills(&job, "seen", 3);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let ask = |said: Value| {
        refused(&say(
            &run,
            "said",
            Some(&writer),
            &[],
            &json!({ "said": said, "id": "press" }),
        ))
    };

    // A yes on a change of three pictures, pressed while no note was there: another person's on
    // the second reaches the host before it. The others look right all the same.
    note(&run, &admin, 1, &[]);
    let none = json!([]);
    let pressed: Vec<Value> = (0..3).map(|k| right_showing(k, "seen", &none)).collect();
    assert_eq!(ask(json!(pressed)), [1], "the one with the unseen note");
    let now = snapshot(270);
    right_on(&now, &[picture(0), picture(2)]);
    let notes = open_notes(&now);
    assert_eq!(notes.len(), 1, "{now:#}");
    review_is(270, "needs_change");

    // Shown, and edited before the press arrives: the new words were not read.
    let id = notes[0].0.clone();
    let shown = json!([{ "id": id, "words": TOO_TIGHT }]);
    let words = json!({ "words": "Much too tight" });
    let answer = notes::edit(&id, Some(&admin), &words);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let pressed = json!([right_showing(1, "seen", &shown)]);
    assert_eq!(ask(pressed.clone()), [0], "other words than it showed");
    assert_eq!(
        open_notes(&snapshot(270))[0].1,
        "Much too tight",
        "the edit stays open"
    );

    // The control: with the words it showed, the press settles it.
    let answer = notes::edit(&id, Some(&admin), &json!({ "words": "Too tight" }));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(ask(pressed), NONE, "exactly what it showed");
    let now = snapshot(270);
    right_on(&now, &[picture(0), picture(1), picture(2)]);
    assert!(open_notes(&now).is_empty(), "{now:#}");
    review_is(270, "approved");
}

pub(crate) fn a_looks_right_takes_no_picture_from_a_note_it_was_not_shown() {
    let job = Job::pull("owner/review", 271, "review/unseen-also").at(&commit("a271"), 1271);
    let run = proven_stills(&job, "also", 4);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let ask = |said: Value| {
        refused(&say(
            &run,
            "said",
            Some(&writer),
            &[],
            &json!({ "said": said, "id": "press" }),
        ))
    };
    note(&run, &admin, 0, &[1, 2]);
    let whole = open_notes(&snapshot(271));
    let none = json!([]);
    assert_eq!(
        ask(json!([right_showing(1, "also", &none)])),
        [0],
        "a note it was not shown"
    );
    assert_eq!(open_notes(&snapshot(271)), whole, "it lets go of nothing");

    // Shown, it lets go of the second. What the first press of an ask settles, the next no longer
    // shows: the note is settled by its own picture, and the third says it showed none.
    let shown = json!([{ "id": whole[0].0, "words": TOO_TIGHT }]);
    assert_eq!(
        ask(json!([right_showing(1, "also", &shown)])),
        NONE,
        "the note it was shown"
    );
    assert_eq!(
        open_notes(&snapshot(271))[0].2,
        [picture(0), picture(2)],
        "it let go of the second only"
    );
    let both = json!([
        right_showing(0, "also", &shown),
        right_showing(2, "also", &none)
    ]);
    assert_eq!(ask(both), NONE, "the first press settled it for the next");
    let now = snapshot(271);
    right_on(&now, &[picture(0), picture(1), picture(2)]);
    assert!(open_notes(&now).is_empty(), "{now:#}");
}

pub(crate) fn a_looks_right_settles_ones_own_note_on_its_way_but_never_others_words_in_it() {
    let job = Job::pull("owner/review", 272, "review/own-note").at(&commit("a272"), 1272);
    let run = proven_stills(&job, "own", 2);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let ask = |said: Value| {
        refused(&say(
            &run,
            "said",
            Some(&writer),
            &[],
            &json!({ "said": said, "id": "press" }),
        ))
    };
    // The page showed the writer's own note before the host had named it.
    let own = json!([{ "words": TOO_TIGHT }]);
    note(&run, &writer, 0, &[]);
    assert_eq!(
        ask(json!([right_showing(0, "own", &own)])),
        NONE,
        "the writer's own note"
    );
    assert_eq!(open_notes(&snapshot(272)), [], "the own note is settled");

    // Another person gave it other words meanwhile, or made one in the same words.
    note(&run, &writer, 0, &[]);
    let id = open_notes(&snapshot(272))[0].0.clone();
    let words = json!({ "words": "Much too tight" });
    let answer = notes::edit(&id, Some(&admin), &words);
    assert_eq!(answer.status, 200, "{}", answer.text());
    note(&run, &admin, 1, &[]);
    let pressed = json!([right_showing(0, "own", &own), right_showing(1, "own", &own)]);
    assert_eq!(ask(pressed), [0, 1], "another person's words in both");
    assert_eq!(open_notes(&snapshot(272)).len(), 2, "both stay open");
}

pub(crate) fn a_looks_right_and_notes_at_once_never_meet_on_a_picture() {
    let job = Job::pull("owner/review", 273, "review/yes-race").at(&commit("a273"), 1273);
    let run = proven_stills(&job, "yes race", 12);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let said: Vec<Value> = (0..12)
        .map(|k| right_showing(k, "yes race", &json!([])))
        .collect();
    let all = json!({ "said": said, "id": "press" });
    let status = std::thread::scope(|s| {
        let press = s.spawn(|| say(&run, "said", Some(&writer), &[], &all).status);
        for k in 0..6 {
            let (run, admin) = (&run, &admin);
            s.spawn(move || note(run, admin, k, &[]));
        }
        press.join().unwrap()
    });
    // Notes that kept coming in between ask the person to look again, and then nothing was said.
    assert!(status == 200 || status == 409, "{status}");
    let now = snapshot(273);
    assert_eq!(open_notes(&now).len(), 6, "{now:#}");
    // No looks right stands under a note either, which would come back once the note is resolved.
    let unnoted: Vec<String> = (6..12).map(picture).collect();
    let expected = if status == 200 { unnoted } else { Vec::new() };
    right_on(&now, &expected);
}
