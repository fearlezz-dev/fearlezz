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

pub fn a_burst_is_one_write_that_holds_after_a_reload() {
    let job = Job::pull("owner/review", 171, "review/burst").at(&commit("a171"), 1171);
    let run = proven_stills(&job, "burst", 60);
    let writer = sign_in("writer-code", "/");
    let seq = |s: &Value| s["seq"].as_u64().unwrap_or_default();
    assert_eq!(review_of(171)["state"], "waits");
    let before = snapshot(171);

    let said: Vec<Value> = (0..60).map(|k| right(k, "burst")).collect();
    let answer = say(&run, "said", Some(&writer), &[], &json!({ "said": said }));
    assert_eq!(refused(&answer), NONE);
    let after = snapshot(171);
    assert_eq!(rights(&after).len(), 60);
    assert_eq!(after["verdicts"][0]["by"], "writer", "{after:#}");
    // One event for what was said and one for the review it moved, not one per picture.
    assert_eq!(seq(&after) - seq(&before), 2);
    assert_eq!(review_of(171)["state"], "approved");

    let said: Vec<Value> = (0..60).map(back).collect();
    let answer = say(&run, "said", Some(&writer), &[], &json!({ "said": said }));
    assert_eq!(refused(&answer), NONE);
    assert_eq!(rights(&snapshot(171)).len(), 0);
    assert_eq!(review_of(171)["state"], "waits");
}

pub fn sayings_hold_in_order_and_settle_notes_as_each_alone() {
    let job = Job::pull("owner/review", 172, "review/order").at(&commit("a172"), 1172);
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
    assert_eq!(refused(&answer), NONE);
    let snapshot = snapshot(172);
    assert_eq!(rights(&snapshot), [picture(2), picture(4)]);
    // The note on the first is settled though its looks right was taken back; the one made on the
    // second only let go of the third.
    let notes = snapshot["notes"].as_array().cloned().unwrap_or_default();
    assert_eq!(notes.len(), 1, "{snapshot:#}");
    assert_eq!(notes[0]["picture"], picture(1));
    assert_eq!(notes[0]["also"], json!([picture(3)]));
}

pub fn a_saying_that_no_longer_fits_is_refused_by_itself() {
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
    assert_eq!(refused(&answer), [1, 2]);
    assert!(
        answer.text().contains("something else than you saw"),
        "{}",
        answer.text()
    );
    assert_eq!(rights(&snapshot(173)), [picture(0), picture(2)]);
}

pub fn everything_left_leaves_notes_and_others_words_alone() {
    let job = Job::pull("owner/review", 174, "review/rest").at(&commit("a174"), 1174);
    let run = proven_stills(&job, "rest", 5);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    note(&run, &writer, 0, &[1]);
    let one = json!({ "said": [right(2, "rest")] });
    assert_eq!(refused(&say(&run, "said", Some(&admin), &[], &one)), NONE);

    let said: Vec<Value> = (0..5).map(|k| right(k, "rest")).collect();
    let all = json!({ "said": said, "rest": true });
    let answer = say(&run, "said", Some(&writer), &[], &all);
    assert_eq!(refused(&answer), [0, 1, 2], "{}", answer.text());
    let now = snapshot(174);
    assert_eq!(rights(&now), [picture(2), picture(3), picture(4)]);
    assert_eq!(now["notes"].as_array().map(Vec::len), Some(1), "{now:#}");
    let theirs = now["verdicts"]
        .as_array()
        .and_then(|all| all.iter().find(|v| v["picture"] == picture(2)));
    assert_eq!(theirs.map(|v| v["by"].clone()), Some(json!("admin")));
    // What it said is not said again, and nothing left is no failure.
    let seq = now["seq"].clone();
    let answer = say(&run, "said", Some(&writer), &[], &all);
    assert_eq!(refused(&answer), [0, 1, 2, 3, 4]);
    assert_eq!(snapshot(174)["seq"], seq);
    assert_eq!(review_of(174)["state"], "needs_change");
}

pub fn everything_left_is_of_the_newest_head_only() {
    let first = Job::pull("owner/review", 175, "review/moved").at(&commit("a175"), 1175);
    let run = proven_stills(&first, "moved", 2);
    let writer = sign_in("writer-code", "/");
    let second = first.at(&commit("b175"), 2175);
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
    assert_eq!(rights(&snapshot(175)).len(), 0);

    // What was seen on the older push says nothing of the newer one, whose pictures show other.
    let answer = say(
        &newer,
        "said",
        Some(&writer),
        &[],
        &json!({ "said": said, "rest": true }),
    );
    assert_eq!(refused(&answer), [0, 1]);
    assert_eq!(review_of(175)["state"], "waits");
}

pub fn many_at_once_need_what_one_verdict_needs() {
    let job = Job::pull("owner/review", 176, "review/limits").at(&commit("a176"), 1176);
    let run = proven_stills(&job, "limits", 2);
    let writer = sign_in("writer-code", "/");
    let reader = sign_in("reader-code", "/");
    let auth = format!("Bearer {}", job.token());
    let all = json!({ "said": [right(0, "limits"), right(1, "limits")], "rest": true });
    let status = |cookie: Option<&str>, headers: &[(&str, &str)], body: &Value| {
        say(&run, "said", cookie, headers, body).status
    };
    assert_eq!(status(None, &[], &all), 401);
    assert_eq!(status(Some(&reader), &[], &all), 403);
    assert_eq!(
        status(Some(&writer), &[("Origin", "https://elsewhere.test")], &all),
        403
    );
    assert_eq!(
        status(Some(&writer), &[("Authorization", &auth)], &all),
        403
    );
    assert_eq!(status(Some(&writer), &[], &json!({ "said": [] })), 400);
    let many: Vec<Value> = std::iter::repeat_n(right(0, "limits"), 1001).collect();
    assert_eq!(status(Some(&writer), &[], &json!({ "said": many })), 400);
    // Everything left is looks right of what was seen, or that taken back, never both.
    let both = json!({ "said": [right(0, "limits"), back(1)], "rest": true });
    assert_eq!(status(Some(&writer), &[], &both), 400);
    let mut unseen = right(0, "limits");
    if let Some(saying) = unseen.as_object_mut() {
        saying.remove("key");
    }
    let unseen = json!({ "said": [unseen], "rest": true });
    assert_eq!(status(Some(&writer), &[], &unseen), 400);
    assert_eq!(rights(&snapshot(176)).len(), 0);
}

pub fn a_local_run_takes_no_verdicts_at_once() {
    let job = Job::local("owner/early", "early/at-once", &notes::cli_token("writer"));
    let run = proven_stills(&job, "local", 1);
    let writer = sign_in("writer-code", "/");
    let body = json!({ "said": [right(0, "local")] });
    let answer = say(&run, "said", Some(&writer), &[], &body);
    assert_eq!(answer.status, 409, "{}", answer.text());
}

pub fn taking_everything_back_leaves_what_another_person_said() {
    let first = Job::pull("owner/review", 177, "review/undo-all").at(&commit("a177"), 1177);
    let run = proven_stills(&first, "undo", 3);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let said: Vec<Value> = (0..3).map(|k| right(k, "undo")).collect();
    let all = json!({ "said": said, "rest": true });
    assert_eq!(refused(&say(&run, "said", Some(&writer), &[], &all)), NONE);
    let one = json!({ "said": [right(1, "undo")] });
    assert_eq!(refused(&say(&run, "said", Some(&admin), &[], &one)), NONE);

    // A newer push does not keep a person from taking back what they said.
    proven_stills(&first.at(&commit("b177"), 2177), "undo", 3);
    let undo = json!({ "said": [back(0), back(1), back(2)], "rest": true });
    let answer = say(&run, "said", Some(&writer), &[], &undo);
    assert_eq!(refused(&answer), [1], "{}", answer.text());
    assert!(answer.text().contains("admin said"), "{}", answer.text());
    let now = snapshot(177);
    assert_eq!(rights(&now), [picture(1)]);
    assert_eq!(now["verdicts"][0]["by"], "admin", "{now:#}");
}

pub fn everything_left_and_notes_at_once_never_settle_a_note() {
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
    assert_eq!(rights(&now), expected);
}

pub fn a_page_that_does_not_know_many_at_once_opens_again() {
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
        json!(false)
    );
    assert_eq!(browser.eval("window.newer.closed ?? null"), json!(null));
}

pub fn a_late_ask_never_undoes_what_was_said_after_it() {
    let job = Job::pull("owner/review", 180, "review/late").at(&commit("a180"), 1180);
    let run = proven_stills(&job, "late", 4);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let ask = |cookie: &str, body: &Value| refused(&say(&run, "said", Some(cookie), &[], body));

    // The page was left while its first ask was under way: an undo, a note and a looks right on
    // another picture reach the host before it.
    let undo = json!({ "said": [back(0)], "id": "second", "after": ["first"] });
    assert_eq!(ask(&writer, &undo), NONE);
    let noted = json!({
        "check": "screens", "picture": picture(1), "side": "after",
        "region": {"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2}, "words": "Too tight", "after": ["first"],
    });
    assert_eq!(say(&run, "notes", Some(&writer), &[], &noted).status, 201);
    let first: Vec<Value> = (0..3).map(|k| right(k, "late")).collect();
    let first = json!({ "said": first, "id": "first" });
    assert_eq!(ask(&writer, &first), [0, 1]);
    let now = snapshot(180);
    assert_eq!(rights(&now), [picture(2)]);
    assert_eq!(now["notes"].as_array().map(Vec::len), Some(1), "{now:#}");

    // In order it comes to the same, and what is said later still holds.
    let third = json!({ "said": [right(3, "late")], "id": "third" });
    assert_eq!(ask(&writer, &third), NONE);
    let undo = json!({ "said": [back(3)], "id": "fourth", "after": ["none", "third"] });
    assert_eq!(ask(&writer, &undo), NONE);
    assert_eq!(rights(&snapshot(180)), [picture(2)]);
    let again = json!({ "said": [right(3, "late")], "id": "fifth" });
    assert_eq!(ask(&writer, &again), NONE);

    // Everything that was left, arriving after its Undo, comes to nothing too; an id is only of
    // the person who gave it.
    let undo = json!({ "said": [back(0)], "rest": true, "after": ["sixth"] });
    assert_eq!(ask(&writer, &undo), NONE);
    let rest = json!({ "said": [right(0, "late")], "rest": true, "id": "sixth" });
    assert_eq!(ask(&writer, &rest), [0]);
    assert_eq!(ask(&admin, &rest), NONE);
    let long = json!({ "said": [back(0)], "id": "x".repeat(65) });
    assert_eq!(say(&run, "said", Some(&writer), &[], &long).status, 400);
    let many = json!({ "said": [back(0)], "after": vec!["x"; 21] });
    assert_eq!(say(&run, "said", Some(&writer), &[], &many).status, 400);
}

pub fn taking_everything_back_leaves_words_on_other_content() {
    let first = Job::pull("owner/review", 181, "review/undo-older").at(&commit("a181"), 1181);
    let run = proven_stills(&first, "older", 2);
    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let theirs = json!({ "said": [right(0, "older"), right(1, "older")] });
    assert_eq!(
        refused(&say(&run, "said", Some(&admin), &[], &theirs)),
        NONE
    );

    // The next push shows something else, which the writer says all looks right, and takes back.
    let run = proven_stills(&first.at(&commit("b181"), 2181), "newer", 2);
    let said = json!({ "said": [right(0, "newer"), right(1, "newer")], "rest": true });
    assert_eq!(refused(&say(&run, "said", Some(&writer), &[], &said)), NONE);
    assert_eq!(rights(&snapshot(181)).len(), 4);
    let undo = json!({ "said": [back(0), back(1)], "rest": true });
    assert_eq!(refused(&say(&run, "said", Some(&writer), &[], &undo)), NONE);
    let now = snapshot(181);
    assert_eq!(rights(&now), [picture(0), picture(1)]);
    let by: Vec<&Value> = now["verdicts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| &v["by"])
        .collect();
    assert_eq!(by, ["admin", "admin"], "{now:#}");
}
