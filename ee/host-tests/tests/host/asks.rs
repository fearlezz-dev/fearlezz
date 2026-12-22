//! What a work asks of a person: a pull request the host proves puts a look at its pictures, an
//! accept of a weaker proof, a merge, or a stuck review into the space of each person with the
//! rights to answer it who works on its branch (a session there), else its author. The wait
//! follows where review stands, and closes once the work no longer asks it. A merge goes through
//! what the host owes GitHub and closes only once GitHub merged; a session marked full send
//! answers its work's asks by itself. Each test has a pull request and branch of its own.

use super::admin::{check_again, stuck_on_ci};
use super::fake_push::Subscriber;
use super::notes::cli_token;
use super::push::{FIREFOX, pushes_of, subscribe};
use super::space::{MINUTE, now_ms, sent, signal};
use super::*;

/// A session of `login` on branch `branch` of `owner/review`, as their companion says it.
fn works_on(login: &str, session: &str, branch: &str) {
    let token = cli_token(login);
    let place = json!({"kind": "started", "place": {"repository": "owner/review", "branch": branch, "folder": "review"}});
    sent(&token, &[signal(session, 1, now_ms() - MINUTE, place)]);
}

/// The open waits pull request `pull` of `owner/review` put in the inbox of the person whose
/// browser session `cookie` holds, each with the kind of its group.
fn asks_of(cookie: &str, pull: u64) -> Vec<(String, Value)> {
    let answer = get("/api/track/v1/inbox", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let inbox = answer.json();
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
                .filter(|w| w["work"]["repository"] == "owner/review" && w["work"]["pull"] == pull)
                .map(move |w| (kind.clone(), w.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The one open wait of `kind` pull request `pull` put in the inbox, once it is there.
fn ask(cookie: &str, pull: u64, kind: &str) -> Value {
    eventually(|| {
        let asks = asks_of(cookie, pull);
        match asks.iter().filter(|(k, _)| k == kind).collect::<Vec<_>>()[..] {
            [(_, wait)] => Ok(wait.clone()),
            _ => Err(format!("no one {kind} wait of pull {pull}: {asks:#?}")),
        }
    })
}

/// Answers wait `wait` as it now stands with `answer`, from the app's page.
fn answer(cookie: &str, wait: &Value, answer: &str, key: &str) -> Answer {
    let origin = world().worker.url.clone();
    let body = json!({"answer": answer, "version": wait["version"], "key": key});
    request(
        "POST",
        &format!("/api/track/v1/waits/{}/answer", wait["id"]),
        &[
            ("Cookie", cookie),
            ("Origin", &origin),
            ("Content-Type", "application/json"),
        ],
        Some(body.to_string().into_bytes()),
    )
}

/// A pull request `pull` of branch `branch` whose proof passed with nothing to look at: ready
/// to merge, as GitHub says it merges. Answers its head.
pub(crate) fn passed(pull: u64, branch: &str) -> String {
    let head = commit(&format!("a{pull}"));
    let job = Job::pull("owner/review", pull, branch).at(&head, pull);
    let (mut look, files) = one_still(b"same before", b"same before");
    look["items"][0]["change"] = json!("same");
    proven(&job, &look, &files, &json!({}));
    assert_eq!(
        review_of(pull)["state"],
        "approved",
        "its proof passed and every picture looks right"
    );
    head
}

pub(crate) fn a_passed_proof_with_pictures_waiting_opens_a_look_for_who_works_on_its_branch() {
    works_on("writer", "asks-look", "asks/look");
    let (_, run) = review_with_pictures(701, "asks/look", &json!({}));
    assert_eq!(
        review_of(701)["state"],
        "waits",
        "a picture waits for a look"
    );
    let writer = sign_in("writer-code", "/");
    let look = ask(&writer, 701, "look");
    let work = &look["work"];
    assert_eq!(
        work["head"],
        commit("a701"),
        "the head it asks about: {look:#}"
    );
    assert_eq!(work["path"], "/owner/review/pull/701", "its page: {look:#}");
    assert_eq!(work["branch"], "asks/look", "{look:#}");
    assert!(
        look["ask"]["words"].as_str().unwrap().contains("look"),
        "says what it asks: {look:#}"
    );
    // A look is given on the work's page, picture by picture, never by a yes in the inbox.
    let said = answer(&writer, &look, "yes", "asks-look-yes");
    assert_eq!(said.status, 409, "{}", said.text());
    assert!(
        said.text().contains("/owner/review/pull/701"),
        "{}",
        said.text()
    );
    // Nobody else works on the branch, and the pull request names no author.
    let admin = sign_in("admin-code", "/");
    assert!(asks_of(&admin, 701).is_empty(), "only who works on it");

    // Once every picture looks right the look settles.
    let review = review_of(701);
    for picture in review["pictures"].as_array().unwrap() {
        let body = json!({"check": picture["check"], "picture": picture["name"]});
        let given = say(&run, "verdicts", Some(&writer), &[], &body);
        assert_eq!(given.status, 201, "{}", given.text());
    }
    eventually(|| {
        let asks = asks_of(&writer, 701);
        if asks.iter().any(|(k, _)| k == "look") {
            Err(format!("the look still waits: {asks:#?}"))
        } else {
            Ok(())
        }
    });
}

pub(crate) fn running_the_fan_out_twice_changes_nothing() {
    works_on("writer", "asks-twice", "asks/twice");
    review_with_pictures(710, "asks/twice", &json!({}));
    let writer = sign_in("writer-code", "/");
    let first = ask(&writer, 710, "look");
    let _sweep = Sweep::hold();
    overdue_where("repo = 'owner/review' AND pull = 710");
    let swept = _sweep.run();
    assert_eq!(swept.status, 200, "{}", swept.text());
    observed_pull(710);
    let answer = check_again(&writer, "asks/twice");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        asks_of(&writer, 710),
        [("look".to_owned(), first)],
        "the same one wait, at the same version"
    );
}

pub(crate) fn a_weaker_proof_opens_an_accept_for_an_admin_which_closes_once_accepted() {
    works_on("admin", "asks-accept", "asks/accept");
    works_on("writer", "asks-accept-writer", "asks/accept");
    let head = commit("a702");
    let job = Job::pull("owner/review", 702, "asks/accept")
        .at(&head, 1702)
        .on("runner-702");
    let (mut look, files) = one_still(b"accept same", b"accept same");
    look["items"][0]["change"] = json!("same");
    proven(&job, &look, &files, &weakened());
    world().github.job_ended(
        "owner/review",
        1702,
        17021,
        "proof",
        "runner-702",
        "failure",
    );
    assert_eq!(
        review_of(702)["state"],
        "failed",
        "its weakenings wait for an admin"
    );
    let admin = sign_in("admin-code", "/");
    let accept = ask(&admin, 702, "accept");
    assert!(
        accept["ask"]["words"].as_str().unwrap().contains("weaker"),
        "{accept:#}"
    );
    let writer = sign_in("writer-code", "/");
    assert!(
        asks_of(&writer, 702).is_empty(),
        "only an admin may accept, so only an admin is asked"
    );
    let said = answer(&admin, &accept, "yes", "asks-accept-yes");
    assert_eq!(said.status, 200, "{}", said.text());
    assert_eq!(
        review_of(702)["accept"]["by"],
        "admin",
        "accepted as the admin"
    );
    assert_eq!(
        world().github.reruns("owner/review", 1702),
        [(17021, "installation-6".to_owned())],
        "its failed proof job runs again"
    );
    eventually(|| {
        let asks = asks_of(&admin, 702);
        if asks.iter().any(|(k, _)| k == "accept") {
            Err(format!("the accept still waits: {asks:#?}"))
        } else {
            Ok(())
        }
    });
    let late = answer(&admin, &said.json(), "no", "asks-accept-late");
    assert_eq!(late.status, 409, "{}", late.text());
    let closed = &late.json()["wait"]["closed"];
    assert_eq!(
        (closed["answer"].as_str(), closed["who"].as_str()),
        (Some("yes"), Some("person")),
        "closed as the admin's yes once the review showed the accept: {closed:#}"
    );
}

pub(crate) fn passed_looked_and_mergeable_opens_a_merge_which_closes_only_once_github_merged() {
    works_on("writer", "asks-merge", "asks/merge");
    let head = passed(703, "asks/merge");
    let writer = sign_in("writer-code", "/");
    let merge = ask(&writer, 703, "merge");
    assert_eq!(merge["work"]["head"], head, "{merge:#}");
    assert_eq!(merge["work"]["title"], "Pull request 703", "{merge:#}");

    // GitHub fails for now: the merge stays owed, and the wait open.
    world()
        .github
        .refuse_merge("owner/review", 703, 502, "Server Error");
    let said = answer(&writer, &merge, "yes", "asks-merge-yes");
    assert_eq!(said.status, 200, "{}", said.text());
    let taken = said.json();
    assert_eq!(
        taken["closed"],
        Value::Null,
        "open until GitHub merged: {taken:#}"
    );
    assert_eq!(taken["taken"]["who"], "person", "{taken:#}");
    let owed = eventually(|| {
        let rows = world().worker.query(
            "SELECT head, desired, tries FROM outbox WHERE repo = 'owner/review' AND pull = 703 AND kind = 'merge'",
        );
        match rows.first() {
            Some(row) if row["tries"].as_u64() > Some(0) => Ok(row.clone()),
            _ => Err(format!("no merge tried: {rows:?}")),
        }
    });
    assert_eq!(owed["head"], head, "the head the ask was about");
    let desired: Value = serde_json::from_str(owed["desired"].as_str().unwrap()).unwrap();
    assert_eq!(
        desired,
        json!({"merge_method": "squash", "sha": head, "commit_title": "Pull request 703 (#703)"}),
        "a squash merge whose commit is the pull request's title"
    );
    assert_eq!(
        asks_of(&writer, 703).len(),
        1,
        "still waits: {:#?}",
        asks_of(&writer, 703)
    );

    // GitHub merges once it is asked again.
    world().github.merges_again("owner/review", 703);
    world()
        .worker
        .sql("UPDATE outbox SET next_at = 0 WHERE repo = 'owner/review' AND pull = 703");
    room_wakes(703);
    eventually(|| match world().github.merges("owner/review", 703).len() {
        1 => Ok(()),
        n => Err(format!("{n} merges")),
    });
    eventually(|| {
        if asks_of(&writer, 703).is_empty() {
            Ok(())
        } else {
            Err("the merge still waits".to_owned())
        }
    });
    let again = answer(&writer, &taken, "no", "asks-merge-late");
    assert_eq!(again.status, 409, "{}", again.text());
    let closed = &again.json()["wait"]["closed"];
    assert_eq!(
        (
            closed["how"].as_str(),
            closed["answer"].as_str(),
            closed["who"].as_str()
        ),
        (Some("answered"), Some("yes"), Some("person")),
        "closed as the person's yes: {closed:#}"
    );
}

pub(crate) fn a_head_that_moved_refuses_the_merge_and_says_why() {
    works_on("writer", "asks-moved", "asks/moved");
    passed(705, "asks/moved");
    let writer = sign_in("writer-code", "/");
    let merge = ask(&writer, 705, "merge");
    // A push the host has yet to tell the person of.
    world().worker.sql(&format!(
        "UPDATE works SET head = '{}' WHERE repo = 'owner/review' AND pull = 705",
        commit("b705")
    ));
    let said = answer(&writer, &merge, "yes", "asks-moved-yes");
    assert_eq!(said.status, 409, "{}", said.text());
    assert!(said.text().contains("moved"), "says why: {}", said.text());
    assert_eq!(
        world().github.merges("owner/review", 705),
        Vec::<Value>::new(),
        "nothing merged"
    );
    let rows = world().worker.query(
        "SELECT 1 FROM outbox WHERE repo = 'owner/review' AND pull = 705 AND kind = 'merge'",
    );
    assert!(rows.is_empty(), "nothing owed GitHub: {rows:?}");
}

pub(crate) fn github_refusing_a_merge_is_said_in_plain_words_and_the_wait_stays() {
    works_on("writer", "asks-refused", "asks/refused");
    passed(706, "asks/refused");
    let writer = sign_in("writer-code", "/");
    let merge = ask(&writer, 706, "merge");
    world().github.refuse_merge(
        "owner/review",
        706,
        405,
        "Required status check \"build\" is expected.",
    );
    let said = answer(&writer, &merge, "yes", "asks-refused-yes");
    assert_eq!(said.status, 200, "{}", said.text());
    let refused = eventually(|| {
        let merge = ask(&writer, 706, "merge");
        match merge["refused"].as_str() {
            Some(_) => Ok(merge),
            None => Err(format!("not refused yet: {merge:#}")),
        }
    });
    assert_eq!(
        refused["refused"],
        "GitHub would not merge it: Required status check \"build\" is expected.",
        "{refused:#}"
    );
    assert_eq!(
        refused["taken"],
        Value::Null,
        "the person may answer again: {refused:#}"
    );
    assert_eq!(
        world().github.merges("owner/review", 706),
        Vec::<Value>::new(),
        "nothing merged"
    );
}

/// A yes taken closes the merge's push; GitHub refusing it opens the ask again, which pushes
/// again with why.
pub(crate) fn a_merge_github_refused_pushes_again() {
    works_on("writer", "asks-repush", "asks/repush");
    let writer = sign_in("writer-code", "/");
    let browser = Subscriber::at("/push/writer-repush");
    assert_eq!(
        subscribe(&writer, FIREFOX, &browser.json()).status,
        200,
        "the writer's browser turns push on"
    );
    passed(712, "asks/repush");
    let merge = ask(&writer, 712, "merge");
    let tag = format!("wait-{}", merge["id"]);
    let pushes = pushes_of(&browser, &tag, 1);
    let (_, shown) = &pushes[0];
    assert_eq!(
        shown["title"], "Merge “Pull request 712”?",
        "a merge asks by the pull request's title: {shown:#}"
    );
    assert_eq!(
        shown["body"], "owner/review #712 · Checks passed.",
        "where and why it asks: {shown:#}"
    );
    world()
        .github
        .refuse_merge("owner/review", 712, 405, "Base branch was modified.");
    let said = answer(&writer, &merge, "yes", "asks-repush-yes");
    assert_eq!(said.status, 200, "{}", said.text());
    let pushes = pushes_of(&browser, &tag, 3);
    let kinds: Vec<&Value> = pushes.iter().map(|(_, m)| &m["kind"]).collect();
    assert_eq!(
        kinds,
        [&json!("show"), &json!("close"), &json!("show")],
        "shown, closed once the yes was taken, shown again once refused: {pushes:#?}"
    );
    assert_eq!(
        pushes[2].1["body"],
        "owner/review #712 · GitHub would not merge it: Base branch was modified.",
        "the push again says why"
    );
}

pub(crate) fn a_merge_owed_is_withdrawn_once_its_review_no_longer_passes() {
    works_on("writer", "asks-withdrawn", "asks/withdrawn");
    let head = passed(711, "asks/withdrawn");
    let writer = sign_in("writer-code", "/");
    let merge = ask(&writer, 711, "merge");
    // GitHub fails for now, so the merge stays owed.
    world()
        .github
        .refuse_merge("owner/review", 711, 502, "Server Error");
    let said = answer(&writer, &merge, "yes", "asks-withdrawn-yes");
    assert_eq!(said.status, 200, "{}", said.text());
    eventually(|| {
        let rows = world().worker.query(
            "SELECT tries FROM outbox WHERE repo = 'owner/review' AND pull = 711 AND kind = 'merge' AND tries > 0",
        );
        if rows.is_empty() {
            Err("no merge tried".to_owned())
        } else {
            Ok(())
        }
    });
    // The proof of the same head runs again and fails.
    let job = Job::pull("owner/review", 711, "asks/withdrawn")
        .at(&head, 711)
        .again();
    let run = job.open(&["screens"]);
    job.done(&run.id, &[entry("screens", "failed")], &[]);
    assert_eq!(
        review_of(711)["state"],
        "failed",
        "the proof of its head failed"
    );
    // GitHub would merge it now, but the host no longer asks it to.
    world().github.merges_again("owner/review", 711);
    world()
        .worker
        .sql("UPDATE outbox SET next_at = 0 WHERE repo = 'owner/review' AND pull = 711");
    room_wakes(711);
    eventually(|| {
        let rows = world().worker.query(
            "SELECT 1 FROM outbox WHERE repo = 'owner/review' AND pull = 711 AND kind = 'merge'",
        );
        if rows.is_empty() {
            Ok(())
        } else {
            Err(format!("still owed: {rows:?}"))
        }
    });
    assert!(
        world().github.merges("owner/review", 711).is_empty(),
        "never merged"
    );
    let late = answer(&writer, &said.json(), "yes", "asks-withdrawn-late");
    assert_eq!(late.status, 409, "{}", late.text());
    assert_eq!(
        late.json()["wait"]["closed"]["how"],
        "settled",
        "the yes was never carried out, so it closed unanswered: {}",
        late.text()
    );
}

pub(crate) fn a_stuck_review_opens_a_wait_only_after_the_sweep_failed() {
    works_on("writer", "asks-stuck", "asks/stuck");
    stuck_on_ci(707, "asks/stuck", "another runner");
    let writer = sign_in("writer-code", "/");
    // Check again hears GitHub say the attempt ended, though the run still says it proves.
    let checked = check_again(&writer, "asks/stuck");
    assert_eq!(checked.status, 200, "{}", checked.text());
    assert_eq!(
        checked.json()["review"]["stuck"]["cause"],
        "proving",
        "stuck though its CI ended"
    );
    // Past its grace, so the page says it is stuck, but the sweep has not looked again.
    world().worker.sql(
        "UPDATE attempts SET heard = heard - 300 WHERE repo = 'owner/review' AND workflow_run = 1707",
    );
    room_wakes(707);
    assert!(asks_of(&writer, 707).is_empty(), "not before the sweep");
    // The sweep looked again and left it stuck.
    world().worker.sql(
        "UPDATE attempts SET heard = heard - 600 WHERE repo = 'owner/review' AND workflow_run = 1707",
    );
    room_wakes(707);
    let stuck = ask(&writer, 707, "by_hand");
    assert!(
        stuck["ask"]["words"].as_str().unwrap().contains("stuck"),
        "{stuck:#}"
    );
}

pub(crate) fn full_send_merges_by_itself_with_the_rule_recorded() {
    works_on("writer", "asks-full-send", "asks/full-send");
    let writer = sign_in("writer-code", "/");
    let origin = world().worker.url.clone();
    let marked = request(
        "POST",
        "/api/track/v1/full-send",
        &[
            ("Cookie", &writer),
            ("Origin", &origin),
            ("Content-Type", "application/json"),
        ],
        Some(
            json!({"session": {"agent": "claude_code", "id": "asks-full-send"}, "approve": true})
                .to_string()
                .into_bytes(),
        ),
    );
    assert_eq!(marked.status, 200, "{}", marked.text());
    // GitHub holds the merge back for now, so the wait can be read while it waits.
    world()
        .github
        .refuse_merge("owner/review", 708, 502, "Server Error");
    let head = passed(708, "asks/full-send");
    let merge = eventually(|| {
        let asks = asks_of(&writer, 708);
        match asks.first() {
            Some((_, w)) if w["taken"]["who"] == "full_send" => Ok(w.clone()),
            _ => Err(format!("full send took no merge: {asks:#?}")),
        }
    });
    assert_eq!(merge["taken"]["rule"], "approve", "{merge:#}");
    world().github.merges_again("owner/review", 708);
    world()
        .worker
        .sql("UPDATE outbox SET next_at = 0 WHERE repo = 'owner/review' AND pull = 708");
    room_wakes(708);
    let merged = eventually(|| match world().github.merges("owner/review", 708)[..] {
        [ref one] => Ok(one.clone()),
        _ => Err("not merged".to_owned()),
    });
    assert_eq!(merged["sha"], head, "the head it was proven at");
    eventually(|| {
        if asks_of(&writer, 708).is_empty() {
            Ok(())
        } else {
            Err("the merge still waits".to_owned())
        }
    });
    let late = answer(&writer, &merge, "no", "asks-full-send-late");
    assert_eq!(late.status, 409, "{}", late.text());
    let closed = &late.json()["wait"]["closed"];
    assert_eq!(
        (closed["who"].as_str(), closed["rule"].as_str()),
        (Some("full_send"), Some("approve")),
        "full send's rule recorded: {closed:#}"
    );
}

pub(crate) fn someone_without_write_access_never_gets_a_merge() {
    works_on("reader", "asks-reader", "asks/reader");
    works_on("writer", "asks-reader-writer", "asks/reader");
    passed(709, "asks/reader");
    let writer = sign_in("writer-code", "/");
    ask(&writer, 709, "merge");
    let reader = sign_in("reader-code", "/");
    assert!(
        asks_of(&reader, 709).is_empty(),
        "reading is not enough to merge: {:#?}",
        asks_of(&reader, 709)
    );
}

/// The effort titled `title` in the efforts' tree of the person whose browser session `cookie`
/// holds, anywhere in it.
fn effort_titled(cookie: &str, title: &str) -> Value {
    fn find(rows: &Value, title: &str) -> Option<Value> {
        rows.as_array()?.iter().find_map(|r| {
            if r["effort"]["title"] == title {
                Some(r["effort"].clone())
            } else {
                find(&r["parts"], title)
            }
        })
    }
    let answer = get("/api/track/v1/efforts", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    find(&answer.json()["efforts"], title).unwrap_or_else(|| panic!("no effort {title}"))
}

pub(crate) fn a_merge_closes_the_efforts_of_its_branch_that_land_once() {
    let token = cli_token("writer");
    let at = now_ms() - MINUTE;
    let place = json!({"repository": "owner/review", "branch": "asks/closes", "folder": "review"});
    sent(
        &token,
        &[
            signal(
                "asks-closes",
                1,
                at,
                json!({"kind": "started", "place": place}),
            ),
            signal(
                "asks-closes",
                2,
                at + 1,
                json!({"kind": "attached", "effort": {"title": "Closes on merge"}}),
            ),
        ],
    );
    let writer = sign_in("writer-code", "/");
    let by_hand = super::waits::say(
        &writer,
        "/api/track/v1/efforts",
        &json!({"title": "Closes by hand only"}),
    );
    assert_eq!(by_hand.status, 200, "{}", by_hand.text());
    let by_hand = by_hand.json();
    let attached = super::waits::say(
        &writer,
        "/api/track/v1/attachments",
        &json!({"session": {"agent": "claude_code", "id": "asks-closes"}, "effort": by_hand["id"]}),
    );
    assert_eq!(attached.status, 200, "{}", attached.text());
    let told = effort_titled(&writer, "Closes on merge");
    assert_eq!(told["done"], "landed", "an agent's effort lands: {told:#}");
    assert_eq!(told["finished"], Value::Null, "open before the merge");

    passed(713, "asks/closes");
    let merge = ask(&writer, 713, "merge");
    let said = answer(&writer, &merge, "yes", "asks-closes-yes");
    assert_eq!(said.status, 200, "{}", said.text());
    room_wakes(713);
    let finished = eventually(|| {
        let effort = effort_titled(&writer, "Closes on merge");
        match effort["finished"].clone() {
            Value::Null => Err(format!("not closed yet: {effort:#}")),
            finished => Ok(finished),
        }
    });
    assert_eq!(finished["by"], "seen", "GitHub merged it: {finished:#}");
    assert_eq!(
        effort_titled(&writer, "Closes by hand only")["finished"],
        Value::Null,
        "by hand stays the person's"
    );

    // The person opens it again; the work merged once, so it stays open.
    let reopened = super::waits::say(
        &writer,
        &format!("/api/track/v1/efforts/{}/done", told["id"]),
        &json!({"done": false}),
    );
    assert_eq!(reopened.status, 200, "{}", reopened.text());
    room_wakes(713);
    assert_eq!(
        effort_titled(&writer, "Closes on merge")["finished"],
        Value::Null,
        "a merge closes an effort once"
    );
}

/// Wakes the room of pull request `pull` of `owner/review`, as its alarm would, and waits until
/// it looked.
fn room_wakes(pull: u64) {
    overdue_where(&format!("repo = 'owner/review' AND pull = {pull}"));
    let swept = Sweep::hold().run();
    assert_eq!(swept.status, 200, "{}", swept.text());
    observed_pull(pull);
}
