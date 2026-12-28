//! Merging a pull request from its work's page: who may, what may be merged, and what the page is
//! told while GitHub merges it or says no. Each test has a pull request and branch of its own.

use super::*;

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

/// The newest run of pull request `pull` of `owner/review`.
fn run_of(pull: u64) -> String {
    let rows = world().worker.query(&format!(
        "SELECT id FROM runs WHERE work = (SELECT id FROM works WHERE repo = 'owner/review' AND pull = {pull}) \
         ORDER BY rowid DESC LIMIT 1"
    ));
    rows[0]["id"].as_str().unwrap().to_owned()
}

/// Where merging pull request `pull` stands on its page once it is `kind`.
pub(crate) fn merging(pull: u64, kind: &str) -> Value {
    eventually(|| {
        let review = review_of(pull);
        if review["merging"]["kind"] == kind {
            Ok(review["merging"].clone())
        } else {
            Err(format!("not {kind}: {review:#}"))
        }
    })
}

/// `cookie`'s person presses merge on the page of pull request `pull`.
pub(crate) fn press(cookie: &str, pull: u64) -> Answer {
    say(&run_of(pull), "merge", Some(cookie), &[], &json!({}))
}

/// Waits until people are told that the merge asked of pull request `pull` was withdrawn, and
/// `why`: on its page, in its one comment and in the check run of `head`.
pub(crate) fn says_withdrawn(pull: u64, head: &str, why: &str) {
    let said = |text: &str| text.contains("was withdrawn") && text.contains(why);
    eventually(|| {
        let review = review_of(pull);
        let page = review["merge_withdrawn"].as_str().unwrap_or_default();
        let comments = world().github.comments("owner/review", pull);
        let comment = comments.first().and_then(|c| c.bodies.last());
        let output = check_run(head).field("output");
        let summary = output["summary"].as_str().unwrap_or_default();
        if said(page) && comment.is_some_and(|c| said(c)) && said(summary) {
            Ok(())
        } else {
            Err(format!(
                "not told: {page:?}, {comment:?}, {summary:?} of {review:#}"
            ))
        }
    });
}

/// Has the room of pull request `pull` send what it owes GitHub now, after `tries` failures.
fn send_again(pull: u64, tries: u32) {
    world().worker.sql(&format!(
        "UPDATE outbox SET next_at = 0, tries = {tries} WHERE repo = 'owner/review' AND pull = {pull}"
    ));
    wakes(pull);
}

/// Wakes the room of pull request `pull`, as its alarm would, and waits until it looked.
fn wakes(pull: u64) {
    overdue_where(&format!("repo = 'owner/review' AND pull = {pull}"));
    let swept = Sweep::hold().run();
    assert_eq!(swept.status, 200, "{}", swept.text());
    observed_pull(pull);
}

pub(crate) fn a_person_merges_what_is_ready_on_its_page() {
    let head = passed(840, "merge/ready");
    let writer = sign_in("writer-code", "/");
    merging(840, "ready");

    // GitHub fails for now: the page says it is asked, and asking again changes nothing.
    let github = &world().github;
    github.refuse_merge("owner/review", 840, 502, "Server Error");
    for _ in 0..2 {
        let answer = press(&writer, 840);
        assert_eq!(answer.status, 202, "{}", answer.text());
        merging(840, "asked");
    }
    // It keeps failing: the person is asked again rather than the merge landing much later.
    send_again(840, 6);
    let given_up = merging(840, "refused");
    assert_eq!(
        given_up["why"], "GitHub did not take the merge (GitHub answered 502). Try again.",
        "the page says why it was given up"
    );
    github.merges_again("owner/review", 840);
    let answer = press(&writer, 840);
    assert_eq!(answer.status, 202, "{}", answer.text());
    let merges = eventually(|| {
        let merges = github.merges("owner/review", 840);
        if merges.is_empty() {
            Err("nothing merged".to_owned())
        } else {
            Ok(merges)
        }
    });
    assert_eq!(
        merges,
        [json!({"merge_method": "squash", "sha": head, "commit_title": "Pull request 840 (#840)"})],
        "once, exactly the head that was proven"
    );
    merging(840, "merged");
    let again = press(&writer, 840);
    assert_eq!(again.status, 409, "{}", again.text());
    webhook(
        "pull_request",
        &pull_request("closed", 840, "merge/ready", &head),
    );
    let late = press(&writer, 840);
    assert_eq!(late.status, 409, "{}", late.text());
    assert!(late.text().contains("closed"), "says why: {}", late.text());
}

pub(crate) fn only_who_may_merge_merges_and_only_what_is_ready() {
    passed(841, "merge/who");
    merging(841, "ready");
    let run = run_of(841);
    let answer = say(&run, "merge", None, &[], &json!({}));
    assert_eq!(answer.status, 401, "{}", answer.text());
    let reader = sign_in("reader-code", "/");
    let answer = press(&reader, 841);
    assert_eq!(answer.status, 403, "{}", answer.text());
    assert!(answer.text().contains("merge"), "{}", answer.text());

    // A picture waits for a look.
    review_with_pictures(842, "merge/waits", &json!({}));
    let writer = sign_in("writer-code", "/");
    assert_eq!(
        review_of(842)["merging"],
        Value::Null,
        "not ready while a picture waits"
    );
    let answer = press(&writer, 842);
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(answer.text().contains("not ready"), "{}", answer.text());

    // A push the page has yet to show.
    world().worker.sql(&format!(
        "UPDATE works SET head = '{}' WHERE repo = 'owner/review' AND pull = 841",
        commit("b841")
    ));
    let answer = press(&writer, 841);
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(answer.text().contains("moved"), "{}", answer.text());

    for pull in [841, 842] {
        assert!(
            world().github.merges("owner/review", pull).is_empty(),
            "nothing merged"
        );
    }
    let owed = world().worker.query(
        "SELECT pull FROM outbox WHERE repo = 'owner/review' AND pull IN (841, 842) AND kind = 'merge'",
    );
    assert_eq!(owed, Vec::<Value>::new(), "nothing owed GitHub");
}

pub(crate) fn a_merge_the_app_may_not_make_says_what_it_needs_and_waits_for_its_person() {
    passed(843, "merge/refused");
    merging(843, "ready");
    let writer = sign_in("writer-code", "/");
    let github = &world().github;
    github.refuse_merge(
        "owner/review",
        843,
        403,
        "Resource not accessible by integration",
    );
    assert_eq!(press(&writer, 843).status, 202, "asked");
    let refused = merging(843, "refused");
    assert_eq!(
        refused["why"],
        "GitHub would not merge it: the Fearlezz app may not merge in this repository. It needs \
         the permissions Contents write and Pull requests write.",
        "the page names what the app lacks"
    );
    let home = get("/api/v2/home", &[("Cookie", &writer)]).json();
    let ask = home["asks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["path"] == "/owner/review/pull/843")
        .unwrap_or_else(|| panic!("no ask: {home:#}"));
    assert_eq!(ask["kind"], "merge", "{ask:#}");
    assert_eq!(ask["words"], refused["why"], "the overview says why too");

    // The app may merge now: nothing merges until the person asks again.
    github.merges_again("owner/review", 843);
    let answer = webhook(
        "installation",
        &json!({
            "action": "new_permissions_accepted",
            "installation": {"id": 6, "account": {"login": "owner"}},
        }),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    wakes(843);
    merging(843, "refused");
    assert_eq!(
        github.merges("owner/review", 843),
        Vec::<Value>::new(),
        "gaining the permission merges nothing by itself"
    );
    assert_eq!(press(&writer, 843).status, 202, "asked again");
    eventually(|| match github.merges("owner/review", 843).len() {
        1 => Ok(()),
        n => Err(format!("{n} merges")),
    });
}

pub(crate) fn a_merge_whose_answer_was_lost_is_merged_and_not_refused() {
    passed(844, "merge/lost");
    merging(844, "ready");
    let writer = sign_in("writer-code", "/");
    let github = &world().github;
    github.lose_merge("owner/review", 844);
    assert_eq!(press(&writer, 844).status, 202, "asked");
    // The next try hears that it cannot be merged, since it already is.
    merging(844, "merged");
    assert_eq!(github.merges("owner/review", 844).len(), 1, "merged once");
}

pub(crate) fn a_merge_still_owed_is_withdrawn_once_its_proof_fails() {
    let head = passed(845, "merge/withdrawn");
    merging(845, "ready");
    let writer = sign_in("writer-code", "/");
    let github = &world().github;
    // GitHub fails for now, so the merge stays owed.
    github.refuse_merge("owner/review", 845, 502, "Server Error");
    assert_eq!(press(&writer, 845).status, 202, "asked");
    let owed =
        "SELECT tries FROM outbox WHERE repo = 'owner/review' AND pull = 845 AND kind = 'merge'";
    eventually(|| match world().worker.query(owed).as_slice() {
        [merge] if merge["tries"].as_f64() > Some(0.0) => Ok(()),
        rows => Err(format!("no merge tried: {rows:?}")),
    });
    // Not due again until its proof failed: GitHub would hear of it in a few seconds.
    let due = |at: &str| {
        world().worker.sql(&format!(
            "UPDATE outbox SET next_at = {at} WHERE repo = 'owner/review' AND pull = 845 AND kind = 'merge'"
        ));
    };
    due("unixepoch() + 3600");
    // The proof of the same head runs again and fails.
    let job = Job::pull("owner/review", 845, "merge/withdrawn")
        .at(&head, 845)
        .again();
    let run = job.open(&["screens"]);
    job.done(&run.id, &[entry("screens", "failed")], &[]);
    let review = review_of(845);
    assert_eq!(review["state"], "failed", "{review:#}");
    assert_eq!(review["merging"], Value::Null, "nothing to merge any more");
    // GitHub would merge it now, but the host no longer asks it to.
    github.merges_again("owner/review", 845);
    due("0");
    wakes(845);
    says_withdrawn(845, &head, "The proof of a845000 failed");
    let left = world().worker.query(owed);
    assert_eq!(left, Vec::<Value>::new(), "nothing owed GitHub");
    assert_eq!(
        github.merges("owner/review", 845),
        Vec::<Value>::new(),
        "never merged"
    );
}

pub(crate) fn a_merge_githubs_rules_refuse_says_githubs_own_reason() {
    passed(846, "merge/rules");
    merging(846, "ready");
    let writer = sign_in("writer-code", "/");
    let github = &world().github;
    github.refuse_merge(
        "owner/review",
        846,
        405,
        "Required status check \"build\" is expected.",
    );
    assert_eq!(press(&writer, 846).status, 202, "asked");
    assert_eq!(
        merging(846, "refused")["why"],
        "GitHub would not merge it: Required status check \"build\" is expected.",
        "the page says what GitHub said"
    );
    assert_eq!(
        github.merges("owner/review", 846),
        Vec::<Value>::new(),
        "nothing merged"
    );
}

/// The review of pull request `pull` on its page once it says whether it is a draft as `draft`.
fn once_draft(pull: u64, draft: bool) -> Value {
    eventually(|| {
        let review = review_of(pull);
        if review["draft"].as_bool().unwrap_or(false) == draft {
            Ok(review)
        } else {
            Err(format!("draft is not {draft}: {review:#}"))
        }
    })
}

/// The merge pull request `pull` owes or owed GitHub, as stored.
fn owed_merge(pull: u64) -> Vec<Value> {
    world().worker.query(&format!(
        "SELECT tries FROM outbox WHERE repo = 'owner/review' AND pull = {pull} AND kind = 'merge'"
    ))
}

/// The kinds of what pull request `pull` asks `cookie`'s person on the overview.
fn asked_of(cookie: &str, pull: u64) -> Vec<Value> {
    let home = get("/api/v2/home", &[("Cookie", cookie)]).json();
    let path = format!("/owner/review/pull/{pull}");
    home["asks"]
        .as_array()
        .unwrap_or_else(|| panic!("no asks: {home:#}"))
        .iter()
        .filter(|a| a["path"] == path.as_str())
        .map(|a| a["kind"].clone())
        .collect()
}

pub(crate) fn a_draft_is_not_merged_until_it_is_ready_for_review() {
    let github = &world().github;
    github.draft("owner/review", 847, true);
    let head = passed(847, "merge/draft");
    let writer = sign_in("writer-code", "/");
    let review = once_draft(847, true);
    assert_eq!(review["state"], "approved", "its proof stands: {review:#}");
    assert_eq!(review["merging"], Value::Null, "{review:#}");
    assert_eq!(check_run(&head).state(), "success", "its check stands");
    assert_eq!(asked_of(&writer, 847), Vec::<Value>::new(), "asks nobody");
    let answer = press(&writer, 847);
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert!(answer.text().contains("draft"), "{}", answer.text());
    assert_eq!(owed_merge(847), Vec::<Value>::new(), "nothing owed GitHub");

    // Marked ready on GitHub, with nothing pushed.
    github.draft("owner/review", 847, false);
    webhook(
        "pull_request",
        &pull_request("ready_for_review", 847, "merge/draft", &head),
    );
    merging(847, "ready");
    let review = once_draft(847, false);
    assert_eq!(review["head"], json!(head), "{review:#}");
    assert_eq!(asked_of(&writer, 847), [json!("merge")], "asks for it now");

    // A draft again, and ready once more.
    github.draft("owner/review", 847, true);
    webhook(
        "pull_request",
        &pull_request("converted_to_draft", 847, "merge/draft", &head),
    );
    let review = once_draft(847, true);
    assert_eq!(review["merging"], Value::Null, "{review:#}");
    assert_eq!(asked_of(&writer, 847), Vec::<Value>::new(), "asks nobody");
    github.draft("owner/review", 847, false);
    webhook(
        "pull_request",
        &pull_request("ready_for_review", 847, "merge/draft", &head),
    );
    merging(847, "ready");
    assert_eq!(press(&writer, 847).status, 202, "asked");
    merging(847, "merged");
    assert_eq!(github.merges("owner/review", 847).len(), 1, "merged once");
}

pub(crate) fn a_merge_still_owed_is_withdrawn_once_its_pull_request_is_a_draft() {
    let head = passed(848, "merge/drafted");
    merging(848, "ready");
    let writer = sign_in("writer-code", "/");
    let github = &world().github;
    // GitHub fails for now, so the merge stays owed.
    github.refuse_merge("owner/review", 848, 502, "Server Error");
    assert_eq!(press(&writer, 848).status, 202, "asked");
    eventually(|| match owed_merge(848).as_slice() {
        [merge] if merge["tries"].as_f64() > Some(0.0) => Ok(()),
        rows => Err(format!("no merge tried: {rows:?}")),
    });
    github.draft("owner/review", 848, true);
    webhook(
        "pull_request",
        &pull_request("converted_to_draft", 848, "merge/drafted", &head),
    );
    let review = once_draft(848, true);
    assert_eq!(review["merging"], Value::Null, "{review:#}");
    assert_eq!(owed_merge(848), Vec::<Value>::new(), "nothing owed GitHub");
    says_withdrawn(848, &head, "its pull request had become a draft");

    // Ready again: a person is asked again, and the old yes merges nothing.
    github.merges_again("owner/review", 848);
    github.draft("owner/review", 848, false);
    webhook(
        "pull_request",
        &pull_request("ready_for_review", 848, "merge/drafted", &head),
    );
    merging(848, "ready");
    wakes(848);
    merging(848, "ready");
    says_withdrawn(848, &head, "its pull request had become a draft");
    assert_eq!(
        github.merges("owner/review", 848),
        Vec::<Value>::new(),
        "never merged"
    );
}

pub(crate) fn a_merge_asked_of_a_draft_the_host_did_not_hear_of_says_it_is_one() {
    let head = passed(849, "merge/unheard");
    merging(849, "ready");
    let writer = sign_in("writer-code", "/");
    let github = &world().github;
    // It became a draft and the webhook was lost: the page still offers the merge.
    github.draft("owner/review", 849, true);
    assert_eq!(press(&writer, 849).status, 202, "asked");
    let review = once_draft(849, true);
    assert_eq!(review["merging"], Value::Null, "{review:#}");
    assert_eq!(owed_merge(849), Vec::<Value>::new(), "nothing owed GitHub");
    assert_eq!(
        github.merges("owner/review", 849),
        Vec::<Value>::new(),
        "nothing merged"
    );
    // Once ready it offers the merge afresh, with no old refusal.
    github.draft("owner/review", 849, false);
    webhook(
        "pull_request",
        &pull_request("ready_for_review", 849, "merge/unheard", &head),
    );
    merging(849, "ready");
}

pub(crate) fn a_merge_withdrawn_by_a_newer_push_says_so_until_the_pull_request_closes() {
    let head = passed(850, "merge/pushed");
    merging(850, "ready");
    assert_eq!(review_of(850)["merge_withdrawn"], Value::Null, "none asked");
    let writer = sign_in("writer-code", "/");
    // GitHub fails for now, so the merge stays owed.
    world()
        .github
        .refuse_merge("owner/review", 850, 502, "Server Error");
    assert_eq!(press(&writer, 850).status, 202, "asked");
    assert_eq!(
        review_of(850)["merge_withdrawn"],
        Value::Null,
        "still asked"
    );
    let next = commit("b850");
    let job = Job::pull("owner/review", 850, "merge/pushed").at(&next, 1850);
    job.open(&["screens"]);
    says_withdrawn(850, &next, "a newer push replaced it");
    let told = review_of(850)["merge_withdrawn"].clone();
    let told = told.as_str().unwrap_or_default();
    assert!(
        told.contains(fearlezz_proof::short(&head)),
        "which merge: {told}"
    );
    assert_eq!(owed_merge(850), Vec::<Value>::new(), "nothing owed GitHub");
    webhook(
        "pull_request",
        &pull_request("closed", 850, "merge/pushed", &next),
    );
    eventually(|| {
        let told = &review_of(850)["merge_withdrawn"];
        if told.is_null() {
            Ok(())
        } else {
            Err(format!("a closed pull request still says {told}"))
        }
    });
    // Nor does its comment go on telling people to ask again.
    eventually(|| {
        let comments = world().github.comments("owner/review", 850);
        match comments.first().and_then(|c| c.bodies.last()) {
            Some(body) if !body.contains("withdrawn") => Ok(()),
            body => Err(format!("the comment still says {body:?}")),
        }
    });
}
