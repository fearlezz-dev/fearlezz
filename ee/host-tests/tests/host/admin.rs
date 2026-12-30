//! What the automation could not settle by itself, and the tools that settle it now.
//!
//! Check again observes a work at once, as the sweep would within 10 minutes, and settles its
//! review from what GitHub says; only someone with write access may ask it, and asking twice
//! changes nothing the first did not. A review stuck though GitHub says its CI ended shows in the
//! repository's admin section with its cause, beside what GitHub is owed and who may review.
//! Each person sees where they are signed in and the share links they made, and may end only
//! their own sign ins.

use super::notes::cli_token;
use super::*;

/// What a page sends to a tool: JSON from the app origin with the session `cookie`.
pub(crate) fn tool(path: &str, cookie: &str, body: &Value) -> Answer {
    let origin = world().worker.url.clone();
    let headers = [
        ("Origin", origin.as_str()),
        ("Content-Type", "application/json"),
        ("Cookie", cookie),
    ];
    request("POST", path, &headers, Some(body.to_string().into_bytes()))
}

/// Check again on the work of `branch` of `owner/review`.
pub(crate) fn check_again(cookie: &str, branch: &str) -> Answer {
    tool(
        "/api/v2/check",
        cookie,
        &json!({"repository": "owner/review", "branch": branch}),
    )
}

/// A pull request whose CI run opened and whose proof job then ended on GitHub, while neither
/// the run's done nor any webhook reached the host, and its room will not look for a day: its
/// review still says CI is proving.
fn stuck_on_ci(number: u64, branch: &str, runner: &str) -> String {
    review_proven();
    let head = commit(&format!("a{number}"));
    webhook(
        "pull_request",
        &pull_request("opened", number, branch, &head),
    );
    let run_id = 1000 + number;
    let job = Job::pull("owner/review", number, branch).at(&head, run_id);
    let run = job.open(&["tests"]);
    job.started(&run.id, "tests");
    send_run(&workflow_run("in_progress", run_id, 1, branch, &head));
    let payload = workflow_job("in_progress", run_id, "proof", Some(runner), branch, &head);
    let id = payload["workflow_job"]["id"].as_u64().unwrap();
    webhook("workflow_job", &payload);
    observed_pull(number);
    // The job and its attempt end; their deliveries are lost.
    let github = &world().github;
    github.job_moved("owner/review", id, "completed", Some("cancelled"));
    github.attempt(("owner/review", run_id, 1), "completed", Some("cancelled"));
    world().worker.sql(&format!(
        "UPDATE works SET due = unixepoch() + 86400 WHERE repo = 'owner/review' AND pull = {number}"
    ));
    let page = live(&format!("/owner/review/pull/{number}"), &[]).json();
    assert_eq!(page["review"]["state"], "running", "{page:#}");
    head
}

pub(crate) fn check_again_settles_a_review_stuck_on_ci_whose_job_ended() {
    stuck_on_ci(610, "admin/stuck", RUNNER);
    let writer = sign_in("writer-code", "/");
    let answer = check_again(&writer, "admin/stuck");
    assert_eq!(answer.status, 200, "{}", answer.text());
    let said = answer.json();
    assert_eq!(said["checked"], true, "{said:#}");
    assert_eq!(said["review"]["state"], "cancelled", "settled: {said:#}");
    let page = live("/owner/review/pull/610", &[]).json();
    assert_eq!(page["runs"][0]["state"], "cancelled", "{page:#}");
    assert_eq!(page["review"]["state"], "cancelled", "{page:#}");
}

pub(crate) fn check_again_needs_write_access() {
    stuck_on_ci(611, "admin/refused", RUNNER);
    let asked = world().github.asked("GET", "/repos/owner/review/pulls/611");
    let reader = sign_in("reader-code", "/");
    let answer = check_again(&reader, "admin/refused");
    assert_eq!(answer.status, 403, "{}", answer.text());
    assert!(answer.text().contains("write access"), "{}", answer.text());
    // Anyone may read this public repository; reading is not enough.
    let stranger = sign_in("stranger-code", "/");
    let answer = check_again(&stranger, "admin/refused");
    assert_eq!(answer.status, 403, "{}", answer.text());
    // A token is never a person in a browser.
    let origin = world().worker.url.clone();
    let answer = request(
        "POST",
        "/api/v2/check",
        &[
            ("Authorization", "Bearer fzh_anything"),
            ("Origin", origin.as_str()),
            ("Content-Type", "application/json"),
        ],
        Some(br#"{"repository": "owner/review", "branch": "admin/refused"}"#.to_vec()),
    );
    assert_eq!(answer.status, 403, "{}", answer.text());
    assert_eq!(
        world().github.asked("GET", "/repos/owner/review/pulls/611"),
        asked,
        "nobody it refused made the host ask GitHub"
    );
    let page = live("/owner/review/pull/611", &[]).json();
    assert_eq!(page["review"]["state"], "running", "{page:#}");
}

/// A job a runner the run does not name took ended: nothing closes the run, so the review stays
/// stuck. It shows in the admin section once past its grace, and Check again twice changes
/// nothing: no event, the same review.
pub(crate) fn a_stuck_review_shows_in_the_admin_section_and_checking_again_twice_changes_nothing() {
    stuck_on_ci(612, "admin/listed", "another runner");
    let writer = sign_in("writer-code", "/");
    let answer = check_again(&writer, "admin/listed");
    assert_eq!(answer.status, 200, "{}", answer.text());
    let review = answer.json()["review"].clone();
    assert_eq!(review["state"], "running", "{review:#}");
    assert_eq!(review["stuck"]["cause"], "proving", "{review:#}");

    // Past its grace, as if GitHub said it ended 10 minutes ago.
    world().worker.sql(
        "UPDATE attempts SET heard = heard - 600 WHERE repo = 'owner/review' AND workflow_run = 1612",
    );
    world().worker.sql(
        "UPDATE works SET review = json_set(review, '$.stuck.since', json_extract(review, '$.stuck.since') - 600) \
         WHERE repo = 'owner/review' AND pull = 612",
    );
    let answer = check_again(&writer, "admin/listed");
    assert_eq!(answer.status, 200, "{}", answer.text());
    let first = answer.json()["review"].clone();
    let seq = live("/owner/review/pull/612", &[]).json()["seq"].clone();
    let answer = check_again(&writer, "admin/listed");
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json()["review"], first, "the same review");
    let page = live("/owner/review/pull/612", &[]).json();
    assert_eq!(page["seq"], seq, "no event: {page:#}");

    let admin = get("/api/v2/admin/owner/review", &[("Cookie", &writer)]);
    assert_eq!(admin.status, 200, "{}", admin.text());
    let admin = admin.json();
    let stuck = admin["stuck"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["branch"] == "admin/listed")
        .unwrap_or_else(|| panic!("not listed: {admin:#}"));
    assert_eq!(stuck["path"], "/owner/review/pull/612", "{stuck:#}");
    assert_eq!(stuck["stuck"]["cause"], "proving", "{stuck:#}");
    assert!(
        stuck["stuck"]["said"]
            .as_str()
            .unwrap()
            .contains("CI is proving"),
        "{stuck:#}"
    );
    assert_eq!(admin["role"], "write", "{admin:#}");
    let roles = &admin["roles"];
    assert_eq!(roles["admin"], json!(["admin"]), "{roles:#}");
    assert!(
        roles["write"]
            .as_array()
            .unwrap()
            .contains(&json!("writer")),
        "{roles:#}"
    );
    assert!(
        roles["read"].as_array().unwrap().contains(&json!("reader")),
        "{roles:#}"
    );

    // A reader sees what is stuck, not who may review.
    let reader = sign_in("reader-code", "/");
    let admin = get("/api/v2/admin/owner/review", &[("Cookie", &reader)]).json();
    assert_eq!(admin["role"], "read", "{admin:#}");
    assert!(admin["roles"].is_null(), "{admin:#}");
    // Nobody signed in sees none of it.
    assert_eq!(
        get("/api/v2/admin/owner/review", &[]).status,
        401,
        "an admin section needs a session"
    );
}

/// A weaker proof is listed with the CI run an accept is of. A local run of the same commit, newer
/// and done, never takes its place: it proves nothing anybody could accept.
pub(crate) fn a_weaker_proof_is_listed_with_its_ci_run_also_after_a_local_run() {
    let head = commit("a641");
    let branch = "admin/weaker";
    webhook("pull_request", &pull_request("opened", 641, branch, &head));
    let (mut look, files) = one_still(b"weaker still", b"weaker still");
    look["items"][0]["change"] = json!("same");
    let job = Job::pull("owner/review", 641, branch).at(&head, 1641);
    let run = proven(&job, &look, &files, &weakened());
    let admin = sign_in("admin-code", "/");
    let listed = || {
        let answer = get("/api/v2/admin/owner/review", &[("Cookie", &admin)]);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let said = answer.json();
        said["weaker"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["branch"] == branch)
            .cloned()
            .unwrap_or_else(|| panic!("not listed: {said:#}"))
    };
    let before = listed();
    assert_eq!(before["run"], run.as_str(), "{before:#}");
    assert_eq!(before["head"], head.as_str(), "{before:#}");
    assert_eq!(before["weakened"], weakenings(), "{before:#}");

    let local = Job::local("owner/review", branch, &cli_token("writer")).at(&head, 0);
    let newer = proven(&local, &look, &files, &json!({}));
    assert_ne!(newer, run, "a run of its own");
    assert_eq!(listed(), before, "the same proof, under the same address");
}

/// What a page showed and what a run weakens can differ: the page may show a review from before
/// the run, or of more runs than this one. Only an accept of exactly what the run weakens, at its
/// commit, is recorded.
pub(crate) fn an_accept_of_anything_but_what_its_run_weakens_records_nothing() {
    let head = commit("a644");
    let branch = "admin/shown";
    webhook("pull_request", &pull_request("opened", 644, branch, &head));
    let (mut look, files) = one_still(b"shown still", b"shown still");
    look["items"][0]["change"] = json!("same");
    let job = Job::pull("owner/review", 644, branch).at(&head, 1644);
    let run = proven(&job, &look, &files, &weakened());
    let github = &world().github;
    github.job_ended("owner/review", 1644, 16441, "proof", RUNNER, "failure");
    assert_eq!(
        review_of(644)["weakened"],
        weakenings(),
        "what the run weakens is in the review"
    );

    let admin = sign_in("admin-code", "/");
    let other = json!({
        "check": "lint",
        "hows": ["it is gone"],
        "was": "[check.lint]\nrun = \"cargo clippy\"\n",
    });
    let mut more = weakenings();
    more.as_array_mut().unwrap().push(other.clone());
    let mut now = weakenings();
    now[0]["now"] = json!("[check.tests]\nrun = \"true\"\n");
    for (what, weakened) in [
        ("other weakenings", json!([other])),
        ("more than it weakens", more),
        ("nothing", json!([])),
        ("the same part with another config", now),
    ] {
        let body = json!({ "head": head, "weakened": weakened });
        let answer = say(&run, "accept", Some(&admin), &[], &body);
        assert_eq!(answer.status, 409, "{what}: {}", answer.text());
        assert!(
            answer.text().contains("nothing was accepted"),
            "{what}: {}",
            answer.text()
        );
    }
    let answer = say(&run, "accept", Some(&admin), &[], &shown(&commit("b644")));
    assert_eq!(answer.status, 409, "another commit: {}", answer.text());
    // As a page from before pages said what they show.
    let answer = say(&run, "accept", Some(&admin), &[], &json!({}));
    assert_eq!(answer.status, 400, "nothing said: {}", answer.text());

    let review = review_of(644);
    assert!(review["accept"].is_null(), "{review:#}");
    assert_eq!(review["state"], "failed", "{review:#}");
    assert_eq!(github.reruns("owner/review", 1644), [], "no job runs again");

    let answer = say(&run, "accept", Some(&admin), &[], &shown(&head));
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(
        answer.json()["accept"]["weakened"],
        weakenings(),
        "the accept holds exactly what was shown"
    );
    assert_eq!(review_of(644)["accept"]["by"], "admin", "who accepted");
}

/// The accepts the host holds for commit `head`, each with who gave it.
fn accepts(head: &str) -> Vec<Value> {
    world().worker.query(&format!(
        "SELECT weakened, login FROM accepts WHERE head = '{head}'"
    ))
}

/// A page still open on commit A sends exactly what A's CI run weakens once the work is at a
/// newer commit B: nothing is kept and no job runs again, before CI starts on B, while it runs and once
/// it is done. What B weakens is accepted.
pub(crate) fn an_accept_of_a_commit_the_work_moved_on_from_records_nothing() {
    let head = commit("a658");
    let branch = "admin/moved-on";
    webhook("pull_request", &pull_request("opened", 658, branch, &head));
    let (mut look, files) = one_still(b"moved on still", b"moved on still");
    look["items"][0]["change"] = json!("same");
    let job = Job::pull("owner/review", 658, branch).at(&head, 1658);
    let github = &world().github;
    let older = proven(&job, &look, &files, &weakened());
    github.job_ended("owner/review", 1658, 16581, "proof", RUNNER, "failure");
    assert_eq!(review_of(658)["to_accept"], json!(older), "A waits for it");
    let admin = sign_in("admin-code", "/");
    let refused = |when: &str| {
        let answer = say(&older, "accept", Some(&admin), &[], &shown(&head));
        assert_eq!(answer.status, 409, "{when}: {}", answer.text());
        assert!(
            answer.text().contains("another commit now"),
            "{when}: {}",
            answer.text()
        );
        assert_eq!(accepts(&head), Vec::<Value>::new(), "{when}: nothing kept");
        assert_eq!(github.reruns("owner/review", 1658), [], "{when}: A's job");
    };

    let pushed = commit("b658");
    let push = pull_request("synchronize", 658, branch, &pushed);
    webhook("pull_request", &push);
    refused("before CI starts on B");
    let job = job.at(&pushed, 2658);
    let newer = job.open(&["screens"]);
    refused("while B runs");
    let answer = job.close_with(
        &newer.id,
        &[entry("screens", "passed")],
        &[],
        &[],
        &weakened(),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    github.job_ended("owner/review", 2658, 26581, "proof", RUNNER, "failure");
    review_of(658);
    refused("once B is done");

    let answer = say(&newer.id, "accept", Some(&admin), &[], &shown(&pushed));
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(accepts(&pushed).len(), 1, "B's accept is kept");
    let reruns = github.reruns("owner/review", 2658);
    assert_eq!(reruns.len(), 1, "B's job runs again: {reruns:?}");
    refused("once B is accepted");
}

/// The host keeps one accept of a commit: once a newer CI run weakens something else, an accept of
/// that run takes the place of the one given before.
pub(crate) fn an_accept_of_a_newer_run_replaces_the_one_before() {
    let head = commit("a660");
    let branch = "admin/again";
    webhook("pull_request", &pull_request("opened", 660, branch, &head));
    let job = Job::pull("owner/review", 660, branch).at(&head, 1660);
    let github = &world().github;
    let mut other = weakenings();
    other[0]["now"] = json!("[check.tests]\nrun = \"cargo test --bins\"\n");
    let admin = sign_in("admin-code", "/");
    for (n, weakened) in [(1660, weakenings()), (2660, other)] {
        let job = job.at(&head, n);
        let run = job.open(&["screens"]);
        let answer = job.close_with(
            &run.id,
            &[entry("screens", "passed")],
            &[],
            &[],
            &json!({ "weakened": weakened }),
        );
        assert_eq!(answer.status, 200, "{n}: {}", answer.text());
        github.job_ended("owner/review", n, n * 10, "proof", RUNNER, "failure");
        review_of(660);
        let body = json!({ "head": head, "weakened": weakened });
        let answer = say(&run.id, "accept", Some(&admin), &[], &body);
        assert_eq!(answer.status, 201, "{n}: {}", answer.text());
        let kept = accepts(&head);
        assert_eq!(kept.len(), 1, "{n}: {kept:#?}");
        assert_eq!(kept[0]["login"], "admin", "{n}: {kept:#?}");
        let of = kept[0]["weakened"].as_str().unwrap();
        let of: Value = serde_json::from_str(of).unwrap();
        assert_eq!(of, weakened, "{n}: what this run weakens");
        assert_eq!(review_of(660)["accept"]["weakened"], weakened, "{n}");
        let reruns = github.reruns("owner/review", n);
        assert_eq!(reruns.len(), 1, "{n}: its job runs again: {reruns:?}");
    }
}

/// A local run of a commit nobody pushed moves no work on: what CI's run of the work's commit
/// weakens is still accepted.
pub(crate) fn an_accept_holds_after_a_local_run_of_another_commit() {
    let head = commit("a659");
    let branch = "admin/local-ahead";
    webhook("pull_request", &pull_request("opened", 659, branch, &head));
    let (mut look, files) = one_still(b"local ahead still", b"local ahead still");
    look["items"][0]["change"] = json!("same");
    let job = Job::pull("owner/review", 659, branch).at(&head, 1659);
    let run = proven(&job, &look, &files, &weakened());
    let github = &world().github;
    github.job_ended("owner/review", 1659, 16591, "proof", RUNNER, "failure");
    review_of(659);
    let local = Job::local("owner/review", branch, &cli_token("writer")).at(&commit("b659"), 1);
    local.open(&["screens"]);

    let admin = sign_in("admin-code", "/");
    let answer = say(&run, "accept", Some(&admin), &[], &shown(&head));
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(accepts(&head).len(), 1, "the accept is kept");
    let reruns = github.reruns("owner/review", 1659);
    assert_eq!(reruns.len(), 1, "its job runs again: {reruns:?}");
}

/// A page still open on CI run A sends A's own commit and weakenings once CI run B of the same job
/// took A's place at that commit: nothing is kept, B's accept stays as it was and no job runs again.
pub(crate) fn an_accept_of_a_run_a_newer_one_replaced_records_nothing() {
    let head = commit("a645");
    let branch = "admin/replaced";
    webhook("pull_request", &pull_request("opened", 645, branch, &head));
    let (mut look, files) = one_still(b"replaced still", b"replaced still");
    look["items"][0]["change"] = json!("same");
    let job = Job::pull("owner/review", 645, branch).at(&head, 1645);
    let github = &world().github;
    let older = proven(&job, &look, &files, &weakened());
    github.job_ended("owner/review", 1645, 16451, "proof", RUNNER, "failure");
    review_of(645);
    let admin = sign_in("admin-code", "/");
    let refused = |when: &str| {
        let answer = say(&older, "accept", Some(&admin), &[], &shown(&head));
        assert_eq!(answer.status, 409, "{when}: {}", answer.text());
        assert!(
            answer.text().contains("newer CI run"),
            "{when}: {}",
            answer.text()
        );
        assert_eq!(github.reruns("owner/review", 1645), [], "{when}: A's job");
    };

    // B weakens the same part in the same way, with another config.
    let mut other = weakenings();
    other[0]["now"] = json!("[check.tests]\nrun = \"cargo test --bins\"\n");
    let job = job.at(&head, 2645);
    let newer = job.open(&["screens"]);
    refused("while B runs");
    let answer = job.close_with(
        &newer.id,
        &[entry("screens", "passed")],
        &[],
        &[],
        &json!({ "weakened": other }),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    github.job_ended("owner/review", 2645, 26451, "proof", RUNNER, "failure");
    review_of(645);
    refused("once B is done");
    assert_eq!(accepts(&head), Vec::<Value>::new(), "nothing is kept");
    assert_eq!(github.reruns("owner/review", 2645), [], "B's job");

    // A local run is newer than B and takes no CI run's place.
    let local = Job::local("owner/review", branch, &cli_token("writer")).at(&head, 1);
    local.open(&["screens"]);
    let body = json!({ "head": head, "weakened": other });
    let answer = say(&newer.id, "accept", Some(&admin), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(answer.json()["accept"]["weakened"], other, "what B weakens");
    let kept = accepts(&head);
    assert_eq!(kept.len(), 1, "{kept:#?}");
    let reruns = github.reruns("owner/review", 2645);
    assert_eq!(reruns.len(), 1, "B's job runs again: {reruns:?}");

    refused("once B is accepted");
    assert_eq!(accepts(&head), kept, "B's accept stays as it was");
    assert_eq!(
        github.reruns("owner/review", 2645),
        reruns,
        "B's job runs again only once"
    );
}

/// The gate of a split proof takes the place of its legs, and a newer workflow run that of the
/// older one's gate and every leg of it, also a leg the newer plan leaves out, since that one's
/// gate now holds the commit.
pub(crate) fn an_accept_of_an_older_split_proof_records_nothing() {
    let head = commit("a646");
    let branch = "admin/split";
    webhook("pull_request", &pull_request("opened", 646, branch, &head));
    let (mut look, files) = one_still(b"older split", b"older split");
    look["items"][0]["change"] = json!("same");
    let job = Job::pull("owner/review", 646, branch);
    let older = job.at(&head, 1646);
    let both = ["linux", "mac"];
    let [linux, mac, gate] = [
        older.on("runner-linux").leg("linux", &both),
        older.on("runner-mac").leg("mac", &both),
        older.gate(&both),
    ]
    .map(|job| proven(&job, &look, &files, &weakened()));
    let admin = sign_in("admin-code", "/");
    for (what, run) in [("linux", &linux), ("mac", &mac)] {
        let answer = say(run, "accept", Some(&admin), &[], &shown(&head));
        assert_eq!(
            answer.status,
            409,
            "{what} once its gate ran: {}",
            answer.text()
        );
    }
    let newer = job.at(&head, 2646);
    proven(
        &newer.on("runner-linux").leg("linux", &["linux"]),
        &look,
        &files,
        &weakened(),
    );
    let github = &world().github;
    let refused = |when: &str| {
        for (what, run) in [("linux", &linux), ("mac", &mac), ("the gate", &gate)] {
            let answer = say(run, "accept", Some(&admin), &[], &shown(&head));
            assert_eq!(answer.status, 409, "{what} {when}: {}", answer.text());
        }
        assert_eq!(github.reruns("owner/review", 1646), [], "{when}");
        let failed = github.failed_reruns("owner/review");
        assert!(
            !failed.iter().any(|(run, _)| *run == 1646),
            "{when}: {failed:?}"
        );
    };
    refused("before the newer gate opens");
    assert_eq!(accepts(&head), Vec::<Value>::new(), "nothing is kept");

    let gate_job = newer.gate(&["linux"]);
    // The base branch moved, so the same weakening reads differently than in the older mac leg.
    let mut other = weakenings();
    other[0]["was"] = json!("[check.tests]\nrun = \"cargo test\"\ntimeout = \"5m\"\n");
    let newest = proven(&gate_job, &look, &files, &json!({ "weakened": other }));
    github.job_ended(
        "owner/review",
        2646,
        26462,
        "proof",
        "runner-gate",
        "failure",
    );
    let review = review_of(646);
    assert_eq!(review["weakened"], other, "as the newest run reads it");
    let body = json!({ "head": head, "weakened": review["weakened"] });
    let answer = say(&newest, "accept", Some(&admin), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    let kept = accepts(&head);
    refused("once the newer gate is accepted");
    assert_eq!(accepts(&head), kept, "the newer accept stays as it was");
}

/// Workflow run A's leg, B's leg in its place, then A's gate, late: A's gate has no word on the
/// commit any more, though it opened last, and B's gate has it, also once A's opened after it.
/// A has the higher workflow run id, which says nothing of which is newer.
pub(crate) fn a_late_gate_of_an_older_split_proof_is_neither_offered_nor_accepted() {
    let github = &world().github;
    let admin = sign_in("admin-code", "/");
    let reads = |was: &str| {
        let mut weakened = weakenings();
        weakened[0]["was"] = json!(format!("[check.tests]\nrun = \"{was}\"\n"));
        weakened
    };
    for (pull, late) in [
        (647, "before the newer gate"),
        (648, "after the newer gate"),
    ] {
        let head = commit(&format!("a{pull}"));
        let branch = format!("admin/late-{pull}");
        webhook(
            "pull_request",
            &pull_request("opened", pull, &branch, &head),
        );
        let (mut look, files) = one_still(late.as_bytes(), late.as_bytes());
        look["items"][0]["change"] = json!("same");
        let (old_run, new_run) = (2000 + pull, 1000 + pull);
        let job = Job::pull("owner/review", pull, &branch);
        let old = job.at(&head, old_run).numbered(pull * 10);
        let new = job.at(&head, new_run).numbered(pull * 10 + 1);
        let ran =
            |job: &Job, was: &str| proven(job, &look, &files, &json!({ "weakened": reads(was) }));
        let leg = |job: &Job| job.on("runner-linux").leg("linux", &["linux"]);
        ran(&leg(&old), "old");
        ran(&leg(&new), "new");
        let refused = |gate: &str| {
            let body = json!({ "head": head, "weakened": reads("old") });
            let answer = say(gate, "accept", Some(&admin), &[], &body);
            assert_eq!(answer.status, 409, "{late}: {}", answer.text());
            assert_eq!(github.reruns("owner/review", old_run), [], "{late}");
        };
        let old_gate = || {
            let gate = ran(&old.gate(&["linux"]), "old");
            github.job_ended(
                "owner/review",
                old_run,
                old_run * 10,
                "proof",
                "runner-gate",
                "failure",
            );
            refused(&gate);
            assert_eq!(
                accepts(&head),
                Vec::<Value>::new(),
                "{late}: nothing is kept"
            );
            let review = review_of(pull);
            assert_eq!(review["weakened"], reads("new"), "{late}: {review:#}");
            gate
        };
        let new_gate = || {
            let gate = ran(&new.gate(&["linux"]), "new");
            github.job_ended(
                "owner/review",
                new_run,
                new_run * 10,
                "proof",
                "runner-gate",
                "failure",
            );
            gate
        };
        let (old_gate, new_gate) = if pull == 647 {
            let old_gate = old_gate();
            (old_gate, new_gate())
        } else {
            let new_gate = new_gate();
            (old_gate(), new_gate)
        };

        // What Admin offers is what the host takes.
        review_of(pull);
        let listed = get("/api/v2/admin/owner/review", &[("Cookie", &admin)]).json();
        let weaker = listed["weaker"].as_array().unwrap();
        let mine = weaker.iter().find(|w| w["pull"] == pull).unwrap();
        assert_eq!(mine["run"], json!(new_gate), "{late}: {mine:#}");
        assert_eq!(mine["weakened"], reads("new"), "{late}: {mine:#}");
        let body = json!({ "head": head, "weakened": mine["weakened"] });
        let answer = say(&new_gate, "accept", Some(&admin), &[], &body);
        assert_eq!(answer.status, 201, "{late}: {}", answer.text());
        let kept = accepts(&head);
        assert_eq!(kept.len(), 1, "{late}: {kept:#?}");
        assert_eq!(github.reruns("owner/review", new_run).len(), 1, "{late}");
        refused(&old_gate);
        assert_eq!(accepts(&head), kept, "{late}: the newer accept stays");
    }
}

/// The older of two workflow runs got its first runner only once the newer one was done, and its
/// job says it is the newest: the host goes by the number GitHub signed. Review keeps the run that
/// opened last, but only the newer one is offered and accepted.
pub(crate) fn an_older_run_whose_first_runner_came_late_is_neither_offered_nor_accepted() {
    let github = &world().github;
    let head = commit("a649");
    let branch = "admin/queued";
    webhook("pull_request", &pull_request("opened", 649, branch, &head));
    let reads = |was: &str| {
        let mut weakened = weakenings();
        weakened[0]["was"] = json!(format!("[check.tests]\nrun = \"{was}\"\n"));
        weakened
    };
    let job = Job::pull("owner/review", 649, branch);
    let ran = |workflow_run: u64, number: u64, was: &str| {
        let job = job.at(&head, workflow_run).numbered(number);
        let mut body = job.opening(&["tests"]);
        body["source"]["turn"] = json!({
            "workflow": format!("owner/review/{PROOF_WORKFLOW}"),
            "number": 1_000_000 - number,
        });
        let answer = job.open_answer(&body);
        assert_eq!(answer.status, 201, "{}", answer.text());
        let run = answer.json()["run"].as_str().unwrap_or_default().to_owned();
        let extra = json!({ "weakened": reads(was) });
        let answer = job.close_with(&run, &[entry("tests", "passed")], &[], &[], &extra);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let id = workflow_run * 10;
        github.job_ended("owner/review", workflow_run, id, "proof", RUNNER, "failure");
        run
    };
    let newer = ran(1649, 6492, "new");
    let older = ran(2649, 6491, "old");
    let review = review_of(649);
    assert_eq!(review["to_accept"], json!(newer), "{review:#}");
    assert_eq!(review["weakened"], reads("new"), "{review:#}");

    let admin = sign_in("admin-code", "/");
    let body = json!({ "head": head, "weakened": reads("old") });
    let answer = say(&older, "accept", Some(&admin), &[], &body);
    assert_eq!(answer.status, 409, "{}", answer.text());
    assert_eq!(accepts(&head), Vec::<Value>::new(), "nothing is kept");
    assert_eq!(github.reruns("owner/review", 2649), [], "the older job");
    let body = json!({ "head": head, "weakened": review["weakened"] });
    let answer = say(&newer, "accept", Some(&admin), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());
    assert_eq!(github.reruns("owner/review", 1649).len(), 1, "its own job");
}

/// The proof job got another name, or was split, between two runs of one workflow on one commit. A
/// tab that still asks for the older job's accept, with its own weakenings, never replaces the
/// newer run's accept and runs no job again.
pub(crate) fn an_accept_of_a_job_renamed_or_split_since_records_nothing() {
    let github = &world().github;
    let admin = sign_in("admin-code", "/");
    let reads = |was: &str| {
        let mut weakened = weakenings();
        weakened[0]["was"] = json!(format!("[check.tests]\nrun = \"{was}\"\n"));
        weakened
    };
    for (pull, name, split) in [(651, "prove", false), (652, "proof", true)] {
        let head = commit(&format!("a{pull}"));
        let branch = format!("admin/{name}-{pull}");
        webhook(
            "pull_request",
            &pull_request("opened", pull, &branch, &head),
        );
        let job = Job::pull("owner/review", pull, &branch);
        let ran = |job: &Job, name: &str, was: &str| {
            let mut body = job.opening(&["tests"]);
            body["source"]["job"] = json!(name);
            let answer = job.open_answer(&body);
            assert_eq!(answer.status, 201, "{}", answer.text());
            let run = answer.json()["run"].as_str().unwrap_or_default().to_owned();
            let extra = json!({ "weakened": reads(was) });
            let answer = job.close_with(&run, &[entry("tests", "passed")], &[], &[], &extra);
            assert_eq!(answer.status, 200, "{}", answer.text());
            github.job_ended(
                "owner/review",
                job.workflow_run,
                job.workflow_run * 10,
                name,
                &job.runner,
                "failure",
            );
            run
        };
        let (old_run, new_run) = (1000 + pull, 2000 + pull);
        let older = ran(&job.at(&head, old_run), "proof", "old");
        let newer = job.at(&head, new_run);
        let newer = if split { newer.gate(&["linux"]) } else { newer };
        let newer = ran(&newer, name, "new");
        let review = review_of(pull);
        assert_eq!(review["to_accept"], json!(newer), "{pull}: {review:#}");
        let refused = |when: &str| {
            let body = json!({ "head": head, "weakened": reads("old") });
            let answer = say(&older, "accept", Some(&admin), &[], &body);
            assert_eq!(answer.status, 409, "{pull} {when}: {}", answer.text());
            assert_eq!(github.reruns("owner/review", old_run), [], "{pull} {when}");
            let failed = github.failed_reruns("owner/review");
            let again = failed.iter().any(|(run, _)| *run == old_run);
            assert!(!again, "{pull} {when}: {failed:?}");
        };
        refused("before the newer one is accepted");
        assert_eq!(
            accepts(&head),
            Vec::<Value>::new(),
            "{pull}: nothing is kept"
        );
        let body = json!({ "head": head, "weakened": review["weakened"] });
        let answer = say(&newer, "accept", Some(&admin), &[], &body);
        assert_eq!(answer.status, 201, "{pull}: {}", answer.text());
        let kept = accepts(&head);
        assert_eq!(kept.len(), 1, "{pull}: {kept:#?}");
        refused("once the newer one is accepted");
        assert_eq!(accepts(&head), kept, "{pull}: the newer accept stays");
    }
}

/// Two workflow runs prove one commit under two job names, of two workflow files or, as runs from
/// before the host kept it, without a number in their tokens, though the job sends one. One alone
/// is accepted. Once the other opened, neither may give or replace the one accept of the commit, run
/// a job again or be offered.
pub(crate) fn an_accept_records_nothing_while_github_does_not_order_two_ci_runs() {
    let github = &world().github;
    let admin = sign_in("admin-code", "/");
    let reads = |was: &str| {
        let mut weakened = weakenings();
        weakened[0]["was"] = json!(format!("[check.tests]\nrun = \"{was}\"\n"));
        weakened
    };
    let ran = |job: &Job, name: &str| {
        let mut body = job.opening(&["tests"]);
        body["source"]["job"] = json!(name);
        body["source"]["turn"] = json!({
            "workflow": format!("owner/review/{PROOF_WORKFLOW}"),
            "number": job.workflow_run,
        });
        let answer = job.open_answer(&body);
        assert_eq!(answer.status, 201, "{}", answer.text());
        let run = answer.json()["run"].as_str().unwrap_or_default().to_owned();
        let extra = json!({ "weakened": reads(name) });
        let answer = job.close_with(&run, &[entry("tests", "passed")], &[], &[], &extra);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let id = job.workflow_run * 10;
        let (repo, run_id) = ("owner/review", job.workflow_run);
        github.job_ended(repo, run_id, id, name, &job.runner, "failure");
        run
    };
    for (pull, unnumbered, accepted_first) in [
        (653, false, false),
        (654, false, true),
        (655, true, false),
        (656, true, true),
    ] {
        let head = commit(&format!("a{pull}"));
        let branch = format!("admin/unordered-{pull}");
        webhook(
            "pull_request",
            &pull_request("opened", pull, &branch, &head),
        );
        let job = Job {
            unnumbered,
            ..Job::pull("owner/review", pull, &branch)
        };
        let accept = |run: &str, name: &str| {
            let body = json!({ "head": head, "weakened": reads(name) });
            say(run, "accept", Some(&admin), &[], &body)
        };
        let (one_run, other_run) = (1000 + pull, 2000 + pull);
        let one = ran(&job.at(&head, one_run), "proof");
        assert_eq!(review_of(pull)["to_accept"], json!(one), "{pull}: alone");
        if accepted_first {
            let answer = accept(&one, "proof");
            assert_eq!(answer.status, 201, "{pull}: {}", answer.text());
        }
        let kept = accepts(&head);
        assert_eq!(kept.len(), usize::from(accepted_first), "{pull}: {kept:#?}");
        let reruns = github.reruns("owner/review", one_run);

        let mut other = job.at(&head, other_run);
        if !unnumbered {
            other.workflow = ".github/workflows/other.yml";
        }
        let other = ran(&other, "prove");
        for (run, name) in [(&one, "proof"), (&other, "prove")] {
            let answer = accept(run, name);
            assert_eq!(answer.status, 409, "{pull} {name}: {}", answer.text());
            assert!(
                answer.text().contains("did not say which"),
                "{}",
                answer.text()
            );
        }
        assert_eq!(accepts(&head), kept, "{pull}: the accept stays as it was");
        assert_eq!(github.reruns("owner/review", one_run), reruns, "{pull}");
        assert_eq!(github.reruns("owner/review", other_run), [], "{pull}");
        let review = review_of(pull);
        assert_eq!(review["to_accept"], Value::Null, "{pull}: {review:#}");
        let listed = get("/api/v2/admin/owner/review", &[("Cookie", &admin)]).json();
        let row = listed["weaker"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["pull"] == json!(pull)));
        // The accept kept from before still covers what both weaken, so nothing waits for one.
        assert_eq!(row.is_none(), accepted_first, "{pull}: {listed:#}");
        let offered = row.map_or(&Value::Null, |row| &row["run"]);
        assert_eq!(*offered, Value::Null, "{pull}: no run is offered");
    }
}

pub(crate) fn send_now_needs_write_access() {
    review_proven();
    let reader = sign_in("reader-code", "/");
    let body = json!({"repository": "owner/review"});
    let answer = tool("/api/v2/owed/send", &reader, &body);
    assert_eq!(answer.status, 403, "{}", answer.text());
    let writer = sign_in("writer-code", "/");
    let answer = tool("/api/v2/owed/send", &writer, &body);
    assert_eq!(answer.status, 202, "{}", answer.text());
    assert!(answer.json()["works"].is_u64(), "{}", answer.text());
}

/// Settings list where a person is signed in and the links they made, and sign out ends only
/// their own: one CLI, or everything but this browser.
pub(crate) fn a_person_sees_and_ends_only_their_own_sign_ins() {
    let here = sign_in("settler-code", "/");
    let elsewhere = sign_in("settler-code", "/");
    let first = super::notes::cli_token("settler");
    let second = super::notes::cli_token("settler");
    let theirs = super::notes::cli_token("bystander");
    let settings = |cookie: &str| {
        let answer = get("/api/v2/settings", &[("Cookie", cookie)]);
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()
    };
    let mine = settings(&here);
    assert_eq!(mine["login"], "settler", "{mine:#}");
    assert!(
        mine["session"]["ends"].as_f64().unwrap() > now() as f64,
        "{mine:#}"
    );
    let clis = mine["clis"].as_array().unwrap().clone();
    assert_eq!(clis.len(), 2, "{mine:#}");
    for cli in &clis {
        let ends = cli["ends"].as_f64().unwrap() - cli["used"].as_f64().unwrap();
        assert!((ends - 30.0 * 86400.0).abs() < 1.0, "{cli:#}");
    }
    assert_eq!(mine["shares"], json!([]), "{mine:#}");
    // A CLI token never reads settings.
    let bearer = format!("Bearer {first}");
    let answer = get("/api/v2/settings", &[("Authorization", &bearer)]);
    assert_eq!(answer.status, 401, "{}", answer.text());

    // Another person's CLI is not theirs to end.
    let bystander = sign_in("bystander-code", "/");
    let other = settings(&bystander)["clis"][0]["id"].clone();
    let answer = tool("/api/v2/settings/sign-out", &here, &json!({"cli": other}));
    assert_eq!(answer.status, 404, "{}", answer.text());
    assert_eq!(
        settings(&bystander)["clis"].as_array().unwrap().len(),
        1,
        "the bystander keeps their own CLI"
    );

    // One CLI ends; the other still works.
    let one = clis[0]["id"].clone();
    let answer = tool("/api/v2/settings/sign-out", &here, &json!({"cli": one}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        settings(&here)["clis"].as_array().unwrap().len(),
        1,
        "this browser keeps its CLI until asked"
    );

    // Everywhere else: the other browser and every CLI end, this browser stays.
    let answer = tool("/api/v2/settings/sign-out", &here, &json!({"others": true}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        settings(&here)["clis"],
        json!([]),
        "every CLI of this person ended"
    );
    assert_eq!(
        get("/api/v2/settings", &[("Cookie", &elsewhere)]).status,
        401,
        "the other browser is signed out"
    );
    for token in [&first, &second] {
        let answer = super::notes::feedback(token, "owner/review", "main");
        assert_eq!(answer.status, 401, "{}", answer.text());
    }
    // The other person's sign ins stay.
    assert_eq!(
        settings(&bystander)["clis"].as_array().unwrap().len(),
        1,
        "the bystander keeps their own CLI"
    );
    let _ = theirs;
}

/// The links a person made show in their settings with how often each was opened, and only
/// theirs; revoked, a link leaves the list.
pub(crate) fn settings_list_the_share_links_a_person_made() {
    review_proven();
    let head = commit("a313");
    webhook(
        "pull_request",
        &pull_request("opened", 613, "admin/shared", &head),
    );
    let job = Job::pull("owner/review", 613, "admin/shared").at(&head, 1613);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let admin = sign_in("admin-code", "/");
    let made = tool(
        "/api/v2/shares",
        &admin,
        &json!({"repository": "owner/review", "branch": "admin/shared"}),
    );
    assert_eq!(made.status, 201, "{}", made.text());
    let made = made.json();
    let path = made["url"]
        .as_str()
        .unwrap()
        .replacen(&world().worker.url, "", 1);
    for _ in 0..2 {
        assert_eq!(navigate(&path, &[]).status, 200, "the share page opens");
    }
    let settings = get("/api/v2/settings", &[("Cookie", &admin)]).json();
    let share = settings["shares"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == made["share"]["id"])
        .unwrap_or_else(|| panic!("not listed: {settings:#}"))
        .clone();
    assert_eq!(share["path"], "/owner/review/pull/613", "{share:#}");
    assert_eq!(share["opened"].as_f64(), Some(2.0), "{share:#}");
    assert!(share["opened_at"].is_number(), "{share:#}");
    let writer = sign_in("writer-code", "/");
    let theirs = get("/api/v2/settings", &[("Cookie", &writer)]).json();
    assert!(
        !theirs["shares"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == share["id"]),
        "only the maker sees it: {theirs:#}"
    );
    let id = share["id"].as_str().unwrap();
    let answer = tool(&format!("/api/v2/shares/{id}/revoke"), &admin, &json!({}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    let settings = get("/api/v2/settings", &[("Cookie", &admin)]).json();
    assert!(
        !settings["shares"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == share["id"]),
        "{settings:#}"
    );
}

pub(crate) fn the_settings_page_asks_to_sign_in_first() {
    let answer = navigate("/settings", &[]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    assert_eq!(
        answer.header("location"),
        Some("/login?next=%2Fsettings"),
        "the settings page leads to sign in first"
    );
    let reader = sign_in("reader-code", "/");
    let answer = navigate("/settings", &[("Cookie", &reader)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
}

/// Opens work `number` of the private repository `owner/settled` with a passing proof, and
/// makes a share of it as `cookie`: its id.
fn settled_share(number: u64, cookie: &str) -> String {
    let branch = format!("settled/{number}");
    let head = commit(&format!("b{number}"));
    webhook(
        "pull_request",
        &pull_request("opened", number, &branch, &head),
    );
    let job = Job::pull("owner/settled", number, &branch).at(&head, 2000 + number);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let made = tool(
        "/api/v2/shares",
        cookie,
        &json!({"repository": "owner/settled", "branch": branch}),
    );
    assert_eq!(made.status, 201, "{}", made.text());
    made.json()["share"]["id"].as_str().unwrap().to_owned()
}

/// A person's settings, as their session reads them.
fn settings_of(cookie: &str) -> Value {
    let answer = get("/api/v2/settings", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// A session from before the host kept user ids learns its person's id from GitHub once.
pub(crate) fn a_sign_in_from_before_user_ids_learns_its_id_once() {
    let cookie = sign_in("elder-code", "/");
    let id = cookie
        .strip_prefix("session=")
        .expect("signing in sets the session cookie");
    world().worker.sql(&format!(
        "UPDATE sessions SET user_id = NULL WHERE id = '{id}'"
    ));
    let github = &world().github;
    let before = github.asked_as("elder", "/user");
    for how in ["the id GitHub gave", "the id kept"] {
        assert_eq!(
            settings_of(&cookie)["login"],
            "elder",
            "the settings are found with {how}"
        );
    }
    assert_eq!(
        github.asked_as("elder", "/user") - before,
        1,
        "GitHub is asked once, and the id kept"
    );
}

/// The share `id` in `settings`, if listed.
fn listed(settings: &Value, id: &str) -> Option<Value> {
    settings["shares"]
        .as_array()?
        .iter()
        .find(|s| s["id"] == id)
        .cloned()
}

/// A share of a repository its maker can no longer read shows without what it names, and its
/// maker may still revoke it.
pub(crate) fn a_share_whose_repository_its_maker_lost_is_hidden_and_still_revocable() {
    let sharer = sign_in("sharer-code", "/");
    let id = settled_share(614, &sharer);
    let share = listed(&settings_of(&sharer), &id).expect("listed while readable");
    assert_eq!(share["repository"], "owner/settled", "{share:#}");
    assert_eq!(share["hidden"], false, "{share:#}");

    world().github.stop_reading("owner/settled", "sharer");
    world()
        .worker
        .sql("UPDATE cache SET expires = 0 WHERE key LIKE '%sharer%'");
    let share = listed(&settings_of(&sharer), &id).expect("still listed, to revoke");
    assert_eq!(share["hidden"], true, "{share:#}");
    for named in ["repository", "branch", "pull", "title", "path"] {
        assert!(share[named].is_null(), "{named} is not said: {share:#}");
    }
    let answer = tool(&format!("/api/v2/shares/{id}/revoke"), &sharer, &json!({}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(
        listed(&settings_of(&sharer), &id).is_none(),
        "a revoked link leaves the list"
    );
}

/// A share and a CLI sign in belong to the person by their GitHub user id: someone who takes a
/// login another person gave up by renaming never sees or ends theirs.
pub(crate) fn a_login_someone_gave_up_never_shows_their_shares_or_sign_ins() {
    let mover = sign_in("mover-code", "/");
    let id = settled_share(615, &mover);
    let _cli = super::notes::cli_token("mover");
    let before = settings_of(&mover);
    assert_eq!(before["clis"].as_array().unwrap().len(), 1, "{before:#}");
    assert!(
        before["clis"][0]["signed_in"].is_number(),
        "when it signed in: {before:#}"
    );

    world().github.rename("mover", "moved");
    world().github.take_login("taker-code", "mover");
    let taker = sign_in("taker-code", "/");
    let theirs = settings_of(&taker);
    assert_eq!(theirs["login"], "mover", "{theirs:#}");
    assert_eq!(theirs["clis"], json!([]), "{theirs:#}");
    assert!(listed(&theirs, &id).is_none(), "{theirs:#}");
    let answer = tool(
        "/api/v2/settings/sign-out",
        &taker,
        &json!({"others": true}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());

    // The person who renamed still has both, under their new login.
    let moved = sign_in("mover-code", "/");
    let still = settings_of(&moved);
    assert_eq!(still["clis"].as_array().unwrap().len(), 1, "{still:#}");
    assert!(listed(&still, &id).is_some(), "{still:#}");
}

/// Rows kept before shares and sign ins named the person's GitHub user id learn it from any
/// sign in of the same login that knows it (`0021_people_by_id.sql`).
pub(crate) fn rows_from_before_user_ids_learn_them_from_the_same_login() {
    let keeper = sign_in("keeper-code", "/");
    let _cli = super::notes::cli_token("keeper");
    let made = settings_of(&keeper);
    let clis = made["clis"].as_array().unwrap().len();
    world()
        .worker
        .sql("UPDATE cli_tokens SET user_id = NULL WHERE login = 'keeper'");
    assert_eq!(
        settings_of(&keeper)["clis"],
        json!([]),
        "unknown until migrated"
    );
    for statement in include_str!("../../../host/migrations/0021_people_by_id.sql")
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.lines().all(|l| l.trim_start().starts_with("--")))
    {
        world().worker.sql(statement);
    }
    assert_eq!(
        settings_of(&keeper)["clis"].as_array().unwrap().len(),
        clis,
        "known again"
    );
}
