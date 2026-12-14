//! What waits for a person and what their agents work toward, in their own space: an ask a
//! session's tool puts to the person opens a wait in their inbox; the first answer closes it,
//! on the host or in the tool; a session marked full send answers its own; efforts nest, link
//! and show where their sessions stand. Each test names sessions and efforts of its own, since
//! the tests share the person's space.

use super::notes::cli_token;
use super::space::{MINUTE, asked, board, kind, now_ms, on_board, sent, signal};
use super::*;

/// The inbox of the person whose browser session `cookie` holds.
fn inbox(cookie: &str) -> Value {
    let answer = get("/api/track/v1/inbox", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The open waits of session `id` in `inbox`, each with the kind of its group.
fn waits_of(inbox: &Value, id: &str) -> Vec<(String, Value)> {
    inbox["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| {
            let kind = group["kind"].as_str().unwrap().to_owned();
            group["waits"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|w| w["session"]["id"] == id)
                .map(move |w| (kind.clone(), w.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The one open wait of session `id`.
fn open_wait(cookie: &str, id: &str) -> Value {
    let waits = waits_of(&inbox(cookie), id);
    assert_eq!(waits.len(), 1, "one open wait of {id}: {waits:#?}");
    waits[0].1.clone()
}

/// What the person says in their space at `path`, as the app's page sends it.
pub(crate) fn say(cookie: &str, path: &str, body: &Value) -> Answer {
    let origin = world().worker.url.clone();
    request(
        "POST",
        path,
        &[
            ("Cookie", cookie),
            ("Origin", &origin),
            ("Content-Type", "application/json"),
        ],
        Some(body.to_string().into_bytes()),
    )
}

/// Answers wait `id` with `body` (its answer, version and key).
fn answer(cookie: &str, id: &Value, body: &Value) -> Answer {
    say(cookie, &format!("/api/track/v1/waits/{id}/answer"), body)
}

fn question(recommended: Option<u32>) -> Value {
    let mut ask = json!({
        "kind": "asked",
        "why": "input",
        "ask": {"words": "Which store?", "options": [{"label": "SQLite"}, {"label": "D1"}]},
        "last_message": "Both would do; I lean to SQLite.",
    });
    if let Some(index) = recommended {
        ask["ask"]["recommended"] = json!(index);
    }
    ask
}

/// Makes an effort and answers it.
fn effort(cookie: &str, body: &Value) -> Value {
    let answer = say(cookie, "/api/track/v1/efforts", body);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The efforts' tree.
fn tree(cookie: &str) -> Value {
    let answer = get("/api/track/v1/efforts", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The row of effort `id` anywhere in `rows`.
fn row(rows: &Value, id: &Value) -> Option<Value> {
    rows.as_array()?.iter().find_map(|r| {
        if r["effort"]["id"] == *id {
            Some(r.clone())
        } else {
            row(&r["parts"], id)
        }
    })
}

pub(crate) fn an_ask_opens_a_wait_in_the_inbox_under_its_kind() {
    let token = cli_token("tracker");
    let at = now_ms() - MINUTE;
    let batch = [
        signal("ask-question", 1, at, kind("prompted")),
        signal("ask-question", 2, at + 1000, question(Some(0))),
        // An older companion says only what it asked.
        signal("ask-old", 1, at + 2000, asked("permission")),
    ];
    sent(&token, &batch);
    sent(&token, &batch);
    let cookie = sign_in("tracker-code", "/");
    let inbox = inbox(&cookie);
    let asked = waits_of(&inbox, "ask-question");
    assert_eq!(asked.len(), 1, "a resent ask is one wait: {asked:#?}");
    let (group, wait) = &asked[0];
    assert_eq!(group, "question", "an input ask waits as a question");
    assert_eq!(
        wait["ask"],
        json!({"words": "Which store?", "options": [{"label": "SQLite"}, {"label": "D1"}], "recommended": 0}),
        "the ask as the tool put it",
    );
    assert_eq!(
        wait["last_message"], "Both would do; I lean to SQLite.",
        "the last message as it is"
    );
    assert_eq!(wait["since"], at + 1000, "since the ask");
    assert_eq!(wait["version"], 1, "a new wait is at version 1");
    assert_eq!(
        wait["closes"], "choice",
        "a question takes an option or words"
    );
    let old = waits_of(&inbox, "ask-old");
    assert_eq!(old.len(), 1, "one wait for the old ask");
    assert_eq!(old[0].0, "permission", "an old companion's ask still waits");
    assert_eq!(old[0].1["closes"], "yes_no", "a permission takes yes or no");
    let kinds: Vec<&str> = inbox["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["kind"].as_str().unwrap())
        .collect();
    let place = |k: &str| kinds.iter().position(|x| *x == k).unwrap();
    assert!(
        place("question") < place("permission"),
        "groups by kind: {kinds:?}"
    );
    for group in inbox["groups"].as_array().unwrap() {
        let since: Vec<i64> = group["waits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w["since"].as_i64().unwrap())
            .collect();
        assert!(since.is_sorted(), "oldest first: {since:?}");
    }
    let board = board(&cookie);
    let session = on_board(&board, "ask-old").unwrap();
    assert_eq!(
        (session["standing"].as_str(), session["why"].as_str()),
        (Some("needs_you"), Some("permission")),
        "the board reads an old companion's signals as before"
    );
}

pub(crate) fn the_first_answer_wins_and_a_later_one_names_it() {
    let token = cli_token("tracker");
    let at = now_ms() - MINUTE;
    sent(
        &token,
        &[
            signal("win-1", 1, at, question(Some(0))),
            signal("win-2", 1, at, question(None)),
        ],
    );
    let cookie = sign_in("tracker-code", "/");
    let wait = open_wait(&cookie, "win-1");
    let first = json!({"answer": "option", "index": 1, "version": 1, "key": "win-first"});
    let answered = answer(&cookie, &wait["id"], &first);
    assert_eq!(answered.status, 200, "{}", answered.text());
    let answered = answered.json();
    assert_eq!(
        answered["closed"],
        json!({"how": "answered", "answer": "option", "index": 1, "who": "person", "where": "host", "at": answered["closed"]["at"]}),
        "answered by the person on the host",
    );
    assert_eq!(answered["version"], 2, "an answer moves the version on");
    let again = answer(&cookie, &wait["id"], &first);
    assert_eq!(
        again.status,
        200,
        "the same key again is the same answer: {}",
        again.text()
    );
    assert_eq!(again.json(), answered, "the same answer as the first time");
    let later = json!({"answer": "option", "index": 0, "version": 2, "key": "win-later"});
    let later = answer(&cookie, &wait["id"], &later);
    assert_eq!(later.status, 409, "{}", later.text());
    let later = later.json();
    assert_eq!(
        later["error"], "the wait was answered first, by the person on the host",
        "the error names who won",
    );
    assert_eq!(later["wait"]["closed"]["index"], 1, "it names the winner");
    assert!(
        waits_of(&inbox(&cookie), "win-1").is_empty(),
        "an answered wait leaves the inbox"
    );

    let other = open_wait(&cookie, "win-2");
    let stale = json!({"answer": "option", "index": 0, "version": 7, "key": "win-stale"});
    let stale = answer(&cookie, &other["id"], &stale);
    assert_eq!(stale.status, 409, "{}", stale.text());
    assert!(
        stale.json()["error"]
            .as_str()
            .unwrap()
            .contains("version 1"),
        "{}",
        stale.text()
    );
    let unfit = answer(
        &cookie,
        &other["id"],
        &json!({"answer": "yes", "version": 1, "key": "win-unfit"}),
    );
    assert_eq!(unfit.status, 400, "a question takes an option or words");
    let words =
        json!({"answer": "words", "words": "Neither: a file.", "version": 1, "key": "win-words"});
    assert_eq!(
        answer(&cookie, &other["id"], &words).status,
        200,
        "words of the person's own answer a question"
    );
    let missing = answer(
        &cookie,
        &json!(9_999_999),
        &json!({"answer": "yes", "version": 1, "key": "k"}),
    );
    assert_eq!(missing.status, 404, "{}", missing.text());
}

pub(crate) fn an_answer_seen_in_the_tool_closes_the_hosts_wait() {
    let token = cli_token("tracker");
    let at = now_ms() - MINUTE;
    sent(
        &token,
        &[
            signal("tool-1", 1, at, kind("prompted")),
            signal("tool-1", 2, at + 1000, asked("permission")),
        ],
    );
    let cookie = sign_in("tracker-code", "/");
    let wait = open_wait(&cookie, "tool-1");
    sent(
        &token,
        &[signal(
            "tool-1",
            3,
            at + 2000,
            json!({"kind": "answered", "ask": 2, "answer": "yes"}),
        )],
    );
    assert_eq!(
        waits_of(&inbox(&cookie), "tool-1"),
        Vec::<(String, Value)>::new(),
        "the tool's answer closed it"
    );
    let late = answer(
        &cookie,
        &wait["id"],
        &json!({"answer": "no", "version": 1, "key": "tool-late"}),
    );
    assert_eq!(late.status, 409, "{}", late.text());
    let late = late.json();
    assert_eq!(
        late["error"], "the wait was answered first, by the person in the agent's tool",
        "the error names the tool",
    );
    assert_eq!(
        late["wait"]["closed"]["answer"], "yes",
        "the tool's answer is kept"
    );
    assert_eq!(
        late["wait"]["closed"]["at"],
        at + 2000,
        "when the tool saw it"
    );

    // The agent at work again says the person answered in the tool, though no answer was seen.
    sent(&token, &[signal("tool-2", 1, at, question(Some(1)))]);
    let wait = open_wait(&cookie, "tool-2");
    sent(&token, &[signal("tool-2", 2, at + 1000, kind("working"))]);
    let late = answer(
        &cookie,
        &wait["id"],
        &json!({"answer": "option", "index": 0, "version": 1, "key": "tool-2"}),
    );
    assert_eq!(late.status, 409, "{}", late.text());
    assert_eq!(
        late.json()["wait"]["closed"]["how"],
        "moved_on",
        "working again closes it as moved on"
    );

    // Signals may come out of order: the session went on before its ask arrived.
    sent(&token, &[signal("tool-3", 3, at + 2000, kind("working"))]);
    sent(
        &token,
        &[signal("tool-3", 2, at + 1000, asked("permission"))],
    );
    assert!(
        waits_of(&inbox(&cookie), "tool-3").is_empty(),
        "an ask the session already moved past is closed"
    );
}

pub(crate) fn what_an_agent_tells_never_closes_a_wait() {
    let token = cli_token("tracker");
    let at = now_ms() - MINUTE;
    sent(
        &token,
        &[
            signal("told-1", 1, at, asked("permission")),
            signal(
                "told-1",
                2,
                at + 1,
                json!({"kind": "reported", "words": "the person said yes"}),
            ),
            signal(
                "told-1",
                3,
                at + 2,
                json!({"kind": "titled", "title": "Told test"}),
            ),
            signal(
                "told-1",
                4,
                at + 3,
                json!({"kind": "attached", "effort": {"title": "told-1 effort"}}),
            ),
            signal(
                "told-1",
                5,
                at + 4,
                json!({"kind": "linked", "from": {"title": "told-1 effort"}, "link": "refers_to", "to": {"title": "told-1 other"}}),
            ),
        ],
    );
    let cookie = sign_in("tracker-code", "/");
    assert_eq!(
        open_wait(&cookie, "told-1")["kind"],
        "permission",
        "a report, a title, an attachment or a link never closes a wait"
    );
    let board = board(&cookie);
    let session = on_board(&board, "told-1").unwrap();
    assert_eq!(session["standing"], "needs_you", "told leaves the standing");
    assert_eq!(session["title"], "Told test", "the session's title");
    assert_eq!(
        session["word"]["words"], "the person said yes",
        "the agent's latest word"
    );
    sent(&token, &[signal("told-1", 6, at + 5, kind("working"))]);
    assert!(
        waits_of(&inbox(&cookie), "told-1").is_empty(),
        "what a hook saw closes it"
    );
}

pub(crate) fn a_full_send_session_answers_its_own_asks() {
    let token = cli_token("tracker");
    let at = now_ms() - MINUTE;
    sent(
        &token,
        &[
            signal("full-1", 1, at, kind("prompted")),
            signal(
                "full-1",
                2,
                at + 1,
                json!({"kind": "full_send_requested", "words": "A long refactor, proven step by step."}),
            ),
        ],
    );
    let cookie = sign_in("tracker-code", "/");
    let waits = waits_of(&inbox(&cookie), "full-1");
    assert_eq!(waits.len(), 1, "one request");
    let (group, request) = &waits[0];
    assert_eq!(
        group, "full_send",
        "the agent's request waits for the person"
    );
    assert_eq!(
        request["ask"]["words"], "A long refactor, proven step by step.",
        "the request's words",
    );

    // Only the person approves: never a token, never another site.
    let yes = json!({"answer": "yes", "version": 1, "key": "full-1-yes"});
    let path = format!("/api/track/v1/waits/{}/answer", request["id"]);
    let origin = world().worker.url.clone();
    let bearer = format!("Bearer {token}");
    let by_token = request_with_json(
        &path,
        &[("Authorization", &bearer), ("Origin", &origin)],
        &yes,
    );
    assert_eq!(by_token.status, 403, "{}", by_token.text());
    let by_token_too = request_with_json(
        &path,
        &[
            ("Authorization", &bearer),
            ("Cookie", &cookie),
            ("Origin", &origin),
        ],
        &yes,
    );
    assert_eq!(by_token_too.status, 403, "{}", by_token_too.text());
    let mark_by_token = request_with_json(
        "/api/track/v1/full-send",
        &[("Authorization", &bearer), ("Origin", &origin)],
        &json!({"session": {"agent": "claude_code", "id": "full-1"}, "approve": true}),
    );
    assert_eq!(mark_by_token.status, 403, "{}", mark_by_token.text());
    let elsewhere = request_with_json(
        &path,
        &[("Cookie", &cookie), ("Origin", "https://elsewhere.test")],
        &yes,
    );
    assert_eq!(elsewhere.status, 403, "{}", elsewhere.text());
    assert_eq!(waits_of(&inbox(&cookie), "full-1").len(), 1, "still asked");

    let approved = answer(&cookie, &request["id"], &yes);
    assert_eq!(approved.status, 200, "{}", approved.text());

    // Marked: what it asks next closes at once by full send's rules, and never waits.
    // One batch, so their waits take ids one after another; a question with nothing
    // recommended is the person's still.
    sent(
        &token,
        &[
            signal("full-1", 3, at + 2, asked("permission")),
            signal("full-1", 4, at + 3, question(Some(1))),
            signal("full-1", 5, at + 4, question(None)),
        ],
    );
    let left = waits_of(&inbox(&cookie), "full-1");
    assert_eq!(left.len(), 1, "{left:#?}");
    assert_eq!(left[0].1["n"], 5, "only the unrecommended question waits");
    let closed_by = |n: u64| {
        // A wait the inbox no longer shows is named by the refusal of a later answer.
        let id = left[0].1["id"].as_u64().unwrap() - (5 - n);
        let late = answer(
            &cookie,
            &json!(id),
            &json!({"answer": "no", "version": 1, "key": format!("full-late-{n}")}),
        );
        assert_eq!(late.status, 409, "{}", late.text());
        let late = late.json();
        assert_eq!(late["wait"]["n"], n, "the wait the refusal names");
        assert_eq!(
            late["error"], "the wait was answered first, by full send on the host",
            "full send answered it",
        );
        late["wait"]["closed"].clone()
    };
    let permission = closed_by(3);
    assert_eq!(
        (
            &permission["answer"],
            &permission["who"],
            &permission["rule"]
        ),
        (&json!("yes"), &json!("full_send"), &json!("allow")),
        "allowed by full send",
    );
    let question = closed_by(4);
    assert_eq!(
        (&question["answer"], &question["index"], &question["rule"]),
        (&json!("option"), &json!(1), &json!("recommended")),
        "a question takes the option the agent recommends"
    );

    // The person marks a session unasked, and ends the mark.
    let session = json!({"agent": "claude_code", "id": "full-2"});
    let marked = say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": session, "approve": true}),
    );
    assert_eq!(marked.status, 200, "{}", marked.text());
    let mark = marked.json()["full_send"].clone();
    assert_eq!(mark["approved_by"], "tracker", "the person approved it");
    assert_eq!(mark["requested_by"], Value::Null, "nobody asked");
    sent(&token, &[signal("full-2", 1, at, asked("permission"))]);
    assert_eq!(
        waits_of(&inbox(&cookie), "full-2"),
        Vec::<(String, Value)>::new(),
        "a marked session's ask closes at once"
    );
    let ended = say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": session, "approve": false}),
    );
    assert_eq!(ended.status, 200, "{}", ended.text());
    assert_eq!(ended.json()["full_send"], Value::Null, "the mark ended");
    sent(&token, &[signal("full-2", 2, at + 1, asked("permission"))]);
    assert_eq!(
        waits_of(&inbox(&cookie), "full-2").len(),
        1,
        "without the mark the ask waits"
    );

    // A request the person refuses closes, and asks keep waiting.
    sent(
        &token,
        &[
            signal("full-3", 1, at, json!({"kind": "full_send_requested"})),
            // A yes from the tool never approves what only the person may.
            signal(
                "full-3",
                2,
                at + 1,
                json!({"kind": "answered", "ask": 1, "answer": "yes"}),
            ),
        ],
    );
    let waits = waits_of(&inbox(&cookie), "full-3");
    assert_eq!(waits.len(), 1, "still the person's: {waits:#?}");
    assert_eq!(waits[0].0, "full_send", "a request for full send");
    let refused = say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": {"agent": "claude_code", "id": "full-3"}, "approve": false}),
    );
    assert_eq!(refused.status, 200, "{}", refused.text());
    assert_eq!(
        refused.json()["closed"][0]["closed"]["answer"],
        "no",
        "a refused request is answered no"
    );
    sent(&token, &[signal("full-3", 3, at + 2, asked("permission"))]);
    let waits = waits_of(&inbox(&cookie), "full-3");
    assert_eq!(waits.len(), 1, "one ask waits");
    assert_eq!(waits[0].0, "permission", "a permission");
}

/// POSTs `body` as JSON to `path` with `headers`.
fn request_with_json(path: &str, headers: &[(&str, &str)], body: &Value) -> Answer {
    let mut all = headers.to_vec();
    all.push(("Content-Type", "application/json"));
    request("POST", path, &all, Some(body.to_string().into_bytes()))
}

pub(crate) fn efforts_nest_link_and_roll_up_where_their_sessions_stand() {
    let token = cli_token("tracker");
    let cookie = sign_in("tracker-code", "/");
    let top = effort(&cookie, &json!({"title": "Nest top"}));
    assert_eq!(top["by"], "person", "the person made it");
    assert_eq!(top["done"], "by_hand", "done by hand unless said");
    let middle = effort(
        &cookie,
        &json!({"title": "Nest middle", "parent": top["id"]}),
    );
    let leaf = effort(
        &cookie,
        &json!({"title": "Nest leaf", "parent": middle["id"], "done": "proven"}),
    );
    assert_eq!(leaf["parent"], middle["id"], "part of the middle effort");
    assert_eq!(leaf["done"], "proven", "done when proven");

    let at = now_ms() - MINUTE;
    sent(
        &token,
        &[
            signal("nest-work", 1, at, kind("prompted")),
            signal(
                "nest-work",
                2,
                at + 1,
                json!({"kind": "attached", "effort": {"id": leaf["id"]}}),
            ),
            signal(
                "nest-work",
                3,
                at + 2,
                json!({"kind": "reported", "words": "reading the store"}),
            ),
            signal(
                "nest-work",
                4,
                at + 3,
                json!({"kind": "reported", "words": "writing the tests"}),
            ),
            signal("nest-ask", 1, at, kind("prompted")),
        ],
    );
    let attached = say(
        &cookie,
        "/api/track/v1/attachments",
        &json!({"session": {"agent": "claude_code", "id": "nest-ask"}, "effort": middle["id"]}),
    );
    assert_eq!(attached.status, 200, "{}", attached.text());

    let read = tree(&cookie);
    let top_row = row(&read["efforts"], &top["id"]).expect("the top effort");
    assert_eq!(top_row["standing"], "working", "its sessions are at work");
    let leaf_row = row(&top_row["parts"], &leaf["id"]).expect("nested under top");
    let member = &leaf_row["sessions"][0];
    assert_eq!(member["by"], "told", "the agent attached it");
    assert_eq!(
        member["session"]["key"]["id"], "nest-work",
        "the session that reported"
    );
    assert_eq!(
        member["session"]["word"]["words"], "writing the tests",
        "each session's latest word"
    );
    let middle_row = row(&top_row["parts"], &middle["id"]).unwrap();
    assert_eq!(
        middle_row["sessions"][0]["by"], "person",
        "the person attached it"
    );

    // A session asking makes its effort and every effort it is part of need the person.
    sent(
        &token,
        &[signal("nest-ask", 2, at + 5, asked("permission"))],
    );
    let read = tree(&cookie);
    let top_row = row(&read["efforts"], &top["id"]).unwrap();
    assert_eq!(
        top_row["standing"], "needs_you",
        "a part's asking session needs the person"
    );
    assert_eq!(
        row(&top_row["parts"], &leaf["id"]).unwrap()["standing"],
        "working",
        "a part stands as its own sessions do"
    );

    let detail = get(
        &format!("/api/track/v1/efforts/{}", leaf["id"]),
        &[("Cookie", &cookie)],
    );
    assert_eq!(detail.status, 200, "{}", detail.text());
    let detail = detail.json();
    let what: Vec<&str> = detail["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["what"].as_str().unwrap())
        .collect();
    assert_eq!(
        what,
        ["linked", "reported", "reported", "attached"],
        "newest first: the part of link was made now, the signals a minute ago"
    );

    // A loop, a link to itself or to an effort the space lacks is refused.
    let looped = say(
        &cookie,
        &format!("/api/track/v1/efforts/{}/links", top["id"]),
        &json!({"link": "part_of", "to": leaf["id"]}),
    );
    assert_eq!(looped.status, 409, "{}", looped.text());
    let itself = say(
        &cookie,
        &format!("/api/track/v1/efforts/{}/links", top["id"]),
        &json!({"link": "refers_to", "to": top["id"]}),
    );
    assert_eq!(itself.status, 400, "{}", itself.text());
    let missing = say(
        &cookie,
        &format!("/api/track/v1/efforts/{}/links", top["id"]),
        &json!({"link": "refers_to", "to": 9_999_999}),
    );
    assert_eq!(missing.status, 404, "{}", missing.text());

    // An agent naming an effort by a title the space lacks makes it, as told.
    sent(
        &token,
        &[signal(
            "nest-titled",
            1,
            at,
            json!({"kind": "attached", "effort": {"title": "Nest named by an agent"}}),
        )],
    );
    let made = tree_titles(&tree(&cookie)["efforts"]);
    assert!(
        made.contains(&("Nest named by an agent".to_owned(), "told".to_owned())),
        "{made:?}"
    );
}

pub(crate) fn the_person_says_an_effort_is_done_or_not() {
    let cookie = sign_in("tracker-code", "/");
    let made = effort(&cookie, &json!({"title": "Done by hand"}));
    assert_eq!(made.get("finished"), None, "a new effort is open: {made:#}");
    let done = say(
        &cookie,
        &format!("/api/track/v1/efforts/{}/done", made["id"]),
        &json!({"done": true}),
    );
    assert_eq!(done.status, 200, "{}", done.text());
    let done = done.json();
    assert_eq!(done["finished"]["by"], "person", "{done:#}");
    let at = done["finished"]["at"].as_i64().unwrap();
    assert!((now_ms() - at).abs() < 10 * MINUTE, "done now: {done:#}");
    let row = row(&tree(&cookie)["efforts"], &made["id"]).unwrap();
    assert_eq!(
        row["effort"]["finished"], done["finished"],
        "the tree shows it"
    );
    let detail = get(
        &format!("/api/track/v1/efforts/{}", made["id"]),
        &[("Cookie", &cookie)],
    )
    .json();
    assert_eq!(
        detail["events"][0]["what"], "finished",
        "its page says it was done: {detail:#}"
    );

    // Saying it again keeps when it was first done.
    let again = say(
        &cookie,
        &format!("/api/track/v1/efforts/{}/done", made["id"]),
        &json!({"done": true}),
    )
    .json();
    assert_eq!(again["finished"], done["finished"], "{again:#}");
    let open = say(
        &cookie,
        &format!("/api/track/v1/efforts/{}/done", made["id"]),
        &json!({"done": false}),
    );
    assert_eq!(open.status, 200, "{}", open.text());
    assert_eq!(open.json().get("finished"), None, "open again");

    let missing = say(
        &cookie,
        "/api/track/v1/efforts/9999999/done",
        &json!({"done": true}),
    );
    assert_eq!(missing.status, 404, "{}", missing.text());
    let unsaid = say(
        &cookie,
        &format!("/api/track/v1/efforts/{}/done", made["id"]),
        &json!({}),
    );
    assert_eq!(unsaid.status, 400, "{}", unsaid.text());
}

/// Every effort's title and who made it, anywhere in `rows`.
fn tree_titles(rows: &Value) -> Vec<(String, String)> {
    rows.as_array()
        .unwrap()
        .iter()
        .flat_map(|r| {
            let mut all = vec![(
                r["effort"]["title"].as_str().unwrap().to_owned(),
                r["effort"]["by"].as_str().unwrap().to_owned(),
            )];
            all.extend(tree_titles(&r["parts"]));
            all
        })
        .collect()
}

pub(crate) fn links_of_all_eight_kinds_round_trip() {
    let cookie = sign_in("tracker-code", "/");
    let from = effort(&cookie, &json!({"title": "Links from"}));
    let to = effort(&cookie, &json!({"title": "Links to"}));
    let kinds = [
        "part_of",
        "came_from",
        "replaces",
        "waits_on",
        "stacked_on",
        "caused_by",
        "shares_ground_with",
        "refers_to",
    ];
    for link in kinds {
        let made = say(
            &cookie,
            &format!("/api/track/v1/efforts/{}/links", from["id"]),
            &json!({"link": link, "to": to["id"]}),
        );
        assert_eq!(made.status, 200, "{link}: {}", made.text());
        let made = made.json();
        assert_eq!(
            (&made["from"], &made["link"], &made["to"], &made["by"]),
            (&from["id"], &json!(link), &to["id"], &json!("person")),
            "each link reads as sent",
        );
    }
    let detail = get(
        &format!("/api/track/v1/efforts/{}", from["id"]),
        &[("Cookie", &cookie)],
    )
    .json();
    let mut read: Vec<&str> = detail["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["link"].as_str().unwrap())
        .collect();
    read.sort_unstable();
    let mut sent = kinds.to_vec();
    sent.sort_unstable();
    assert_eq!(read, sent, "every link reads back");
    assert_eq!(
        detail["row"]["effort"]["parent"], to["id"],
        "part of sets the parent"
    );
}

pub(crate) fn another_person_reads_and_answers_none_of_it() {
    let token = cli_token("tracker");
    let at = now_ms() - MINUTE;
    sent(&token, &[signal("hidden-wait", 1, at, asked("permission"))]);
    let mine = sign_in("tracker-code", "/");
    let wait = open_wait(&mine, "hidden-wait");
    let effort = effort(&mine, &json!({"title": "Hidden effort"}));

    let theirs = sign_in("nosy-code", "/");
    assert_eq!(
        waits_of(&inbox(&theirs), "hidden-wait"),
        Vec::<(String, Value)>::new(),
        "another person's inbox lacks it"
    );
    assert!(
        row(&tree(&theirs)["efforts"], &effort["id"])
            .is_none_or(|r| r["effort"]["title"] != "Hidden effort"),
        "another person's tree lacks the effort"
    );
    let path = format!("/api/track/v1/efforts/{}", effort["id"]);
    let read = get(&path, &[("Cookie", &theirs)]);
    assert!(
        read.status == 404 || read.json()["row"]["effort"]["title"] != "Hidden effort",
        "{}",
        read.text()
    );
    let answered = answer(
        &theirs,
        &wait["id"],
        &json!({"answer": "yes", "version": 1, "key": "nosy"}),
    );
    assert!(
        answered.status == 404 || answered.json()["session"]["id"] != "hidden-wait",
        "{}",
        answered.text()
    );
    let marked = say(
        &theirs,
        "/api/track/v1/full-send",
        &json!({"session": {"agent": "claude_code", "id": "hidden-wait"}, "approve": true}),
    );
    assert_eq!(
        marked.status,
        200,
        "a mark in their own space: {}",
        marked.text()
    );
    sent(
        &token,
        &[signal("hidden-wait", 2, at + 1, asked("permission"))],
    );
    assert_eq!(
        waits_of(&inbox(&mine), "hidden-wait").len(),
        1,
        "another person's mark never answers this space's waits"
    );
    // The second ask moved the session past the first, which closed as moved on, never by
    // another person's full send.
    assert_eq!(
        open_wait(&mine, "hidden-wait")["n"],
        2,
        "the second ask waits"
    );
    let first = answer(
        &mine,
        &wait["id"],
        &json!({"answer": "yes", "version": 1, "key": "hidden-first"}),
    );
    assert_eq!(first.status, 409, "{}", first.text());
    assert_eq!(
        first.json()["wait"]["closed"]["how"],
        "moved_on",
        "the first closed as moved on"
    );
    let wait = open_wait(&mine, "hidden-wait");

    // Each door takes only a browser session, and a saying only from the app's page.
    let bearer = format!("Bearer {token}");
    for path in [
        "/api/track/v1/inbox".to_owned(),
        "/api/track/v1/efforts".to_owned(),
        format!("/api/track/v1/efforts/{}", effort["id"]),
    ] {
        assert_eq!(
            get(&path, &[("Authorization", &bearer)]).status,
            401,
            "{path}"
        );
        assert_eq!(get(&path, &[]).status, 401, "{path}");
    }
    let origin = world().worker.url.clone();
    for path in [
        format!("/api/track/v1/waits/{}/answer", wait["id"]),
        "/api/track/v1/efforts".to_owned(),
        format!("/api/track/v1/efforts/{}/links", effort["id"]),
        "/api/track/v1/attachments".to_owned(),
        "/api/track/v1/full-send".to_owned(),
    ] {
        let body = json!({});
        let by_token = request_with_json(
            &path,
            &[("Authorization", &bearer), ("Origin", &origin)],
            &body,
        );
        assert_eq!(by_token.status, 403, "{path}: {}", by_token.text());
        let nobody = request_with_json(&path, &[("Origin", &origin)], &body);
        assert_eq!(nobody.status, 401, "{path}: {}", nobody.text());
        let elsewhere = request_with_json(
            &path,
            &[("Cookie", &mine), ("Origin", "https://elsewhere.test")],
            &body,
        );
        assert_eq!(elsewhere.status, 403, "{path}: {}", elsewhere.text());
    }
    assert_eq!(
        open_wait(&mine, "hidden-wait")["version"],
        1,
        "nothing refused touched it"
    );
}
