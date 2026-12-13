//! The way back to a person's companion: its socket to their space, opened with their CLI
//! token, greets it with what holds now and then tells it each answer given on the host, each
//! full send mark and each request for a session's status; and the person's request for a
//! session's status, which answers its last word when it is not at work. Each test names
//! sessions of its own, since the tests share the person's space.

use std::net::TcpStream;

use super::notes::cli_token;
use super::space::{MINUTE, kind, now_ms, sent, signal};
use super::*;

type Socket = tungstenite::WebSocket<TcpStream>;

/// Opens the companion's socket with `token` (none for no header); the socket, or the status
/// the host answered.
fn open(token: Option<&str>) -> Result<Socket, u16> {
    use tungstenite::client::IntoClientRequest as _;
    let url = world().worker.url.replace("http://", "ws://") + "/api/track/v1/companion";
    let mut request = url
        .into_client_request()
        .unwrap_or_else(|e| panic!("the companion's address is a request: {e}"));
    if let Some(token) = token {
        request.headers_mut().insert(
            "Authorization",
            format!("Bearer {token}")
                .parse()
                .unwrap_or_else(|e| panic!("a token is a header: {e}")),
        );
    }
    let address = world().worker.url.trim_start_matches("http://").to_owned();
    let stream = TcpStream::connect(address)
        .unwrap_or_else(|e| panic!("the worker takes a connection: {e}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap_or_else(|e| panic!("a read can time out: {e}"));
    match tungstenite::client(request, stream) {
        Ok((socket, _)) => Ok(socket),
        Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(answer))) => {
            Err(answer.status().as_u16())
        }
        Err(e) => panic!("the socket did not open: {e}"),
    }
}

/// The next message down `socket`, as JSON.
fn next(socket: &mut Socket) -> Value {
    loop {
        match socket.read().expect("a message within ten seconds") {
            tungstenite::Message::Text(text) => return serde_json::from_str(&text).unwrap(),
            tungstenite::Message::Ping(_) | tungstenite::Message::Pong(_) => {}
            other => panic!("not a text message: {other:?}"),
        }
    }
}

/// Reads `socket` until a message `check` holds for, failing on none within ten seconds.
fn next_where(socket: &mut Socket, what: &str, check: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < end, "never told {what}");
        let message = next(socket);
        if check(&message) {
            return message;
        }
    }
}

fn session(id: &str) -> Value {
    json!({"agent": "claude_code", "id": id})
}

/// What the person says in their space at `path`, as the app's page sends it.
fn say(cookie: &str, path: &str, body: &Value) -> Answer {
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

/// The person asks session `id` for its status; the answer's JSON.
fn status(cookie: &str, id: &str) -> Value {
    let answer = say(
        cookie,
        "/api/track/v1/status",
        &json!({"session": session(id)}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The open wait of session `id`.
fn wait_of(cookie: &str, id: &str) -> Value {
    let answer = get("/api/track/v1/inbox", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["waits"].as_array().unwrap().clone())
        .find(|w| w["session"]["id"] == id)
        .unwrap_or_else(|| panic!("an open wait of {id}"))
}

pub(crate) fn a_companion_hears_answers_full_send_and_status_requests() {
    let token = cli_token("tracker");
    let cookie = sign_in("tracker-code", "/");
    let mut socket = open(Some(&token)).expect("the companion's socket opens with its token");
    let hello = next(&mut socket);
    assert_eq!(hello["kind"], "now", "first, what holds now");
    assert!(
        hello["full_send"].is_array() && hello["answers"].is_array() && hello["status"].is_array(),
        "what holds now has every part"
    );

    // A question the person answers on the host reaches the companion.
    let at = now_ms() - MINUTE;
    let question = json!({"kind": "asked", "why": "input", "wait": "question",
        "ask": {"words": "Tea or coffee?", "options": [{"label": "Tea"}, {"label": "Coffee"}]},
        "last_message": "Either works."});
    sent(
        &token,
        &[
            signal("back-1", 1, at, kind("prompted")),
            signal("back-1", 2, at + 1, question),
        ],
    );
    let wait = wait_of(&cookie, "back-1");
    let answer = say(
        &cookie,
        &format!("/api/track/v1/waits/{}/answer", wait["id"]),
        &json!({"answer": "option", "index": 1, "version": wait["version"], "key": "back-1-a"}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let told = next_where(&mut socket, "the answer", |m| {
        m["kind"] == "answered" && m["session"]["id"] == "back-1"
    });
    assert_eq!(
        told,
        json!({"kind": "answered", "session": session("back-1"), "n": 2, "answer": "option", "index": 1, "who": "person"}),
        "the session, the ask's place in it and the answer"
    );

    // Marking a session full send reaches it, and so does what full send then answers.
    sent(
        &token,
        &[
            signal("back-2", 1, at, kind("prompted")),
            signal(
                "back-2",
                2,
                at + 1,
                json!({"kind": "asked", "why": "permission", "wait": "permission", "ask": {"words": "Bash: ls"}}),
            ),
        ],
    );
    let marked = say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": session("back-2"), "approve": true}),
    );
    assert_eq!(marked.status, 200, "{}", marked.text());
    let mark = next_where(&mut socket, "the mark", |m| {
        m["kind"] == "full_send" && m["session"]["id"] == "back-2"
    });
    assert_eq!(
        mark,
        json!({"kind": "full_send", "session": session("back-2"), "on": true}),
        "the mark is on for its session"
    );
    let allowed = next_where(&mut socket, "full send's answer", |m| {
        m["kind"] == "answered" && m["session"]["id"] == "back-2"
    });
    assert_eq!(
        (
            allowed["n"].clone(),
            allowed["answer"].clone(),
            allowed["who"].clone(),
            allowed["rule"].clone()
        ),
        (json!(2), json!("yes"), json!("full_send"), json!("allow")),
        "full send allowed the open permission by its rule"
    );

    // A working session's status request reaches its companion.
    sent(&token, &[signal("back-3", 1, now_ms(), kind("working"))]);
    assert_eq!(
        status(&cookie, "back-3"),
        json!({"status": "delivered"}),
        "a working session is asked"
    );
    let asked = next_where(&mut socket, "the status request", |m| {
        m["kind"] == "status_asked" && m["session"]["id"] == "back-3"
    });
    assert_eq!(
        asked["session"],
        session("back-3"),
        "the request names its session"
    );

    // A companion that was away is told all of it when it connects.
    let mut later = open(Some(&token)).unwrap();
    let now = next(&mut later);
    assert_eq!(
        now["kind"], "now",
        "a companion that connects is first told what holds"
    );
    assert!(
        now["full_send"]
            .as_array()
            .unwrap()
            .contains(&session("back-2")),
        "the mark holds: {now:#}"
    );
    assert!(
        now["answers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["session"]["id"] == "back-1" && a["n"] == 2 && a["index"] == 1),
        "the answer given while it was away: {now:#}"
    );
    assert!(
        now["status"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["session"]["id"] == "back-3"),
        "the open status request: {now:#}"
    );

    // The session reports: the request closes, and asking again says the report stands.
    sent(
        &token,
        &[signal(
            "back-3",
            2,
            now_ms(),
            json!({"kind": "reported", "words": "halfway through the store"}),
        )],
    );
    let again = status(&cookie, "back-3");
    assert_eq!(again["status"], "reported", "{again}");
    assert_eq!(
        again["words"], "halfway through the store",
        "the report is its words"
    );
    let mut third = open(Some(&token)).unwrap();
    let now = next(&mut third);
    assert!(
        !now["status"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["session"]["id"] == "back-3"),
        "a report closes the request: {now:#}"
    );

    // A turn that ends without a report closes it too, so no later turn is asked.
    sent(&token, &[signal("back-4", 1, now_ms(), kind("working"))]);
    assert_eq!(
        status(&cookie, "back-4"),
        json!({"status": "delivered"}),
        "a working session is asked"
    );
    sent(&token, &[signal("back-4", 2, now_ms(), kind("stopped"))]);
    let mut fourth = open(Some(&token)).unwrap();
    let now = next(&mut fourth);
    assert!(
        !now["status"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["session"]["id"] == "back-4"),
        "a stop closes the request: {now:#}"
    );

    // Ending the mark reaches it too.
    let unmarked = say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": session("back-2"), "approve": false}),
    );
    assert_eq!(unmarked.status, 200, "{}", unmarked.text());
    let off = next_where(&mut socket, "the mark's end", |m| {
        m["kind"] == "full_send" && m["session"]["id"] == "back-2" && m["on"] == false
    });
    assert_eq!(
        off["session"],
        session("back-2"),
        "the mark ends for its session"
    );
}

pub(crate) fn a_status_request_answers_an_idle_or_ended_session_with_its_last_word() {
    let token = cli_token("tracker");
    let cookie = sign_in("tracker-code", "/");
    let at = now_ms() - MINUTE;
    sent(
        &token,
        &[
            signal("word-1", 1, at, kind("prompted")),
            signal(
                "word-1",
                2,
                at + 1,
                json!({"kind": "stopped", "last_message": "Done: the store is SQLite now."}),
            ),
            // An older companion's stop says no word.
            signal("word-2", 1, at, kind("prompted")),
            signal("word-2", 2, at + 1, kind("stopped")),
            signal("word-3", 1, at, kind("prompted")),
            signal(
                "word-3",
                2,
                at + 1,
                json!({"kind": "stopped", "last_message": "All green."}),
            ),
            signal("word-3", 3, at + 2, kind("ended")),
        ],
    );
    assert_eq!(
        status(&cookie, "word-1"),
        json!({"status": "idle", "last_word": "Done: the store is SQLite now."}),
        "a turn that ended answers with its last word"
    );
    assert_eq!(
        status(&cookie, "word-2"),
        json!({"status": "idle"}),
        "an older companion's session is idle without a word"
    );
    assert_eq!(
        status(&cookie, "word-3"),
        json!({"status": "ended", "last_word": "All green."}),
        "an ended session says so with its last word"
    );
    let missing = say(
        &cookie,
        "/api/track/v1/status",
        &json!({"session": session("word-none")}),
    );
    assert_eq!(missing.status, 404, "{}", missing.text());
    // Only the person asks: never a token.
    let bearer = format!("Bearer {token}");
    let origin = world().worker.url.clone();
    let by_token = request(
        "POST",
        "/api/track/v1/status",
        &[
            ("Authorization", &bearer),
            ("Origin", &origin),
            ("Content-Type", "application/json"),
        ],
        Some(
            json!({"session": session("word-1")})
                .to_string()
                .into_bytes(),
        ),
    );
    assert_eq!(by_token.status, 403, "{}", by_token.text());
}

pub(crate) fn another_persons_companion_hears_none_of_it() {
    assert_eq!(open(None).err(), Some(401), "no token, no socket");
    assert_eq!(
        open(Some("fzh_not-a-token")).err(),
        Some(401),
        "a token that does not hold opens nothing"
    );
    let cookie = sign_in("tracker-code", "/");
    let answer = get("/api/track/v1/companion", &[("Cookie", &cookie)]);
    assert_eq!(
        answer.status, 401,
        "a browser session opens no companion socket"
    );

    let tracker = cli_token("tracker");
    let nosy = cli_token("nosy");
    let mut theirs = open(Some(&nosy)).unwrap();
    let hello = next(&mut theirs);
    let at = now_ms() - MINUTE;
    sent(
        &tracker,
        &[
            signal("secret-1", 1, at, kind("prompted")),
            signal(
                "secret-1",
                2,
                at + 1,
                json!({"kind": "asked", "why": "permission", "wait": "permission", "ask": {"words": "Bash: ls"}}),
            ),
        ],
    );
    let marked = say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": session("secret-1"), "approve": true}),
    );
    assert_eq!(marked.status, 200, "{}", marked.text());
    assert!(
        !hello.to_string().contains("secret-1"),
        "another person's space greets with nothing of this one"
    );
    theirs
        .get_mut()
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    match theirs.read() {
        Err(tungstenite::Error::Io(e))
            if matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ) => {}
        Ok(tungstenite::Message::Text(text)) => {
            assert!(
                !text.contains("secret-1"),
                "another person's socket heard: {text}"
            );
        }
        other => panic!("another person's socket: {other:?}"),
    }
}
