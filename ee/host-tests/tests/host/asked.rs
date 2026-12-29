//! What was asked of a work, from the block in its pull request's description: the page gets it
//! with where each part stands on what CI showed of the newest head, live as either moves. The
//! words are anyone's who may edit the description, so nothing in them says where a part stands,
//! and only who sees the work sees them.

use super::*;

use fearlezz_proof::asked::{Asked, Link, MAX_TEXT, Part};

pub(super) fn part(text: &str, links: &[&str]) -> Part {
    Part {
        links: links.iter().filter_map(|l| Link::parse(l)).collect(),
        ..Part::new(text)
    }
}

/// A list for `purpose`: a test shows its first part, a picture its second, nothing its third.
fn wanted(purpose: &str) -> String {
    let parts = vec![
        part("It saves", &["tests: saves"]),
        part("The card is light", &["screens: card/*"]),
        part("It says so", &[]),
    ];
    let purpose = purpose.to_owned();
    format!(
        "Why it is so.\n\n{}\nMore.\n",
        Asked { purpose, parts }.block()
    )
}

/// The `pull_request` webhook of `action`, with `body` as the description GitHub holds from then.
pub(super) fn described(action: &str, number: u64, branch: &str, head: &str, body: Option<&str>) {
    let mut payload = pull_request(action, number, branch, head);
    payload["pull_request"]["body"] = json!(body);
    let answer = webhook("pull_request", &payload);
    assert_eq!(answer.status, 202, "{}", answer.text());
}

pub(super) fn asked_of(path: &str) -> Value {
    let page = live(path, &[]);
    assert_eq!(page.status, 200, "{path}: {}", page.text());
    page.json()["what_for"].clone()
}

/// Where each part of `asked` stands.
pub(super) fn stands(asked: &Value) -> Vec<&str> {
    let parts = asked["parts"].as_array().unwrap();
    parts
        .iter()
        .map(|p| p["stands"]["standing"].as_str().unwrap_or("dropped"))
        .collect()
}

/// A CI run of `job` whose test `saves` fails without the change, beside one changed picture.
fn shows_both(job: &Job, picture: &[u8]) -> String {
    let (look, files) = one_still(b"card before", picture);
    let files: Vec<(&str, &[u8])> = files.iter().map(|(p, b)| (*p, b.as_slice())).collect();
    let run = job.open(&["tests", "screens"]);
    let answer = job.finished_with_look(&run.id, &entry("screens", "passed"), &files, &look);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for (_, bytes) in &files {
        job.send(bytes);
    }
    let mut tests = entry("tests", "passed");
    tests["red"] = json!({"verdict": "red", "tests": ["profile::saves"]});
    let checks = [tests, entry("screens", "passed")];
    let answer = job.close(&run.id, &checks, std::slice::from_ref(&look), &files);
    assert_eq!(answer.status, 200, "{}", answer.text());
    run.id
}

/// Each part stands on what CI showed of the head and what a person said of its pictures, and a
/// push starts it over: what an earlier commit showed never stands for the new one.
pub(crate) fn what_was_asked_stands_on_what_the_newest_head_showed() {
    review_proven();
    let (branch, page) = ("asked/stands", "/owner/review/pull/160");
    let head = commit("a160");
    let body = wanted("A profile saves");
    described("opened", 160, branch, &head, Some(&body));
    let asked = asked_of(page);
    assert_eq!(asked["purpose"], "A profile saves", "{asked:#}");
    assert_eq!(asked["head"], head.as_str(), "{asked:#}");
    assert_eq!(stands(&asked), ["nothing"; 3], "{asked:#}");
    let why = &asked["parts"][0]["stands"]["links"][0]["why"];
    assert_eq!(why, "its check has not ended yet", "{asked:#}");

    let job = Job::pull("owner/review", 160, branch).at(&head, 1160);
    let run = shows_both(&job, b"card after");
    observed_pull(160);
    let asked = asked_of(page);
    assert_eq!(stands(&asked), ["shown", "waits", "nothing"], "{asked:#}");
    let pictures = &asked["parts"][1]["pictures"];
    assert_eq!(pictures, &json!(["screens/card/light.png"]), "{asked:#}");

    // A person's looks right reaches an open page with the review it moves.
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}{page}", world().worker.url));
    browser.wait_for("document.querySelectorAll('[data-asked] [data-part]').length === 3");
    let marks = "[...document.querySelectorAll('[data-asked] [data-part]')].map((p) => p.dataset.part).join()";
    browser.wait_for(&format!("{marks} === 'shown,waits,nothing'"));
    let writer = sign_in("writer-code", "/");
    let answer = say(
        &run,
        "verdicts",
        Some(&writer),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(answer.status, 201, "{}", answer.text());
    browser.wait_for(&format!("{marks} === 'shown,shown,nothing'"));

    // The next push proves nothing yet, whatever the commit before it showed.
    let next = commit("b160");
    described("synchronize", 160, branch, &next, Some(&body));
    let asked = asked_of(page);
    assert_eq!(asked["head"], next.as_str(), "{asked:#}");
    assert_eq!(stands(&asked), ["nothing"; 3], "{asked:#}");

    // A test that fails there speaks against its part, at once while its run goes on.
    let job = job.at(&next, 2160);
    let run = job.open(&["tests", "screens"]);
    let failed = |when: &str| {
        let asked = asked_of(page);
        let why = &asked["parts"][0]["stands"]["links"][0]["why"];
        assert_eq!(why, "its check failed", "{when}: {asked:#}");
    };
    let answer = job.finished(&run.id, &entry("tests", "failed"), &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    failed("while the run goes on");
    let checks = [entry("tests", "failed"), entry("screens", "passed")];
    let answer = job.done(&run.id, &checks, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    failed("once it ended");
}

/// A leg that stopped without its proof shows nothing, so while another workflow run of the same
/// commit goes on, what the other leg showed is not the whole answer yet.
pub(crate) fn a_leg_that_stopped_shows_no_part_until_it_proved_again() {
    review_proven();
    let (branch, page) = ("asked/stopped", "/owner/review/pull/164");
    let head = commit("a164");
    let body = wanted("Two platforms");
    described("opened", 164, branch, &head, Some(&body));
    let legs = ["linux", "macos"];
    let linux = Job::pull("owner/review", 164, branch)
        .at(&head, 1164)
        .on("runner-linux")
        .leg("linux", &legs);
    let macos = linux.on("runner-macos").leg("macos", &legs);
    let mut tests = entry("tests", "passed");
    tests["red"] = json!({"verdict": "red", "tests": ["profile::saves"]});
    let proves = |job: &Job| {
        let run = job.open(&["tests"]);
        let leg = json!({"leg": job.leg.as_ref().unwrap().0});
        let answer = job.close_with(&run.id, std::slice::from_ref(&tests), &[], &[], &leg);
        assert_eq!(answer.status, 200, "{}", answer.text());
    };
    let yet = |when: &str| {
        let asked = asked_of(page);
        assert_eq!(stands(&asked), ["nothing"; 3], "{when}: {asked:#}");
        let why = &asked["parts"][0]["stands"]["links"][0]["why"];
        assert_eq!(why, "its check has not ended yet", "{when}: {asked:#}");
    };
    proves(&linux);
    let run = macos.open(&["tests"]);
    macos.picked_up("proof (macos)");

    // An edit starts another workflow run, which stops the first one.
    send_run(&workflow_run("requested", 2164, 1, branch, &head));
    macos.ended("proof (macos)");
    let ends = json!("cancelled");
    send_run(&workflow_run_ending(
        PROOF_WORKFLOW,
        "completed",
        ends,
        (1164, 1),
        branch,
        &head,
    ));
    observed_pull(164);
    let state = format!("SELECT state FROM runs WHERE id = '{}'", run.id);
    let state = world().worker.query(&state);
    assert_eq!(state[0]["state"], "cancelled", "{state:?}");
    yet("the next one plans");
    proves(&linux.at(&head, 2164));
    yet("its macOS leg waits for a machine");
    proves(&macos.at(&head, 2164));
    assert_eq!(stands(&asked_of(page))[0], "shown", "both proved it");
}

/// A split proof whose leg runs again with fewer checks keeps what its gate said of the others, on
/// the same commit.
pub(crate) fn a_leg_that_runs_again_keeps_what_the_gate_showed_of_its_other_checks() {
    review_proven();
    let (branch, page) = ("asked/split", "/owner/review/pull/163");
    let head = commit("a163");
    let parts = vec![
        part("It saves", &["tests: saves"]),
        part("It is tidy", &["fmt"]),
    ];
    let purpose = "A split proof".to_owned();
    let body = Asked { purpose, parts }.block();
    described("opened", 163, branch, &head, Some(&body));
    let linux = Job::pull("owner/review", 163, branch)
        .at(&head, 1163)
        .on("runner-linux")
        .leg("linux", &["linux", "macos"]);
    let mut tests = entry("tests", "passed");
    tests["red"] = json!({"verdict": "red", "tests": ["profile::saves"]});
    let checks = [tests, entry("fmt", "passed")];
    let run = linux.open(&["tests", "fmt"]);
    let answer = linux.close_with(&run.id, &checks, &[], &[], &json!({"leg": "linux"}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let yet = |when: &str| {
        let asked = asked_of(page);
        assert_eq!(stands(&asked), ["nothing"; 2], "{when}: {asked:#}");
        let why = &asked["parts"][0]["stands"]["links"][0]["why"];
        assert_eq!(why, "its check has not ended yet", "{when}: {asked:#}");
    };
    yet("the other platform waits for a machine");
    // The same check then runs there, where it may fail.
    let macos = linux.on("runner-macos").leg("macos", &["linux", "macos"]);
    let run = macos.open(&["tests"]);
    let asked = asked_of(page);
    assert_eq!(stands(&asked), ["nothing", "weak"], "{asked:#}");
    let answer = macos.close_with(&run.id, &checks[..1], &[], &[], &json!({"leg": "macos"}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(stands(&asked_of(page)), ["shown", "weak"], "both ended");

    let gate = linux.gate(&["linux", "macos"]);
    let run = gate.open(&[]);
    let answer = gate.done(&run.id, &checks, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(stands(&asked_of(page)), ["shown", "weak"], "the gate");

    let again = linux.again();
    again.open(&["fmt"]);
    observed_pull(163);
    let asked = asked_of(page);
    assert_eq!(stands(&asked), ["shown", "nothing"], "{asked:#}");
    let why = &asked["parts"][1]["stands"]["links"][0]["why"];
    assert_eq!(why, "its check has not ended yet", "{asked:#}");
}

/// The words follow the description as it is edited, with no CI run, as short plain lines, and
/// leave the page with their block, also once the pull request closed. Another pull request of the
/// branch never shows them.
pub(crate) fn an_edited_description_moves_what_was_asked_and_never_where_it_stands() {
    review_proven();
    let (branch, page) = ("asked/edits", "/owner/review/pull/161");
    let head = commit("a161");
    // A pull request without the block, as every one from before it.
    described("opened", 161, branch, &head, None);
    let snapshot = live(page, &[]).json();
    assert!(snapshot.get("what_for").is_none(), "{snapshot:#}");
    let job = Job::pull("owner/review", 161, branch).at(&head, 1161);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());

    let mut browser = browser::Browser::start();
    browser.open(&format!("{}{page}", world().worker.url));
    browser.wait_for(
        "!!document.querySelector('.wk-main') && !document.querySelector('[data-asked]')",
    );
    let long = "x".repeat(MAX_TEXT + 50);
    let body = format!(
        "<!-- fearlezz asked -->\r\nFor: <img src=x onerror=\"window.taken = true\">\r\n\r\n\
         1. It saves\r\n   - see: `tests: saves`\r\n   - standing: shown\r\n   - stands: {{\"standing\": \"shown\"}}\r\n\
         2. {long}\r\n   - dropped: later\r\n<!-- /fearlezz asked -->\r\n",
    );
    described("edited", 161, branch, &head, Some(&body));
    let asked = asked_of(page);
    assert_eq!(stands(&asked), ["nothing", "dropped"], "{asked:#}");
    let cut = asked["parts"][1]["text"].as_str().unwrap();
    assert_eq!(cut.chars().count(), MAX_TEXT + 1, "{asked:#}");
    // An open page draws the tag as text.
    browser.wait_for("document.querySelector('.wk-purpose')?.textContent.startsWith('<img')");
    assert_eq!(
        browser.eval("!window.taken && !document.querySelector('[data-asked] img')"),
        json!(true),
        "words, never markup"
    );

    // Words another version kept, which do not read back, keep no page from opening, and are
    // read anew from GitHub.
    let work = "repo = 'owner/review' AND pull = 161";
    let bad = format!("UPDATE works SET asked_shown = '{{\"x\": 1}}' WHERE {work}");
    world().worker.sql(&bad);
    let bad = "UPDATE pulls SET asked = 'nonsense' WHERE repo = 'owner/review' AND number = 161";
    world().worker.sql(bad);
    let opened = live(page, &[]);
    assert_eq!(opened.status, 200, "{}", opened.text());
    assert_eq!(opened.json()["what_for"], Value::Null, "left out");
    described("edited", 161, branch, &head, Some(&body));
    assert_eq!(stands(&asked_of(page)), ["nothing", "dropped"], "read anew");

    // Half a block is none, and taking it out takes the words off the open page.
    described(
        "edited",
        161,
        branch,
        &head,
        Some("<!-- fearlezz asked -->\nFor: half"),
    );
    assert_eq!(asked_of(page), Value::Null, "half a block");
    browser.wait_for("!document.querySelector('[data-asked]')");

    described("edited", 161, branch, &head, Some(&wanted("Closed later")));
    described("closed", 161, branch, &head, Some(&wanted("Closed later")));
    assert_eq!(asked_of(page)["purpose"], "Closed later", "once closed");
    described("edited", 161, branch, &head, Some("Nothing left."));
    assert_eq!(asked_of(page), Value::Null, "taken out once closed");

    // The branch's next pull request says its own words, or none.
    described(
        "edited",
        161,
        branch,
        &head,
        Some(&wanted("The first one's")),
    );
    assert_eq!(asked_of(page)["purpose"], "The first one's", "put back");
    browser.wait_for("document.querySelector('.wk-purpose')?.textContent === \"The first one's\"");
    // Until GitHub answers for it, a page opened meanwhile never shows the first one's.
    let failing = world()
        .github
        .fail("/repos/owner/review/pulls/162", github::Failure::Down);
    described("opened", 162, branch, &head, None);
    assert_eq!(asked_of("/owner/review/pull/162"), Value::Null, "another's");
    drop(failing);
    // Then a page that was open loses them too.
    described("edited", 162, branch, &head, None);
    browser.wait_for("!document.querySelector('[data-asked]')");
}

/// Who may not see the work never reads its words; a share link shows them, view only.
pub(crate) fn what_was_asked_is_seen_by_whoever_sees_the_work() {
    let (_, _) = share::shared_with_pictures(391, "share/asked");
    let page = "/owner/shared/pull/391";
    let mut payload = pull_request("edited", 391, "share/asked", &commit("s391"));
    payload["pull_request"]["head"]["repo"]["full_name"] = json!("owner/shared");
    payload["pull_request"]["body"] = json!(wanted("Only for who sees it"));
    payload["repository"]["full_name"] = json!("owner/shared");
    let answer = webhook("pull_request", &payload);
    assert_eq!(answer.status, 202, "{}", answer.text());

    let stranger = live(page, &[]);
    assert_eq!(stranger.status, 401, "{}", stranger.text());
    assert!(!stranger.text().contains("Only for"), "{}", stranger.text());
    let writer = sign_in("writer-code", "/");
    let seen = live(page, &[("Cookie", &writer)]).json();
    assert_eq!(
        seen["what_for"]["purpose"], "Only for who sees it",
        "{seen:#}"
    );

    let (path, _) = share::link(&writer, "share/asked");
    let shared = live(&path, &[]).json();
    assert_eq!(shared["what_for"], seen["what_for"], "{shared:#}");
    let mut browser = browser::Browser::start();
    browser.open(&format!("{}{path}", world().worker.url));
    browser.wait_for("!!document.querySelector('[data-asked]')");
    assert_eq!(
        browser.eval("document.querySelector('[data-part=waits]')?.textContent.includes('your look') ?? false"),
        json!(false),
        "a link gives nobody a look to say"
    );
}
