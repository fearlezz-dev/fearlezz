//! Notes and the feedback loop: a person marks what should change on a picture, which then
//! needs change until its notes are resolved; the agent reads the notes with its CLI token, which the CLI gets through
//! GitHub's device flow run by the host and which can never write; open notes follow the work
//! to later runs until a person resolves them.

use super::*;

/// What the page sends to make a note on `picture` of check `screens`.
pub fn ask(picture: &str, side: &str, region: [f64; 4], words: &str) -> Value {
    let [x, y, w, h] = region;
    json!({
        "check": "screens", "picture": picture, "side": side,
        "region": {"x": x, "y": y, "w": w, "h": h}, "words": words,
    })
}

/// A writer's note on the after of `card/light.png` of `run`; its id.
fn noted(run: &str, words: &str) -> String {
    let writer = sign_in("writer-code", "/");
    let body = ask("card/light.png", "after", [0.1, 0.6, 0.3, 0.2], words);
    let answer = say(run, "notes", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    answer.json()["note"]["id"].as_str().unwrap().to_owned()
}

/// Resolves note `id` alone, with the session `cookie` and `headers` besides.
fn resolve(id: &str, cookie: Option<&str>, headers: &[(&str, &str)]) -> Answer {
    resolving(id, cookie, headers, &json!({}))
}

/// Resolves note `id` with `body` (`{"linked"?}`), with the session `cookie` and `headers`.
fn resolving(id: &str, cookie: Option<&str>, headers: &[(&str, &str)], body: &Value) -> Answer {
    let origin = world().worker.url.clone();
    let mut all: Vec<(&str, &str)> =
        vec![("Origin", &origin), ("Content-Type", "application/json")];
    all.extend_from_slice(headers);
    if let Some(cookie) = cookie {
        all.push(("Cookie", cookie));
    }
    let path = format!("/api/v2/notes/{id}/resolve");
    request("POST", &path, &all, Some(body.to_string().into_bytes()))
}

/// The CLI's sign in as `login`: the device flow through the host, approved on the fake
/// GitHub. The host token it ends in.
pub fn cli_token(login: &str) -> String {
    let answer = request("POST", "/api/v2/login/device", &[], Some(b"{}".to_vec()));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let device = answer.json();
    world()
        .github
        .approve(device["user_code"].as_str().unwrap(), login);
    let body = json!({"device_code": device["device_code"]}).to_string();
    let answer = request(
        "POST",
        "/api/v2/login/token",
        &[("Content-Type", "application/json")],
        Some(body.into_bytes()),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()["token"].as_str().unwrap().to_owned()
}

/// What waits on the host for a work, as the CLI reads it with `token`.
pub fn feedback(token: &str, repository: &str, branch: &str) -> Answer {
    api(
        "GET",
        &format!("/api/v2/work/{repository}/{branch}"),
        token,
        None,
    )
}

pub fn a_note_needs_a_session_write_access_and_a_picture_of_the_run() {
    let job = Job::pull("owner/review", 120, "notes/guarded").at(&commit("a120"), 1120);
    let (look, files) = one_still(b"noted before", b"noted after");
    let run = proven(&job, &look, &files, &json!({}));
    let writer = sign_in("writer-code", "/");
    let reader = sign_in("reader-code", "/");
    let good = ask("card/light.png", "after", [0.1, 0.6, 0.3, 0.2], "Too tight");

    let answer = say(&run, "notes", None, &[], &good);
    assert_eq!(answer.status, 401, "without a session: {}", answer.text());
    let elsewhere = [("Origin", "https://elsewhere.test")];
    let answer = say(&run, "notes", Some(&writer), &elsewhere, &good);
    assert_eq!(answer.status, 403, "from another site: {}", answer.text());
    let answer = say(&run, "notes", Some(&reader), &[], &good);
    assert_eq!(answer.status, 403, "a reader: {}", answer.text());
    assert!(answer.text().contains("write access"), "{}", answer.text());
    for (why, body) in [
        (
            "no words",
            ask("card/light.png", "after", [0.1, 0.6, 0.3, 0.2], "  "),
        ),
        (
            "an empty region",
            ask("card/light.png", "after", [0.1, 0.6, 0.0, 0.2], "x"),
        ),
        (
            "a region off the picture",
            ask("card/light.png", "after", [0.9, 0.6, 0.3, 0.2], "x"),
        ),
        ("a moment of a still", {
            let mut body = good.clone();
            body["time"] = json!(1.0);
            body
        }),
    ] {
        let answer = say(&run, "notes", Some(&writer), &[], &body);
        assert_eq!(answer.status, 400, "{why}: {}", answer.text());
    }
    let missing = ask("nothing.png", "after", [0.1, 0.1, 0.1, 0.1], "x");
    let answer = say(&run, "notes", Some(&writer), &[], &missing);
    assert_eq!(
        answer.status,
        409,
        "a picture the run lacks: {}",
        answer.text()
    );

    let answer = say(&run, "notes", Some(&writer), &[], &good);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let note = answer.json()["note"].clone();
    assert_eq!(note["by"], "writer", "{note:#}");
    assert_eq!(note["state"], "open", "{note:#}");
    assert_eq!(note["run"], run.as_str(), "{note:#}");
    assert_eq!(note["head"], commit("a120"), "{note:#}");
    let snapshot = live("/owner/review/pull/120", &[]).json();
    assert_eq!(snapshot["notes"][0]["words"], "Too tight", "{snapshot:#}");
    assert_eq!(review_of(120)["notes"][0]["id"], note["id"]);
}

pub fn an_open_note_makes_its_picture_need_change_and_fails_the_check_run() {
    let head = commit("a121");
    webhook(
        "pull_request",
        &pull_request("synchronize", 121, "notes/check", &head),
    );
    let job = Job::pull("owner/review", 121, "notes/check").at(&head, 1121);
    let (look, files) = one_still(b"check before", b"check after");
    let run = proven(&job, &look, &files, &json!({}));
    let writer = sign_in("writer-code", "/");
    // Said to look right first; a note then says what should change, which outweighs it.
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    published(121);
    assert_eq!(check_run(&head).state(), "success");

    let id = noted(&run, "The button text is cut off");
    let review = published(121);
    assert_eq!(review["state"], "needs_change", "{review:#}");
    assert_eq!(
        review["pictures"][0]["standing"], "needs_change",
        "{review:#}"
    );
    let check = check_run(&head);
    assert_eq!(check.state(), "failure", "{:?}", check.writes);
    let summary = check.field("output")["summary"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(summary.contains("card/light.png"), "{summary}");
    assert!(summary.contains("The button text is cut off"), "{summary}");

    // Resolving the last note: the note took the looks right back, so the picture waits again.
    let answer = resolve(&id, Some(&writer), &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let review = published(121);
    assert_eq!(review["state"], "waits", "{review:#}");
    assert!(review["notes"].as_array().is_none_or(Vec::is_empty));
    let check = check_run(&head);
    assert_ne!(check.state(), "failure", "{:?}", check.writes);
    let summary = check.field("output")["summary"].clone();
    assert!(
        !summary.as_str().unwrap().contains("cut off"),
        "{summary:#}"
    );
}

pub fn resolving_the_last_note_brings_a_picture_back_to_not_looked_at() {
    let job = Job::pull("owner/review", 128, "notes/back").at(&commit("a128"), 1128);
    let (look, files) = one_still(b"back before", b"back after");
    let run = proven(&job, &look, &files, &json!({}));
    let first = noted(&run, "Too dark");
    let second = noted(&run, "Too tight");
    let writer = sign_in("writer-code", "/");
    resolve(&first, Some(&writer), &[]);
    assert_eq!(
        review_of(128)["state"],
        "needs_change",
        "one note is still open"
    );
    resolve(&second, Some(&writer), &[]);
    let review = review_of(128);
    assert_eq!(review["state"], "waits", "{review:#}");
    assert_eq!(review["pictures"][0]["standing"], "waits", "{review:#}");
}

pub fn an_open_note_follows_the_work_until_a_writer_resolves_it() {
    let first = Job::pull("owner/review", 122, "notes/follow").at(&commit("a122"), 1122);
    let (look, files) = one_still(b"follow before", b"follow after");
    let run = proven(&first, &look, &files, &json!({}));
    let id = noted(&run, "More room around the button");

    // The agent changed the picture: the note still shows, from the run it was made on, and
    // the picture needs change until a person resolves it.
    let (fixed, fixed_files) = one_still(b"follow before", b"follow after, with room");
    proven(
        &first.at(&commit("b122"), 2122),
        &fixed,
        &fixed_files,
        &json!({}),
    );
    let review = review_of(122);
    assert_eq!(review["head"], commit("b122"), "{review:#}");
    assert_eq!(review["state"], "needs_change", "{review:#}");
    assert!(review["pictures"][0]["verdict"].is_null(), "{review:#}");
    assert_eq!(review["notes"][0]["id"], id.as_str(), "{review:#}");
    // It changed since the note, so the review says to look at it again.
    assert_eq!(
        review.pointer("/pictures/0/changed_since/notes/0"),
        Some(&json!(id)),
        "{review:#}"
    );
    let snapshot = live("/owner/review/pull/122", &[]).json();
    assert_eq!(snapshot["notes"][0]["run"], run.as_str(), "{snapshot:#}");

    let reader = sign_in("reader-code", "/");
    let answer = resolve(&id, Some(&reader), &[]);
    assert_eq!(answer.status, 403, "a reader: {}", answer.text());
    let answer = resolve(&id, None, &[]);
    assert_eq!(answer.status, 401, "{}", answer.text());
    let writer = sign_in("writer-code", "/");
    let answer = resolve(&id, Some(&writer), &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json()["note"]["resolved_by"], "writer");
    assert_eq!(
        review_of(122)["state"],
        "waits",
        "its new content waits for a look"
    );
    let snapshot = live("/owner/review/pull/122", &[]).json();
    assert!(
        snapshot["notes"].as_array().is_none_or(Vec::is_empty),
        "{snapshot:#}"
    );
}

pub fn a_cli_token_reads_but_never_writes() {
    let job = Job::pull("owner/review", 123, "notes/token").at(&commit("a123"), 1123);
    let (look, files) = one_still(b"token before", b"token after");
    let run = proven(&job, &look, &files, &weakened());
    let id = noted(&run, "A note");
    // An admin's token: what they may do in a browser, their token can never do.
    let token = cli_token("admin");
    let auth = format!("Bearer {token}");
    let bearer = [("Authorization", auth.as_str())];
    let admin = sign_in("admin-code", "/");
    for cookie in [None, Some(admin.as_str())] {
        let answer = say(
            &run,
            "verdicts",
            cookie,
            &bearer,
            &looks_right("card/light.png"),
        );
        assert_eq!(answer.status, 403, "a verdict: {}", answer.text());
        let body = ask("card/light.png", "after", [0.1, 0.1, 0.2, 0.2], "x");
        let answer = say(&run, "notes", cookie, &bearer, &body);
        assert_eq!(answer.status, 403, "a note: {}", answer.text());
        let answer = resolve(&id, cookie, &bearer);
        assert_eq!(answer.status, 403, "a resolve: {}", answer.text());
        let answer = say(&run, "accept", cookie, &bearer, &json!({}));
        assert_eq!(answer.status, 403, "an accept: {}", answer.text());
    }
    // Nor does it open a CI run: it opens only its person's local runs.
    let answer = api(
        "POST",
        "/api/v2/runs",
        &token,
        Some(job.opening(&["screens"]).to_string().into_bytes()),
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert!(answer.text().contains("local run"), "{}", answer.text());
    let review = review_of(123);
    assert!(review["pictures"][0]["verdict"].is_null(), "{review:#}");
    assert!(review["accept"].is_null(), "{review:#}");
    assert_eq!(review["notes"].as_array().map(Vec::len), Some(1));

    // It reads what waits.
    let answer = feedback(&token, "owner/review", "notes/token");
    assert_eq!(answer.status, 200, "{}", answer.text());
}

pub fn the_cli_signs_in_through_the_host_with_githubs_device_flow() {
    let job = Job::push("owner/secret", "notes/device");
    let run = job.open(&["tests"]);
    job.done(&run.id, &[entry("tests", "passed")], &[]);

    let answer = request("POST", "/api/v2/login/device", &[], Some(b"{}".to_vec()));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let device = answer.json();
    assert_eq!(
        device["verification_uri"],
        "https://github.com/login/device"
    );
    let code = device["user_code"].as_str().unwrap();
    let body = json!({"device_code": device["device_code"]}).to_string();
    let poll = || {
        request(
            "POST",
            "/api/v2/login/token",
            &[("Content-Type", "application/json")],
            Some(body.clone().into_bytes()),
        )
    };
    let answer = poll();
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json()["pending"], true, "{}", answer.text());
    world().github.approve(code, "reader");
    let answer = poll();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let signed = answer.json();
    assert_eq!(signed["login"], "reader");
    let token = signed["token"].as_str().unwrap().to_owned();
    assert!(token.starts_with("fzh_"), "{token}");
    // The device code signs in once.
    assert_eq!(poll().status, 400);

    // It reads the works of repositories its person may read, and no other.
    let answer = feedback(&token, "owner/secret", "notes/device");
    assert_eq!(answer.status, 200, "{}", answer.text());
    let read = answer.json();
    assert_eq!(read["work"]["branch"], "notes/device", "{read:#}");
    assert_eq!(
        read["url"],
        format!("{}/owner/secret/work/notes/device", world().worker.url)
    );
    let stranger = cli_token("stranger");
    let answer = feedback(&stranger, "owner/secret", "notes/device");
    assert_eq!(answer.status, 404, "{}", answer.text());
    let answer = get("/api/v2/work/owner/secret/notes/device", &[]);
    assert_eq!(answer.status, 401, "{}", answer.text());
    let answer = feedback("fzh_forged", "owner/secret", "notes/device");
    assert_eq!(answer.status, 401, "{}", answer.text());
    let answer = feedback(&token, "owner/secret", "notes/unknown");
    assert_eq!(answer.status, 404, "{}", answer.text());

    // Logging out ends it on the host.
    let answer = api("DELETE", "/api/v2/login", &token, None);
    assert_eq!(answer.status, 204, "{}", answer.text());
    let answer = feedback(&token, "owner/secret", "notes/device");
    assert_eq!(answer.status, 401, "{}", answer.text());
}

pub fn the_cli_reads_open_notes_with_their_pictures() {
    let job = Job::pull("owner/review", 124, "notes/read").at(&commit("a124"), 1124);
    let (look, files) = one_still(b"read before", b"read after");
    let run = proven(&job, &look, &files, &json!({}));
    let id = noted(&run, "The title wraps");
    let token = cli_token("reader");
    let answer = feedback(&token, "owner/review", "notes/read");
    assert_eq!(answer.status, 200, "{}", answer.text());
    let read = answer.json();
    let noted = &read["notes"][0];
    assert_eq!(noted["note"]["id"], id.as_str(), "{read:#}");
    assert_eq!(noted["note"]["words"], "The title wraps", "{read:#}");
    assert_eq!(noted["kind"], "still", "{read:#}");
    assert_eq!(read["review"]["notes"][0]["id"], id.as_str(), "{read:#}");
    for (side, bytes) in [
        ("before", b"read before".as_slice()),
        ("after", b"read after".as_slice()),
    ] {
        let path = noted[side].as_str().unwrap();
        let answer = api(
            "GET",
            &format!("/api/v2/runs/{run}/files/{path}"),
            &token,
            None,
        );
        assert_eq!(answer.status, 200, "{side}: {}", answer.text());
        assert_eq!(answer.body, bytes, "{side}");
        assert_eq!(answer.header("content-type"), Some("image/png"));
    }
    // Only pictures and films, and only with a token.
    let answer = api(
        "GET",
        &format!("/api/v2/runs/{run}/files/outputs/screens.log"),
        &token,
        None,
    );
    assert_eq!(answer.status, 404, "{}", answer.text());
    let path = noted["after"].as_str().unwrap();
    let answer = get(&format!("/api/v2/runs/{run}/files/{path}"), &[]);
    assert_eq!(answer.status, 401, "{}", answer.text());
}

/// The point at fractions `(fx, fy)` of the drawing layer on `side` of the stage, in page
/// pixels.
pub fn point_on(browser: &mut browser::Browser, side: &str, fx: f64, fy: f64) -> (f64, f64) {
    let rect = browser.eval(&format!(
        r#"(() => {{ const r = document.querySelector('[data-draw="{side}"]').getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; }})()"#
    ));
    let n = |i: usize| rect[i].as_f64().unwrap();
    (n(0) + n(2) * fx, n(1) + n(3) * fy)
}

/// Draws a region on `side` from `(x0, y0)` to `(x1, y1)` in fractions, writes `words` and
/// adds the note, `both` ticking "on both sides" first.
pub fn draw_note(
    browser: &mut browser::Browser,
    side: &str,
    region: [f64; 4],
    words: &str,
    both: bool,
) {
    browser.wait_for(&format!(
        r#"!!document.querySelector('[data-draw="{side}"].can')"#
    ));
    // A mouse reaches only what is on the screen.
    browser.eval(&format!(
        r#"document.querySelector('[data-draw="{side}"]').scrollIntoView({{block: "center"}})"#
    ));
    let [x0, y0, x1, y1] = region;
    let from = point_on(browser, side, x0, y0);
    let to = point_on(browser, side, x1, y1);
    browser.drag(from, to);
    browser.wait_for("!!document.querySelector('form[data-compose]')");
    if both {
        browser.eval("document.querySelector('[data-both]').click()");
    }
    browser.eval("document.querySelector('[data-words]').focus()");
    browser.type_text(words);
    browser.eval("document.querySelector('[data-add-note]').click()");
    browser.wait_for(
        "!document.querySelector('form[data-compose]') || !!document.querySelector('.verdict .error')",
    );
    let error = browser.eval("document.querySelector('.verdict .error')?.textContent ?? ''");
    assert_eq!(error, json!(""), "the note was refused");
    // The page shows the note at once; it is the host's once it no longer waits for its answer.
    browser.wait_for("!document.querySelector('[data-note^=\"pending-\"]')");
}

/// The open notes of the work at `path`, as its page gets them.
fn notes_of(path: &str) -> Vec<Value> {
    live(path, &[]).json()["notes"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn close(a: &Value, b: f64) -> bool {
    (a.as_f64().unwrap() - b).abs() < 0.02
}

pub fn a_note_drawn_on_the_page_is_saved_and_shows_in_another_tab() {
    review_with_pictures(125, "notes/draw", &json!({}));
    let url = format!("{}/owner/review/pull/125#review", world().worker.url);
    let mut browser = browser::Browser::start();
    browser.sign_in(&world().worker.url, &sign_in("writer-code", "/"));
    let first = browser.open(&url);
    browser.wait_for(&verdict_shows("none"));
    let second = browser.open(&url);
    browser.wait_for(&verdict_shows("none"));
    browser.eval("window.stayed = true");
    // Needs change is not a button: a note says it.
    assert_eq!(
        browser.eval(r#"!!document.querySelector('button[data-say="needs_change"]')"#),
        json!(false)
    );

    browser.on(&first);
    draw_note(
        &mut browser,
        "after",
        [0.1, 0.6, 0.4, 0.8],
        "The button text is cut off.",
        false,
    );
    let notes = notes_of("/owner/review/pull/125");
    assert_eq!(notes.len(), 1, "{notes:#?}");
    let note = &notes[0];
    assert_eq!(note["side"], "after", "{note:#}");
    assert_eq!(note["picture"], "card/light.png", "{note:#}");
    assert_eq!(note["words"], "The button text is cut off.", "{note:#}");
    let region = &note["region"];
    assert!(
        close(&region["x"], 0.1)
            && close(&region["y"], 0.6)
            && close(&region["w"], 0.3)
            && close(&region["h"], 0.2),
        "{region:#}"
    );

    // The picture needs change now. The other tab shows the note numbered, on its side, and in
    // the list, without a reload.
    browser.wait_for(&verdict_shows("needs_change"));
    browser.on(&second);
    browser
        .wait_for(r#"!!document.querySelector('[data-draw="after"] [data-region][data-n="1"]')"#);
    assert_eq!(
        browser.eval(r#"!!document.querySelector('[data-draw="before"] [data-region]')"#),
        json!(false)
    );
    browser.wait_for("document.querySelector('[data-notes]')?.textContent.includes('cut off')");

    // On both sides, drawn on the before.
    draw_note(
        &mut browser,
        "before",
        [0.5, 0.1, 0.9, 0.3],
        "The title moved.",
        true,
    );
    browser.on(&first);
    browser.wait_for(r#"document.querySelectorAll('[data-region][data-n="2"]').length === 2"#);
    let both = notes_of("/owner/review/pull/125")
        .into_iter()
        .find(|n| n["words"] == "The title moved.")
        .unwrap();
    assert_eq!(both["side"], "both", "{both:#}");

    browser.on(&second);
    browser.wait_for(&verdict_shows("needs_change"));
    browser.wait_for(r#"document.querySelector('[data-picture="screens/card/light.png"]').dataset.verdict === "needs_change""#);

    // Resolve in one tab; it leaves the other, where the other note still says needs change.
    browser.eval(
        "document.querySelector('[data-notes] li[data-n=\"1\"] button[data-resolve]').click()",
    );
    browser.on(&first);
    browser.wait_for(
        r#"!document.querySelector('[data-region][data-says="The button text is cut off."]')"#,
    );
    browser.wait_for("!document.querySelector('[data-notes]').textContent.includes('cut off')");
    browser.wait_for(&verdict_shows("needs_change"));
    browser.on(&second);
    assert_eq!(
        browser.eval("window.stayed === true"),
        json!(true),
        "no reload"
    );
}

pub fn a_film_note_takes_the_moment_of_the_film_clock() {
    review_with_pictures(126, "notes/film", &json!({}));
    let url = format!("{}/owner/review/pull/126#review", world().worker.url);
    let mut browser = browser::Browser::start();
    browser.sign_in(&world().worker.url, &sign_in("writer-code", "/"));
    browser.open(&url);
    browser.wait_for(&verdict_shows("none"));
    browser.eval(r#"document.querySelector('[data-picture="screens/checkout.webm"]').click()"#);
    browser.wait_for(&loaded("video", "after"));
    browser.eval(r#"document.querySelector('[data-seek]').click()"#);
    browser.wait_for("document.querySelector('[data-clock]').textContent.startsWith('1.00')");
    draw_note(
        &mut browser,
        "after",
        [0.2, 0.6, 0.6, 0.85],
        "The total jumps here.",
        false,
    );
    let note = notes_of("/owner/review/pull/126").remove(0);
    assert_eq!(note["picture"], "checkout.webm", "{note:#}");
    assert!(close(&note["time"], 1.0), "{note:#}");
    browser.wait_for("document.querySelector('[data-notes]').textContent.includes('1.00 s')");
}

pub fn an_old_note_shows_dashed_with_its_run_on_a_later_run() {
    let (job, run) = review_with_pictures(127, "notes/old", &json!({}));
    noted(&run, "Spacing grew between the rows");
    // A later push with the same pictures: the note is from the earlier run.
    let later = job.at(&commit("b127"), 2127);
    let next = later.open(&["screens"]);
    run_with_pictures(&later, &next.id);
    let url = format!("{}/owner/review/pull/127#review", world().worker.url);
    let mut browser = browser::Browser::start();
    browser.sign_in(&world().worker.url, &sign_in("writer-code", "/"));
    browser.open(&url);
    browser.wait_for(&format!(
        r#"document.querySelector('[data-run]')?.dataset.run === "{}""#,
        next.id
    ));
    // The page opens on what waits for a look; the noted picture needs change.
    browser.eval(r#"document.querySelector('[data-picture="screens/card/light.png"]').click()"#);
    browser.wait_for(
        r#"!!document.querySelector('[data-draw="after"] [data-region][data-old="true"]')"#,
    );
    browser.wait_for(r#"document.querySelector('[data-notes] li[data-old="true"]')?.textContent.includes('a127000')"#);
    // A note can be started from the keyboard too: on the whole picture. The control shows
    // once the page knows the viewer may write, which it asks for after the snapshot.
    browser.wait_for("!!document.querySelector('button[data-whole]')");
    browser.eval("document.querySelector('button[data-whole]').focus()");
    browser.press(" ");
    browser.wait_for("!!document.querySelector('form[data-compose]')");
}

/// Pictures of notes on the page for a person to look at: an old note from an earlier push,
/// a region being written, and the notes with the picture said to need change, light, dark
/// and at phone width. Part of the ignored `pictures`.
pub fn pictures(shoot: &dyn Fn(&mut browser::Browser, &str)) {
    let (job, run) = review_with_pictures(191, "notes/shots", &json!({}));
    noted(
        &run,
        "The button text is cut off: it should fit on one line.",
    );
    let later = job.at(&commit("b191"), 2191);
    let next = later.open(&["screens"]);
    run_with_pictures(&later, &next.id);
    let url = format!("{}/owner/review/pull/191#review", world().worker.url);
    let mut writer = browser::Browser::start();
    writer.sign_in(&world().worker.url, &sign_in("writer-code", "/"));
    writer.open(&url);
    writer.view(1280, 900, false, false);
    writer.wait_for(&format!(
        r#"document.querySelector('[data-run]')?.dataset.run === "{}""#,
        next.id
    ));
    writer.eval(r#"document.querySelector('[data-picture="screens/card/light.png"]').click()"#);
    writer.wait_for(&loaded("img", "after"));
    writer.wait_for(r#"!!document.querySelector('[data-draw="after"].can')"#);
    shoot(&mut writer, "notes-light-old");
    writer.eval(
        r#"document.querySelector('[data-draw="before"]').scrollIntoView({block: "center"})"#,
    );
    let from = point_on(&mut writer, "before", 0.55, 0.12);
    let to = point_on(&mut writer, "before", 0.92, 0.32);
    writer.drag(from, to);
    writer.wait_for("!!document.querySelector('form[data-compose]')");
    writer.eval("document.querySelector('[data-both]').click()");
    writer.type_text("The title sits lower than before; keep it where it was.");
    shoot(&mut writer, "notes-light-compose");
    writer.eval("document.querySelector('[data-add-note]').click()");
    writer.wait_for(r#"document.querySelectorAll('[data-region][data-n="2"]').length === 2"#);
    writer.wait_for(&verdict_shows("needs_change"));
    for dark in [false, true] {
        writer.view(1280, 900, false, dark);
        let scheme = if dark { "dark" } else { "light" };
        shoot(&mut writer, &format!("notes-{scheme}-needs-change"));
    }
    writer.view(390, 844, true, false);
    shoot(&mut writer, "notes-phone-light");
    writer.view(390, 844, true, true);
    shoot(&mut writer, "notes-phone-dark");
}

pub(crate) fn looks_right_resolves_the_pictures_open_notes() {
    let job = Job::pull("owner/review", 166, "notes/looks-right").at(&commit("a166"), 1166);
    let (look, files) = one_still(b"settle before", b"settle after");
    let run = proven(&job, &look, &files, &json!({}));
    let id = noted(&run, "Too tight");
    assert_eq!(
        review_of(166).pointer("/state"),
        Some(&json!("needs_change")),
        "the note holds it"
    );

    // Saying it looks right settles what the note asked: the note is resolved, by them.
    let writer = sign_in("writer-code", "/");
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    let review = review_of(166);
    assert_eq!(
        review.pointer("/state"),
        Some(&json!("approved")),
        "{review:#}"
    );
    let snapshot = live("/owner/review/pull/166", &[]).json();
    let open = snapshot
        .pointer("/notes")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    assert_eq!(open, 0, "no open note left: {snapshot:#}");
    let resolved = answer.json();
    assert_eq!(
        resolved.pointer("/resolved/0/id"),
        Some(&json!(id)),
        "the answer names the note it resolved: {resolved:#}"
    );
    assert_eq!(
        resolved.pointer("/resolved/0/resolved_by"),
        Some(&json!("writer")),
        "{resolved:#}"
    );
}

pub(crate) fn a_note_on_a_change_is_one_note_on_each_of_its_pictures() {
    let job = Job::pull("owner/review", 320, "notes/change").at(&commit("a320"), 1320);
    let files = vec![
        (
            "looks/screens/before/card/light.png",
            b"change light before".to_vec(),
        ),
        (
            "looks/screens/after/card/light.png",
            b"change light after".to_vec(),
        ),
        (
            "looks/screens/before/card/dark.png",
            b"change dark before".to_vec(),
        ),
        (
            "looks/screens/after/card/dark.png",
            b"change dark after".to_vec(),
        ),
    ];
    let look = look_of(
        "screens",
        &[
            still(
                "card/light.png",
                "changed",
                Some(files[0].0),
                Some(files[1].0),
            ),
            still(
                "card/dark.png",
                "changed",
                Some(files[2].0),
                Some(files[3].0),
            ),
        ],
    );
    let run = proven(&job, &look, &files, &json!({}));
    let writer = sign_in("writer-code", "/");
    // A picture the run does not have is refused, so a note never covers what nobody saw.
    let mut body = ask("card/light.png", "after", [0.0, 0.0, 1.0, 1.0], "Too loud");
    body["also"] = json!(["card/gone.png"]);
    let answer = say(&run, "notes", Some(&writer), &[], &body);
    assert_eq!(answer.status, 409, "{}", answer.text());
    body["also"] = json!(["card/dark.png"]);
    let answer = say(&run, "notes", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let id = answer.json()["note"]["id"].as_str().unwrap().to_owned();
    let review = review_of(320);
    let standings: Vec<&Value> = review["pictures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["standing"])
        .collect();
    assert_eq!(
        standings,
        [&json!("needs_change"), &json!("needs_change")],
        "{review:#}"
    );
    assert_eq!(
        review["notes"].as_array().map_or(0, Vec::len),
        1,
        "{review:#}"
    );

    // Looks right on the picture it was made on settles the note, for all of them.
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(
        answer.json().pointer("/resolved/0/id"),
        Some(&json!(id)),
        "{}",
        answer.text()
    );
    let snapshot = live("/owner/review/pull/320", &[]).json();
    let open = snapshot
        .pointer("/notes")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    assert_eq!(open, 0, "{snapshot:#}");
}

/// Looks right on one of the other pictures a note on a change is on takes that picture off the
/// note, which stays open on the rest: one picture judged apart settles nothing of the others.
pub(crate) fn looks_right_on_a_picture_split_off_a_note_leaves_it_on_the_others() {
    let job = Job::pull("owner/review", 321, "notes/split").at(&commit("a321"), 1321);
    let names = ["a", "b", "c", "d", "e"].map(|n| format!("card/{n}.png"));
    let files: Vec<(String, Vec<u8>)> = names
        .iter()
        .flat_map(|name| {
            ["before", "after"].map(|side| {
                (
                    format!("looks/screens/{side}/{name}"),
                    format!("split {name} {side}").into_bytes(),
                )
            })
        })
        .collect();
    let stills: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(k, name)| {
            still(
                name,
                "changed",
                Some(&files[2 * k].0),
                Some(&files[2 * k + 1].0),
            )
        })
        .collect();
    // A picture only the change has, with no before to mark.
    let mut files = files;
    files.push((
        "looks/screens/after/card/added.png".to_owned(),
        b"split added".to_vec(),
    ));
    let mut stills = stills;
    stills.push(still("card/added.png", "new", None, Some(&files[10].0)));
    let look = look_of("screens", &stills);
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(p, b)| (p.as_str(), b.clone())).collect();
    let run = proven(&job, &look, &files, &json!({}));
    let writer = sign_in("writer-code", "/");
    // Every picture a note is on has the side it marks.
    let mut body = ask(&names[0], "both", [0.0, 0.0, 1.0, 1.0], "Too loud");
    body["also"] = json!(["card/added.png"]);
    let answer = say(&run, "notes", Some(&writer), &[], &body);
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert!(
        answer.text().contains("card/added.png has no"),
        "{}",
        answer.text()
    );

    let mut body = ask(&names[0], "after", [0.0, 0.0, 1.0, 1.0], "Too loud");
    body["also"] = json!(names[1..]);
    let answer = say(&run, "notes", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let id = answer.json()["note"]["id"].as_str().unwrap().to_owned();

    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right(&names[2]),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    let said = answer.json();
    assert!(
        said.pointer("/resolved")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty),
        "nothing resolved: {said:#}"
    );
    assert_eq!(
        said.pointer("/narrowed/0/also"),
        Some(&json!([&names[1], &names[3], &names[4]])),
        "the answer names the note without the picture: {said:#}"
    );

    let snapshot = live("/owner/review/pull/321", &[]).json();
    let notes = snapshot["notes"].as_array().cloned().unwrap_or_default();
    assert_eq!(notes.len(), 1, "the note stays open: {snapshot:#}");
    assert_eq!(notes[0]["id"], json!(id), "{snapshot:#}");
    assert_eq!(
        notes[0]["also"],
        json!([&names[1], &names[3], &names[4]]),
        "{snapshot:#}"
    );
    let review = review_of(321);
    let standings: Vec<(String, String)> = review["pictures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap_or_default().to_owned(),
                p["standing"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    let needs: Vec<&str> = standings
        .iter()
        .filter(|(_, s)| s == "needs_change")
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(
        needs,
        [&names[0], &names[1], &names[3], &names[4]],
        "the note holds the other four: {review:#}"
    );
}

pub(crate) fn a_note_takes_back_the_looks_right_on_its_picture() {
    // A note says the picture is not right now, so the looks right on it goes: it does not
    // stand beside the note, nor come back when the note is resolved.
    let job = Job::pull("owner/review", 146, "notes/takes-back").at(&commit("a146"), 1146);
    let (look, files) = one_still(b"taken back before", b"taken back after");
    let run = proven(&job, &look, &files, &json!({}));
    let writer = sign_in("writer-code", "/");
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(
        review_of(146).pointer("/state"),
        Some(&json!("approved")),
        "the looks right approves"
    );

    let id = noted(&run, "On second look, too tight");
    let snapshot = live("/owner/review/pull/146", &[]).json();
    let verdicts = snapshot
        .pointer("/verdicts")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    assert_eq!(verdicts, 0, "the looks right is gone: {snapshot:#}");
    assert_eq!(
        review_of(146).pointer("/state"),
        Some(&json!("needs_change")),
        "the note needs a change"
    );

    let answer = resolve(&id, Some(&writer), &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let review = review_of(146);
    assert_eq!(
        review.pointer("/state"),
        Some(&json!("waits")),
        "it waits for a look again: {review:#}"
    );
}

/// Edits note `id` as the page does: `PATCH` with the session `cookie`.
pub(crate) fn edit(id: &str, cookie: Option<&str>, body: &Value) -> Answer {
    let origin = world().worker.url.clone();
    let mut all: Vec<(&str, &str)> =
        vec![("Origin", &origin), ("Content-Type", "application/json")];
    if let Some(cookie) = cookie {
        all.push(("Cookie", cookie));
    }
    let path = format!("/api/v2/notes/{id}");
    request("PATCH", &path, &all, Some(body.to_string().into_bytes()))
}

/// The words of the work's open notes on pull `pull`, by id.
fn words_of(pull: u64) -> std::collections::BTreeMap<String, String> {
    let snapshot = live(&format!("/owner/review/pull/{pull}"), &[]).json();
    snapshot
        .pointer("/notes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|n| {
            Some((
                n.pointer("/id")?.as_str()?.to_owned(),
                n.pointer("/words")?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

pub(crate) fn a_note_is_edited_alone_or_with_the_notes_made_from_it() {
    let job = Job::pull("owner/review", 144, "notes/edit").at(&commit("a144"), 1144);
    let (look, files) = one_still(b"edit before", b"edit after");
    let run = proven(&job, &look, &files, &json!({}));
    let first = noted(&run, "Too tight");
    let writer = sign_in("writer-code", "/");

    // A note made from another keeps the link, so an edit can reach both.
    let mut body = ask("card/light.png", "both", [0.1, 0.6, 0.3, 0.2], "Too tight");
    body["link"] = json!(first);
    let answer = say(&run, "notes", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let made = answer.json();
    let second = made
        .pointer("/note/id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_default();
    assert_eq!(made.pointer("/note/link"), Some(&json!(first)), "{made:#}");

    let answer = edit(&second, None, &json!({"words": "x"}));
    assert_eq!(answer.status, 401, "without a session: {}", answer.text());
    let reader = sign_in("reader-code", "/");
    let answer = edit(&second, Some(&reader), &json!({"words": "x"}));
    assert_eq!(answer.status, 403, "a reader: {}", answer.text());

    let answer = edit(
        &second,
        Some(&writer),
        &json!({"words": "Too tight, and too dark"}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let words = words_of(144);
    assert_eq!(
        words.get(&first).map(String::as_str),
        Some("Too tight"),
        "only that note: {words:?}"
    );
    assert_eq!(
        words.get(&second).map(String::as_str),
        Some("Too tight, and too dark"),
        "{words:?}"
    );

    let answer = edit(
        &first,
        Some(&writer),
        &json!({"words": "More room", "linked": true}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let edited = answer
        .json()
        .pointer("/notes")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    assert_eq!(
        edited,
        2,
        "the note and the one made from it: {}",
        answer.text()
    );
    let words = words_of(144);
    for id in [&first, &second] {
        assert_eq!(
            words.get(id).map(String::as_str),
            Some("More room"),
            "{words:?}"
        );
    }

    let answer = edit(&first, Some(&writer), &json!({"words": "  "}));
    assert_eq!(answer.status, 400, "no words: {}", answer.text());
}

/// Resolving with `linked` resolves every open note linked with it, as the page's Resolve does:
/// a note made again on another variant is settled with the one it was made from.
pub(crate) fn resolving_a_note_with_linked_resolves_the_notes_made_from_it() {
    let job = Job::pull("owner/review", 167, "notes/resolve-linked").at(&commit("a167"), 1167);
    let (look, files) = one_still(b"resolve before", b"resolve after");
    let run = proven(&job, &look, &files, &json!({}));
    let first = noted(&run, "Too tight");
    let writer = sign_in("writer-code", "/");
    let mut body = ask("card/light.png", "both", [0.1, 0.6, 0.3, 0.2], "Too tight");
    body["link"] = json!(first);
    let answer = say(&run, "notes", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let lone = noted(&run, "Something else");

    let answer = resolving(&first, Some(&writer), &[], &json!({"linked": true}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let resolved = answer
        .json()
        .pointer("/notes")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    assert_eq!(
        resolved,
        2,
        "the note and the one made from it: {}",
        answer.text()
    );
    let words = words_of(167);
    assert_eq!(
        words.keys().collect::<Vec<_>>(),
        vec![&lone],
        "only the unlinked note stays open: {words:?}"
    );
}
