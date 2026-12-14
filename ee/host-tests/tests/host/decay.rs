//! History decay: the space keeps less of a fact the longer ago it closed, run by the one alarm
//! that also tells open boards of sessions going quiet. Time passes by the space's test clock.
//! Each test has a person of its own (`decayer`, `quieter`), so its clock and what its space
//! keeps are only its test's.

use std::net::TcpStream;

use super::notes::cli_token;
use super::space::{MINUTE, kind, now_ms, sent, signal};
use super::waits::say;
use super::*;

const DAY: i64 = 24 * 60 * MINUTE;

/// Sets the space's clock `ahead` milliseconds of the real one.
fn ahead(cookie: &str, ahead: i64) {
    let answer = say(cookie, "/__test/space/clock", &json!({ "ahead": ahead }));
    assert_eq!(answer.status, 204, "{}", answer.text());
}

/// Runs the space's alarm now, as if it were due: what the space then keeps, as counts.
fn alarm(cookie: &str) -> Value {
    let answer = say(cookie, "/__test/space/alarm", &json!({}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// How long until the space's alarm runs, in milliseconds; none when none is set.
fn armed(cookie: &str) -> Option<i64> {
    let answer = get("/__test/space/alarm", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()["in"].as_i64()
}

/// What effort `id`'s page reports its sessions said.
fn reports(cookie: &str, id: &Value) -> Vec<String> {
    let answer = get(
        &format!("/api/track/v1/efforts/{id}"),
        &[("Cookie", cookie)],
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["what"] == "reported")
        .map(|e| e["report"]["words"].as_str().unwrap().to_owned())
        .collect()
}

pub(crate) fn a_done_efforts_sessions_decay_from_its_close_by_the_one_alarm() {
    let at = now_ms() - MINUTE;
    let token = cli_token("decayer");
    sent(
        &token,
        &[
            signal("decay-one", 1, at, kind("started")),
            signal(
                "decay-one",
                2,
                at + 1,
                json!({"kind": "attached", "effort": {"title": "Decay effort"}}),
            ),
            signal(
                "decay-one",
                3,
                at + 2,
                json!({"kind": "reported", "words": "tests pass"}),
            ),
            signal("decay-one", 4, at + 3, kind("ended")),
        ],
    );
    let cookie = sign_in("decayer-code", "/");
    let tree = get("/api/track/v1/efforts", &[("Cookie", &cookie)]).json();
    let id = tree["efforts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["effort"]["title"] == "Decay effort")
        .expect("the agent's effort")["effort"]["id"]
        .clone();
    let done = say(
        &cookie,
        &format!("/api/track/v1/efforts/{id}/done"),
        &json!({"done": true}),
    );
    assert_eq!(done.status, 200, "{}", done.text());

    let due = armed(&cookie).expect("the decay is armed with no board open");
    assert!(
        due > DAY - 10 * MINUTE && due <= DAY,
        "the decay runs a day after the space first armed it: {due}"
    );
    let kept = alarm(&cookie);
    assert_eq!(
        kept,
        json!({"signals": 4, "log": 0, "archive": 0}),
        "a fresh space keeps every signal"
    );

    ahead(&cookie, 40 * DAY);
    let kept = alarm(&cookie);
    assert_eq!(
        kept,
        json!({"signals": 0, "log": 1, "archive": 0}),
        "past Recent the session rolls into its summary"
    );
    assert_eq!(
        reports(&cookie, &id),
        ["tests pass"],
        "the log keeps what it reported"
    );
    let recent = get("/api/track/v1/recent?days=30", &[("Cookie", &cookie)]).json();
    assert_eq!(
        recent["lines"],
        json!([]),
        "Recent no longer draws it: {recent:#}"
    );

    ahead(&cookie, 400 * DAY);
    let kept = alarm(&cookie);
    assert_eq!(
        kept,
        json!({"signals": 0, "log": 0, "archive": 1}),
        "past a year the summary is archived"
    );
    assert_eq!(
        reports(&cookie, &id),
        Vec::<String>::new(),
        "the archive keeps no words"
    );

    ahead(&cookie, 4 * 365 * DAY);
    let kept = alarm(&cookie);
    assert_eq!(
        kept,
        json!({"signals": 0, "log": 0, "archive": 0}),
        "past three years only its core is kept"
    );
    let effort = get(
        &format!("/api/track/v1/efforts/{id}"),
        &[("Cookie", &cookie)],
    );
    assert_eq!(effort.status, 200, "{}", effort.text());
    assert_eq!(
        effort.json()["row"]["effort"]["title"],
        "Decay effort",
        "the effort itself stays for good"
    );
    ahead(&cookie, 0);
}

pub(crate) fn an_open_board_arms_the_alarm_for_the_first_quiet_session_before_the_decay() {
    use tungstenite::client::IntoClientRequest as _;
    let token = cli_token("quieter");
    let cookie = sign_in("quieter-code", "/");
    let url = world().worker.url.replace("http://", "ws://") + "/live/board";
    let mut request = url.into_client_request().unwrap();
    let headers = request.headers_mut();
    headers.insert("Cookie", cookie.parse().unwrap());
    headers.insert("Origin", world().worker.url.parse().unwrap());
    let stream = TcpStream::connect(world().worker.url.trim_start_matches("http://")).unwrap();
    let (mut board, _) = tungstenite::client(request, stream).expect("the board's socket opens");
    sent(
        &token,
        &[signal("decay-working", 1, now_ms(), kind("working"))],
    );
    let due = armed(&cookie).expect("an alarm is armed");
    assert!(
        due <= fearlezz_track::QUIET_MS,
        "the session going quiet comes before the day's decay: {due}"
    );
    board.close(None).unwrap();
}
