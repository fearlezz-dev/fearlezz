//! Recent: a person's efforts of the last 7 or 30 days as lines with stations, read from their
//! space and from the works their sessions are on that they may read. Its person, `recaller`,
//! is its own, so the lines it reads are only its test's.

use super::notes::cli_token;
use super::space::{MINUTE, asked, now_ms, sent, signal};
use super::waits::say;
use super::*;

/// Recent of the person whose browser session `cookie` holds, over `days`.
fn recent(cookie: &str, days: &str) -> Answer {
    get(
        &format!("/api/track/v1/recent?days={days}"),
        &[("Cookie", cookie)],
    )
}

/// The kinds of `line`'s stations, oldest first.
fn kinds(line: &Value) -> Vec<String> {
    line["stations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["kind"].as_str().unwrap().to_owned())
        .collect()
}

pub(crate) fn recent_draws_the_persons_efforts_with_the_stations_of_their_works() {
    let job = Job::pull("owner/space-mine", 62, "space/recent-work");
    let (look, files) = one_still(b"recent work before", b"recent work after");
    proven(&job, &look, &files, &json!({}));
    Job::push("owner/space-theirs", "space/recent-hidden").open(&["tests"]);

    let at = now_ms() - MINUTE;
    let place = |repository: &str, branch: &str| json!({"kind": "started", "place": {"repository": repository, "branch": branch, "folder": "space"}});
    let token = cli_token("recaller");
    sent(
        &token,
        &[
            signal(
                "recent-mine",
                1,
                at,
                place("owner/space-mine", "space/recent-work"),
            ),
            signal(
                "recent-mine",
                2,
                at + 1,
                json!({"kind": "attached", "effort": {"title": "Recent with a work"}}),
            ),
            signal(
                "recent-theirs",
                1,
                at,
                place("owner/space-theirs", "space/recent-hidden"),
            ),
            signal(
                "recent-theirs",
                2,
                at + 1,
                json!({"kind": "attached", "effort": {"title": "Recent with a work"}}),
            ),
            signal("recent-asks", 1, at, kind_prompted()),
            signal("recent-asks", 2, at + 2, asked("permission")),
        ],
    );
    let cookie = sign_in("recaller-code", "/");
    let tree = get("/api/track/v1/efforts", &[("Cookie", &cookie)]).json();
    let top = tree["efforts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["effort"]["title"] == "Recent with a work")
        .expect("the agent's effort")["effort"]["id"]
        .clone();
    let part = say(
        &cookie,
        "/api/track/v1/efforts",
        &json!({"title": "Recent part", "parent": top}),
    );
    assert_eq!(part.status, 200, "{}", part.text());
    let part = part.json()["id"].clone();
    let attached = say(
        &cookie,
        "/api/track/v1/attachments",
        &json!({"session": {"agent": "claude_code", "id": "recent-asks"}, "effort": part}),
    );
    assert_eq!(attached.status, 200, "{}", attached.text());

    let answer = recent(&cookie, "7");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.header("cache-control"),
        Some("no-store"),
        "Recent is never cached"
    );
    let read = answer.json();
    assert_eq!(read["days"], 7, "{read:#}");
    let lines = read["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1, "one effort at the top: {read:#}");
    let line = &lines[0];
    assert_eq!(line["effort"], top, "{line:#}");
    assert_eq!(line["title"], "Recent with a work", "{line:#}");
    assert_eq!(
        kinds(line),
        ["started", "pull_opened", "proved", "working"],
        "the work the person may read gives its stations, the other none, and its sessions are \
         at work now: {line:#}"
    );
    assert_eq!(line["stations"][1]["words"], "pull 62", "{line:#}");
    let parts = line["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 1, "{line:#}");
    assert_eq!(parts[0]["effort"], part, "{line:#}");
    assert_eq!(kinds(&parts[0]), ["started", "needs_you"], "{:#}", parts[0]);
    assert_eq!(parts[0]["stations"][1]["open"], true, "it still waits");

    let month = recent(&cookie, "30");
    assert_eq!(month.status, 200, "{}", month.text());
    assert_eq!(month.json()["days"], 30, "{}", month.text());
    let odd = recent(&cookie, "12");
    assert_eq!(odd.status, 400, "{}", odd.text());
    let nobody = get("/api/track/v1/recent?days=7", &[]);
    assert_eq!(nobody.status, 401, "{}", nobody.text());

    // Another person's Recent has none of it.
    let other = recent(&sign_in("tracker-code", "/"), "30").json();
    assert!(
        other["lines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["title"] != "Recent with a work"),
        "{other:#}"
    );
}

fn kind_prompted() -> Value {
    json!({"kind": "prompted"})
}

pub(crate) fn the_recent_page_asks_to_sign_in_first() {
    let answer = navigate("/recent", &[]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    assert_eq!(
        answer.header("location"),
        Some("/login?next=%2Frecent"),
        "Recent leads to sign in first, and back"
    );
    let cookie = sign_in("recaller-code", "/");
    let page = navigate("/recent?days=30", &[("Cookie", &cookie)]);
    assert_eq!(page.status, 200, "{}", page.text());
}
