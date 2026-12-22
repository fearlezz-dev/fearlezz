//! A person's own space: the companion sends the signals of their agent sessions with their CLI
//! token (track protocol version 1), the space keeps each once, and their board, read with their
//! browser session, shows where each session stands now and the work it is on. Nobody else
//! reads or writes it. Each test names sessions of its own, so the tests share the people, but
//! for a test that counts what the host asks GitHub as someone: its person is its own, since
//! another test signing in as them asks GitHub too.

use super::notes::cli_token;
use super::waits::say;
use super::*;

/// Milliseconds since the epoch.
pub(crate) fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

pub(crate) const MINUTE: i64 = 60 * 1000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Signal `n` of the Claude Code session `id`, at `at`, of `kind` (with its fields).
pub(crate) fn signal(id: &str, n: u64, at: i64, kind: Value) -> Value {
    let mut signal = json!({"session": {"agent": "claude_code", "id": id}, "n": n, "at": at});
    for (key, value) in kind.as_object().unwrap() {
        signal[key] = value.clone();
    }
    signal
}

pub(crate) fn kind(kind: &str) -> Value {
    json!({"kind": kind})
}

pub(crate) fn asked(why: &str) -> Value {
    json!({"kind": "asked", "why": why})
}

/// Sends `signals` in one batch with `token`, as the companion does.
pub(crate) fn send(token: &str, signals: &[Value]) -> Answer {
    let body = json!({"signals": signals}).to_string().into_bytes();
    let auth = format!("Bearer {token}");
    request(
        "POST",
        "/api/track/v1/signals",
        &[
            ("Authorization", &auth),
            ("Content-Type", "application/json"),
            ("User-Agent", "fearlezz-companion/0.1.0"),
        ],
        Some(body),
    )
}

/// Sends `signals` and expects them taken.
pub(crate) fn sent(token: &str, signals: &[Value]) -> Value {
    let answer = send(token, signals);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The board of the person whose browser session `cookie` holds.
pub(crate) fn board(cookie: &str) -> Value {
    let answer = get("/api/track/v1/board", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The session `id` as the board shows it, if it does.
pub(crate) fn on_board(board: &Value, id: &str) -> Option<Value> {
    board["sessions"]
        .as_array()?
        .iter()
        .find(|s| s["key"]["id"] == id)
        .cloned()
}

pub(crate) fn a_batch_is_kept_once_however_often_it_is_sent() {
    let token = cli_token("tracker");
    let at = now_ms() - MINUTE;
    let batch = [
        signal("once-1", 1, at, kind("started")),
        signal("once-1", 2, at + 1000, kind("prompted")),
        signal("once-1", 3, at + 2000, kind("working")),
    ];
    assert_eq!(
        sent(&token, &batch),
        json!({"new": 3, "known": 0}),
        "every signal of a first batch is new"
    );
    assert_eq!(
        sent(&token, &batch),
        json!({"new": 0, "known": 3}),
        "a resend is known"
    );
    // A batch that overlaps, with a signal twice in it.
    let next = signal("once-1", 4, at + 3000, kind("prompted"));
    let overlapping = [batch[1].clone(), next.clone(), next, batch[2].clone()];
    assert_eq!(
        sent(&token, &overlapping),
        json!({"new": 1, "known": 3}),
        "only the new signal is new, however often a batch names it"
    );

    let session = on_board(&board(&sign_in("tracker-code", "/")), "once-1").expect("on the board");
    assert_eq!(session["turns"], 2, "each prompt counted once: {session:#}");
    assert_eq!(
        session["standing"], "working",
        "a prompt starts the agent at work"
    );
    assert_eq!(
        session["started"], at,
        "the first signal says when it started"
    );
    assert_eq!(
        session["last"],
        at + 3000,
        "the newest signal says when it was last heard"
    );
}

pub(crate) fn another_persons_token_or_session_never_reaches_this_space() {
    let tracker = cli_token("tracker");
    let nosy = cli_token("nosy");
    let at = now_ms() - MINUTE;
    sent(
        &tracker,
        &[
            signal("private-1", 1, at, kind("started")),
            signal("private-mine", 1, at, kind("started")),
        ],
    );
    // The same session id in another person's space is another session.
    sent(&nosy, &[signal("private-1", 1, at, kind("ended"))]);

    let mine = board(&sign_in("tracker-code", "/"));
    let theirs = board(&sign_in("nosy-code", "/"));
    assert_eq!(
        on_board(&mine, "private-1").unwrap()["standing"],
        "working",
        "another person's signal never lands in this space"
    );
    assert_eq!(
        on_board(&theirs, "private-1").unwrap()["standing"],
        "ended",
        "the other person's own session stands as their signal says"
    );
    assert!(
        theirs["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["key"]["id"] != "private-mine"),
        "another person's board shows none of this space's sessions"
    );

    // Each door takes only its own key.
    let auth = format!("Bearer {tracker}");
    let answer = get("/api/track/v1/board", &[("Authorization", &auth)]);
    assert_eq!(answer.status, 401, "a CLI token never reads the board");
    let answer = get("/api/track/v1/board", &[]);
    assert_eq!(answer.status, 401, "nobody signed in");
    let cookie = sign_in("tracker-code", "/");
    let body = json!({"signals": [signal("private-2", 1, at, kind("started"))]});
    let answer = request(
        "POST",
        "/api/track/v1/signals",
        &[("Cookie", &cookie)],
        Some(body.to_string().into_bytes()),
    );
    assert_eq!(answer.status, 401, "a browser session never writes signals");
    assert_eq!(
        answer.json()["error"],
        "sign in to the proof host: fearlezz setup login",
        "the refusal says what to do"
    );
    let answer = send(
        "fzh_not-a-token",
        &[signal("private-2", 1, at, kind("started"))],
    );
    assert_eq!(answer.status, 401, "{}", answer.text());
    assert!(
        on_board(&board(&cookie), "private-2").is_none(),
        "a refused token keeps nothing"
    );
    let answer = get("/live/board", &[]);
    assert_eq!(answer.status, 401, "the live board needs a session");
    let elsewhere = [
        ("Cookie", cookie.as_str()),
        ("Origin", "https://elsewhere.test"),
    ];
    let answer = get("/live/board", &elsewhere);
    assert_eq!(
        answer.status,
        403,
        "another site never opens the board: {}",
        answer.text()
    );
}

pub(crate) fn the_board_derives_where_each_session_stands_by_time() {
    let token = cli_token("tracker");
    let now = now_ms();
    sent(
        &token,
        &[
            // Working, then silent past the half hour: quiet since its last word and a half hour.
            signal("time-silent", 1, now - 40 * MINUTE, kind("working")),
            signal("time-asks", 1, now - 2 * MINUTE, kind("prompted")),
            signal("time-asks", 2, now - MINUTE, asked("permission")),
            signal("time-turn", 1, now - 2 * HOUR, kind("stopped")),
            // A turn nobody took up for a day is set aside.
            signal("time-untaken", 1, now - 25 * HOUR, kind("stopped")),
            signal("time-ended", 1, now - 3 * HOUR, kind("started")),
            signal("time-ended", 2, now - HOUR, kind("ended")),
            // Ended or quiet for over a week: off the board.
            signal("time-old-end", 1, now - 8 * DAY, kind("ended")),
            signal("time-old-quiet", 1, now - 8 * DAY, kind("working")),
        ],
    );
    let board = board(&sign_in("tracker-code", "/"));
    let read = board["now"].as_i64().unwrap();
    assert!(
        (read - now).abs() < 60_000,
        "the board says when it was read"
    );
    let standing = |id: &str| {
        let s = on_board(&board, id).unwrap_or_else(|| panic!("{id} is not on the board"));
        (s["standing"].clone(), s["why"].clone(), s["since"].clone())
    };
    assert_eq!(
        standing("time-silent"),
        (json!("quiet"), Value::Null, json!(now - 10 * MINUTE)),
        "working with no word for half an hour goes quiet then"
    );
    assert_eq!(
        standing("time-asks"),
        (json!("needs_you"), json!("permission"), json!(now - MINUTE)),
        "a session asking mid turn needs the person"
    );
    assert_eq!(
        standing("time-turn"),
        (json!("needs_you"), json!("turn"), json!(now - 2 * HOUR)),
        "a turn just ended is the person's"
    );
    assert_eq!(
        standing("time-untaken"),
        (json!("quiet"), Value::Null, json!(now - HOUR)),
        "a turn untaken for a day goes quiet"
    );
    assert_eq!(
        standing("time-ended"),
        (json!("ended"), Value::Null, json!(now - HOUR)),
        "an ended session ended when it said"
    );
    assert!(
        on_board(&board, "time-old-end").is_none(),
        "ended over a week ago: off the board"
    );
    assert!(
        on_board(&board, "time-old-quiet").is_none(),
        "quiet over a week: off the board"
    );

    // Newest activity first.
    let order: Vec<&str> = board["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["key"]["id"].as_str())
        .filter(|id| id.starts_with("time-"))
        .collect();
    assert_eq!(
        order,
        [
            "time-asks",
            "time-silent",
            "time-ended",
            "time-turn",
            "time-untaken"
        ],
        "newest activity first"
    );
}

pub(crate) fn a_session_links_to_its_work_only_for_a_person_who_may_read_it() {
    Job::push("owner/space-mine", "space/linked").open(&["tests"]);
    Job::push("owner/space-theirs", "space/hidden").open(&["tests"]);
    let at = now_ms() - MINUTE;
    let place = |repository: &str, branch: &str| json!({"kind": "started", "place": {"repository": repository, "branch": branch, "folder": "space"}});
    let token = cli_token("tracker");
    sent(
        &token,
        &[
            signal(
                "link-mine",
                1,
                at,
                place("owner/space-mine", "space/linked"),
            ),
            // GitHub ignores the case of a repository's name, and so does the host.
            signal(
                "link-case",
                1,
                at,
                place("Owner/Space-Mine", "space/linked"),
            ),
            signal(
                "link-theirs",
                1,
                at,
                place("owner/space-theirs", "space/hidden"),
            ),
            signal(
                "link-none",
                1,
                at,
                place("owner/space-mine", "space/no-work"),
            ),
            signal(
                "link-folder",
                1,
                at,
                json!({"kind": "started", "place": {"folder": "notes"}}),
            ),
        ],
    );
    let board = board(&sign_in("tracker-code", "/"));
    let work = |id: &str| on_board(&board, id).unwrap()["work"].clone();
    assert_eq!(
        work("link-mine"),
        json!("/owner/space-mine/work/space/linked"),
        "a work of a repository the person reads is named"
    );
    assert_eq!(
        work("link-case"),
        json!("/owner/space-mine/work/space/linked"),
        "the repository's case does not matter"
    );
    assert_eq!(
        work("link-theirs"),
        Value::Null,
        "a work of a repository the person may not read is not named"
    );
    assert_eq!(
        work("link-none"),
        Value::Null,
        "a branch without a work names none"
    );
    assert_eq!(
        work("link-folder"),
        Value::Null,
        "a folder without a repository names none"
    );
    assert_eq!(
        on_board(&board, "link-folder").unwrap()["place"],
        json!({"folder": "notes"}),
        "a folder alone is where it works"
    );
}

pub(crate) fn a_batch_beyond_its_bounds_is_refused() {
    let token = cli_token("tracker");
    let at = now_ms() - MINUTE;
    let many: Vec<Value> = (1..=501)
        .map(|n| signal("bounds-many", n, at, kind("working")))
        .collect();
    let answer = send(&token, &many);
    assert_eq!(answer.status, 413, "{}", answer.text());
    assert!(
        answer.json()["error"].as_str().unwrap().contains("500"),
        "{}",
        answer.text()
    );
    let answer = send(&token, &many[..500]);
    assert_eq!(answer.status, 200, "500 fit: {}", answer.text());

    let long = "x".repeat(257);
    let answer = send(
        &token,
        &[
            signal("bounds-kept-not", 1, at, kind("started")),
            signal(&long, 1, at, kind("started")),
        ],
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
    let branch = json!({"kind": "started", "place": {"branch": long}});
    let answer = send(&token, &[signal("bounds-branch", 1, at, branch)]);
    assert_eq!(answer.status, 400, "{}", answer.text());
    let answer = send(&token, &[signal("bounds-zero", 0, at, kind("started"))]);
    assert_eq!(answer.status, 400, "n counts from 1: {}", answer.text());
    let ahead = now_ms() + 2 * DAY;
    let answer = send(&token, &[signal("bounds-ahead", 1, ahead, kind("started"))]);
    assert_eq!(answer.status, 400, "a clock days ahead: {}", answer.text());
    let auth = format!("Bearer {token}");
    let answer = request(
        "POST",
        "/api/track/v1/signals",
        &[("Authorization", &auth)],
        Some(b"{\"signals\": [{\"session\": 3}]}".to_vec()),
    );
    assert_eq!(answer.status, 400, "{}", answer.text());

    let board = board(&sign_in("tracker-code", "/"));
    for id in [
        "bounds-kept-not",
        "bounds-branch",
        "bounds-zero",
        "bounds-ahead",
    ] {
        assert!(
            on_board(&board, id).is_none(),
            "nothing of a refused batch is kept: {id}"
        );
    }
    assert!(
        on_board(&board, "bounds-many").is_some(),
        "500 signals fit in a batch"
    );
}

pub(crate) fn the_space_stays_with_its_person_when_they_rename_themselves() {
    let token = cli_token("renamer");
    let at = now_ms() - MINUTE;
    sent(&token, &[signal("rename-1", 1, at, kind("started"))]);
    world().github.rename("renamer", "renamed");
    sent(&token, &[signal("rename-1", 2, at + 1000, kind("stopped"))]);
    // Signed in again, under the new login.
    let board = board(&sign_in("renamer-code", "/"));
    let session = on_board(&board, "rename-1").expect("the space follows the user id");
    assert_eq!(session["why"], "turn", "{session:#}");
}

pub(crate) fn a_sign_in_from_before_user_ids_learns_its_id_once() {
    let token = cli_token("elder");
    let at = now_ms() - MINUTE;
    sent(&token, &[signal("elder-1", 1, at, kind("started"))]);
    let cookie = sign_in("elder-code", "/");
    let id = cookie.strip_prefix("session=").unwrap();
    world().worker.sql(&format!(
        "UPDATE sessions SET user_id = NULL WHERE id = '{id}'"
    ));
    let github = &world().github;
    let before = github.asked_as("elder", "/user");
    assert!(
        on_board(&board(&cookie), "elder-1").is_some(),
        "the space is found with the id GitHub gave"
    );
    assert!(
        on_board(&board(&cookie), "elder-1").is_some(),
        "the space is found with the id kept"
    );
    assert_eq!(
        github.asked_as("elder", "/user") - before,
        1,
        "GitHub is asked once, and the id kept"
    );
}

pub(crate) fn a_live_board_gets_sessions_as_they_arrive_and_as_they_go_quiet() {
    let token = cli_token("tracker");
    let cookie = sign_in("tracker-code", "/");
    let mut browser = browser::Browser::start();
    let url = world().worker.url.clone();
    browser.sign_in(&url, &cookie);
    // The overview would open itself again once its person is signed out, and take the socket along.
    browser.open(&format!("{url}/repositories"));
    browser.wait_for("document.readyState === 'complete'");
    browser.eval(
        "new Promise((done) => { window.seen = []; \
         window.socket = new WebSocket(`ws://${location.host}/live/board`); \
         window.socket.onmessage = (m) => window.seen.push(JSON.parse(m.data)); \
         window.socket.onopen = () => done(true); })",
    );
    browser.wait_for("window.seen.length >= 1");
    assert_eq!(
        browser.eval("window.seen[0].kind"),
        json!("board"),
        "the board comes first"
    );
    assert_eq!(
        browser.eval("Array.isArray(window.seen[0].inbox.groups)"),
        json!(true),
        "with the inbox"
    );

    // At work, with its last word three seconds short of the half hour that makes it quiet.
    let at = now_ms() - 30 * MINUTE + 3000;
    sent(&token, &[signal("live-1", 1, at, kind("working"))]);
    let of = "(m) => m.kind === 'sessions' && m.sessions.some((s) => s.key.id === 'live-1' && s.standing === ";
    browser.wait_for(&format!("window.seen.some({of}'working'))"));
    // No signal comes: time alone makes it quiet, and the board is told.
    browser.wait_for(&format!("window.seen.some({of}'quiet'))"));
    sent(&token, &[signal("live-1", 2, now_ms(), kind("ended"))]);
    browser.wait_for(&format!("window.seen.some({of}'ended'))"));
    assert_eq!(
        browser.eval("window.socket.readyState"),
        json!(1),
        "the board stays open"
    );

    // An ask opens a wait the board is told of, and so does its close.
    sent(
        &token,
        &[signal("live-3", 1, now_ms(), asked("permission"))],
    );
    let wait = "(m) => m.kind === 'waits' && m.waits.some((w) => w.session.id === 'live-3' && ";
    browser.wait_for(&format!("window.seen.some({wait}!w.closed))"));
    sent(&token, &[signal("live-3", 2, now_ms(), kind("working"))]);
    browser.wait_for(&format!("window.seen.some({wait}w.closed))"));

    // A full send mark is told to the board as the person sets it and as they end it.
    let marks = "(m) => m.kind === 'full_send' && m.full_send.some((k) => k.id === 'live-3')";
    let marked = say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": {"agent": "claude_code", "id": "live-3"}, "approve": true}),
    );
    assert_eq!(marked.status, 200, "{}", marked.text());
    browser.wait_for(&format!("window.seen.some({marks})"));
    let ended = say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": {"agent": "claude_code", "id": "live-3"}, "approve": false}),
    );
    assert_eq!(ended.status, 200, "{}", ended.text());
    browser.wait_for(
        "window.seen.some((m) => m.kind === 'full_send' && !m.full_send.some((k) => k.id === 'live-3'))",
    );

    // The person answers an ask on the host, so a board opened later can say when.
    sent(
        &token,
        &[signal("live-4", 1, now_ms(), asked("permission"))],
    );
    let of_4 = "window.seen.flatMap((m) => m.kind === 'waits' ? m.waits : []).find((w) => w.session.id === 'live-4')";
    browser.wait_for(&format!("!!{of_4}"));
    let id = browser.eval(&format!("{of_4}.id"));
    let answered = say(
        &cookie,
        &format!("/api/track/v1/waits/{id}/answer"),
        &json!({"answer": "yes", "version": 1, "key": "live-4-yes"}),
    );
    assert_eq!(answered.status, 200, "{}", answered.text());

    // A board opened now names the marks and when an ask was last answered.
    say(
        &cookie,
        "/api/track/v1/full-send",
        &json!({"session": {"agent": "claude_code", "id": "live-3"}, "approve": true}),
    );
    browser.eval(
        "new Promise((done) => { window.again = []; \
         const s = new WebSocket(`ws://${location.host}/live/board`); \
         s.onmessage = (m) => { window.again.push(JSON.parse(m.data)); done(true); }; })",
    );
    browser.wait_for("window.again.length >= 1");
    assert_eq!(
        browser.eval("window.again[0].full_send.some((k) => k.id === 'live-3')"),
        json!(true),
        "the first message names the sessions marked full send"
    );
    assert_eq!(
        browser.eval("typeof window.again[0].answered"),
        json!("number"),
        "and when an ask was last answered, since live-4's was"
    );

    // Logged out, the board closes at the next change.
    let answer = get("/logout", &[("Cookie", &cookie)]);
    assert_eq!(answer.status, 302, "logging out sends the person on");
    sent(&token, &[signal("live-2", 1, now_ms(), kind("started"))]);
    browser.wait_for("window.socket.readyState === 3");
}

pub(crate) fn an_effort_page_asks_to_sign_in_first_and_repositories_is_a_page() {
    let answer = navigate("/-/efforts/12", &[]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    assert_eq!(
        answer.header("location"),
        Some("/login?next=%2F-%2Fefforts%2F12"),
        "an effort's page leads to sign in first, and back"
    );
    let cookie = sign_in("tracker-code", "/");
    let page = navigate("/-/efforts/12", &[("Cookie", &cookie)]);
    assert_eq!(
        page.status,
        200,
        "the page reads its effort itself: {}",
        page.text()
    );
    let other = navigate("/-/efforts/twelve", &[("Cookie", &cookie)]);
    assert_eq!(other.status, 404, "an effort is named by its number");
    let repositories = navigate("/repositories", &[("Cookie", &cookie)]);
    assert_eq!(repositories.status, 200, "{}", repositories.text());
    assert!(
        repositories.text().contains(r#""kind":"home""#),
        "the list of works and repositories is in the page, as the home page had it"
    );
}

pub(crate) fn an_effort_names_the_works_its_sessions_are_on_with_their_proof_and_pictures() {
    let job = Job::pull("owner/space-mine", 61, "space/effort-work");
    let (look, files) = one_still(b"effort work before", b"effort work after");
    let run = proven(&job, &look, &files, &json!({}));
    Job::push("owner/space-theirs", "space/effort-hidden").open(&["tests"]);
    world().worker.sql(&format!(
        "INSERT INTO verdicts (work, check_id, picture, key, login, at, run, head) \
         SELECT work, 'screens', 'card/light.png', 'k', 'tracker', 1800000000, id, head FROM runs WHERE id = '{run}'"
    ));
    let at = now_ms() - MINUTE;
    let place = |repository: &str, branch: &str| json!({"kind": "started", "place": {"repository": repository, "branch": branch, "folder": "space"}});
    let token = cli_token("tracker");
    sent(
        &token,
        &[
            signal(
                "effort-mine",
                1,
                at,
                place("owner/space-mine", "space/effort-work"),
            ),
            signal(
                "effort-theirs",
                1,
                at,
                place("owner/space-theirs", "space/effort-hidden"),
            ),
            signal(
                "effort-none",
                1,
                at,
                place("owner/space-mine", "space/no-work"),
            ),
        ],
    );
    let cookie = sign_in("tracker-code", "/");
    let made = say(
        &cookie,
        "/api/track/v1/efforts",
        &json!({"title": "Effort with works"}),
    );
    assert_eq!(made.status, 200, "{}", made.text());
    let id = made.json()["id"].clone();
    for session in ["effort-mine", "effort-theirs", "effort-none"] {
        let attached = say(
            &cookie,
            "/api/track/v1/attachments",
            &json!({"session": {"agent": "claude_code", "id": session}, "effort": id}),
        );
        assert_eq!(attached.status, 200, "{}", attached.text());
    }

    let answer = get(
        &format!("/api/track/v1/efforts/{id}"),
        &[("Cookie", &cookie)],
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let read = answer.json();
    assert_eq!(
        read["row"]["effort"]["title"], "Effort with works",
        "the effort itself as before: {read:#}"
    );
    let works = read["works"].as_array().expect("its works");
    assert_eq!(
        works.len(),
        1,
        "only a work the person may read, and only where the host holds one: {read:#}"
    );
    let work = &works[0];
    assert_eq!(work["branch"], "space/effort-work", "{work:#}");
    assert_eq!(
        work["page"], "/owner/space-mine/pull/61",
        "its page on the host"
    );
    assert_eq!(work["pull"]["number"], 61, "{work:#}");
    assert_eq!(
        work["pull"]["title"], "Pull request 61",
        "the pull request's title"
    );
    assert_eq!(work["pull"]["open"], true, "an open pull request");
    assert_eq!(
        work["run"]["state"], "passed",
        "its newest run passed: {work:#}"
    );
    assert_eq!(work["run"]["checks"], 1, "with its one check");
    assert!(
        work["run"]["took"].is_i64(),
        "a done run says how long it took"
    );
    assert_eq!(work["runs"], 1, "one run so far");
    let pictures = &work["pictures"];
    assert_eq!(pictures["count"], 1, "its one still: {pictures:#}");
    assert_eq!(
        pictures["thumbs"],
        json!(["looks/screens/after/card/light.png"]),
        "shown small by its after"
    );
    assert!(
        pictures["files"].as_str().is_some_and(|f| f.ends_with('/')),
        "under a grant to the run's files"
    );
    assert_eq!(
        pictures["looked"],
        json!({"by": "tracker", "at": 1_800_000_000_000_i64}),
        "the newest look a person gave"
    );

    let missing = get("/api/track/v1/efforts/999999", &[("Cookie", &cookie)]);
    assert_eq!(
        missing.status,
        404,
        "an effort the space lacks is still not found: {}",
        missing.text()
    );
}
