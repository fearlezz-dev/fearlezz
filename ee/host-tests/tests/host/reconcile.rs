//! The host never depends on a webhook arriving, nor loses what it owes GitHub.
//!
//! Every work has a `due` time at which its room observes it: it reads the pull request, the
//! workflow runs of its branch, their attempts and their jobs again from GitHub and derives the
//! review from what GitHub says. A webhook only makes the work due now. The schedule wakes the
//! rooms of works whose due time passed while their alarm never ran, and does nothing else.
//!
//! What the host tells GitHub (the check run, the comment) is a desired state; it stays owed
//! until GitHub confirms it, and the host finds what it wrote before it creates anything, so an
//! answer GitHub lost never makes a second check run or comment.

use super::*;

/// Makes the work of pull request `number` of `owner/review` due long ago, as if its room's
/// alarm never ran, and runs the schedule, which wakes its room.
fn overdue(sweep: &Sweep, number: u64) {
    world().worker.sql(&format!(
        "UPDATE works SET due = 1 WHERE repo = 'owner/review' AND pull = {number}"
    ));
    let answer = sweep.run();
    assert_eq!(answer.status, 200, "{}", answer.text());
}

/// The rows of a query on the worker's database (`test-hooks`).
fn rows(sql: &str) -> Vec<Value> {
    world().worker.query(sql)
}

/// A pull request closed while its `closed` webhook never came: once its work is due, its
/// room asks GitHub and closes it. Nothing more is said on the pull request but its head's
/// check run.
pub(crate) fn a_closed_pull_request_whose_webhook_never_came_closes_its_work() {
    review_proven();
    let head = commit("a301");
    let branch = "reconcile/closed";
    webhook("pull_request", &pull_request("opened", 301, branch, &head));
    let job = Job::pull("owner/review", 301, branch).at(&head, 1301);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    published(301);

    world().github.close_pull("owner/review", 301);
    let sweep = Sweep::hold();
    overdue(&sweep, 301);
    eventually(|| {
        let page = live("/owner/review/pull/301", &[]).json();
        (page["work"]["closed"] == true)
            .then_some(())
            .ok_or(format!("{page:#}"))
    });
}

/// An attempt whose `completed` webhook never came ends the review once the work is due.
pub(crate) fn a_workflow_run_whose_end_never_came_ends_the_review() {
    review_proven();
    let head = commit("a302");
    let branch = "reconcile/attempt";
    webhook("pull_request", &pull_request("opened", 302, branch, &head));
    let job = Job::pull("owner/review", 302, branch).at(&head, 1302);
    for (job, leg) in [
        (job.on("runner-linux"), "linux"),
        (job.on("runner-macos"), "macos"),
    ] {
        let job = job.leg(leg, &["linux", "macos"]);
        let run = job.open(&["tests"]);
        let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
    send_run(&workflow_run("in_progress", 1302, 1, branch, &head));
    eventually(|| {
        let review = review_of(302);
        (review["state"] == "running")
            .then_some(())
            .ok_or(format!("{review:#}"))
    });

    // The attempt completes; its delivery is lost.
    world()
        .github
        .attempt(("owner/review", 1302, 1), "completed", Some("success"));
    let sweep = Sweep::hold();
    overdue(&sweep, 302);
    let review = eventually(|| {
        let review = published(302);
        (review["state"] == "approved")
            .then_some(review.clone())
            .ok_or(format!("{review:#}"))
    });
    assert_eq!(check_run(&head).state(), "success", "{review:#}");
}

/// A job that ended without its run saying done, while its `completed` webhook never came,
/// closes the run as cancelled once the work is due.
pub(crate) fn a_job_whose_end_never_came_cancels_its_run() {
    review_proven();
    let head = commit("a303");
    let branch = "reconcile/job";
    webhook("pull_request", &pull_request("opened", 303, branch, &head));
    let job = Job::pull("owner/review", 303, branch).at(&head, 1303);
    let run = job.open(&["tests"]);
    job.started(&run.id, "tests");
    let payload = workflow_job("in_progress", 1303, "proof", Some(RUNNER), branch, &head);
    let id = payload["workflow_job"]["id"].as_u64().unwrap();
    webhook("workflow_job", &payload);

    // The job ends; its delivery is lost.
    world()
        .github
        .job_moved("owner/review", id, "completed", Some("cancelled"));
    let sweep = Sweep::hold();
    overdue(&sweep, 303);
    eventually(|| {
        let page = live("/owner/review/pull/303", &[]).json();
        (page["runs"][0]["state"] == "cancelled" && page["review"]["state"] == "cancelled")
            .then_some(())
            .ok_or(format!("{page:#}"))
    });
    published(303);
    assert_eq!(
        check_run(&head).state(),
        "cancelled",
        "the check run says the run was cancelled"
    );
}

/// The schedule wakes only works whose due time passed: it asks GitHub nothing of a work that
/// is not due, so no loop of its own sweeps branches, conflicts, attempts or silent runs.
pub(crate) fn the_schedule_wakes_only_works_that_are_due() {
    review_proven();
    let github = &world().github;
    let head = commit("a304");
    let branch = "reconcile/not-due";
    webhook("pull_request", &pull_request("opened", 304, branch, &head));
    published(304);
    // Not due for a day.
    world().worker.sql(
        "UPDATE works SET due = unixepoch() + 86400 WHERE repo = 'owner/review' AND pull = 304",
    );
    let asked = "/repos/owner/review/pulls/304";
    let before = github.asked("GET", asked);
    let sweep = Sweep::hold();
    let answer = sweep.run();
    assert_eq!(answer.status, 200, "{}", answer.text());
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(github.asked("GET", asked), before, "not due: not asked");

    overdue(&sweep, 304);
    eventually(|| {
        let now = github.asked("GET", asked);
        (now > before)
            .then_some(())
            .ok_or(format!("asked {now} times"))
    });
    // Observed, it is due again later.
    eventually(|| {
        let due = rows(
            "SELECT due FROM works WHERE repo = 'owner/review' AND pull = 304 AND due > unixepoch()",
        );
        (!due.is_empty())
            .then_some(())
            .ok_or("still due".to_owned())
    });
}

/// A job state GitHub answers that is older than one the host holds (a read that lags behind a
/// newer one) never takes its place: a completed job stays completed.
pub(crate) fn an_older_job_state_never_overwrites_a_newer_one() {
    review_proven();
    let github = &world().github;
    let head = commit("a305");
    let branch = "reconcile/order";
    webhook("pull_request", &pull_request("opened", 305, branch, &head));
    send_run(&workflow_run_of(
        ".github/workflows/lint.yml",
        "in_progress",
        1305,
        1,
        branch,
        &head,
    ));
    let payload = workflow_job("completed", 1305, "lint", Some(RUNNER), branch, &head);
    let id = payload["workflow_job"]["id"].as_u64().unwrap();
    webhook("workflow_job", &payload);
    let state = || {
        rows(&format!(
            "SELECT state FROM jobs WHERE repo = 'owner/review' AND id = {id}"
        ))
        .first()
        .map_or(Value::Null, |row| row["state"].clone())
    };
    eventually(|| {
        let now = state();
        (now == "completed").then_some(()).ok_or(format!("{now}"))
    });

    // GitHub answers an older state of the same job, and a stale webhook says it too.
    github.job_moved("owner/review", id, "in_progress", None);
    webhook(
        "workflow_job",
        &workflow_job("in_progress", 1305, "lint", Some(RUNNER), branch, &head),
    );
    let asked = "/repos/owner/review/actions/runs/1305/attempts/1/jobs";
    let before = github.asked("GET", asked);
    let sweep = Sweep::hold();
    overdue(&sweep, 305);
    eventually(|| {
        let now = github.asked("GET", asked);
        (now > before).then_some(()).ok_or(format!("{now}"))
    });
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(state(), "completed", "the newer state stays");
}

/// GitHub made the check run and the comment but its answers were lost: the publish stays owed,
/// and once GitHub answers again the host finds what it wrote before, so the pull request still
/// has one check run and one comment.
pub(crate) fn a_publish_whose_answer_was_lost_stays_owed_and_writes_once() {
    let github = &world().github;
    let head = commit("a306");
    let job = Job::pull("owner/lost", 306, "lost/work").at(&head, 1306);
    github.stall("owner/lost", Some(github::Stall::Lose));
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    // Owed: the host keeps writing while GitHub's answers are lost.
    let failed = github.stalled("owner/lost");
    eventually_within(Duration::from_secs(30), || {
        let now = github.stalled("owner/lost");
        (now >= failed + 2).then_some(()).ok_or(format!("{now}"))
    });
    let owed = rows(
        "SELECT o.kind FROM outbox o JOIN works w ON w.id = o.work \
         WHERE w.repo = 'owner/lost' AND w.pull = 306 \
         AND (o.sent_hash IS NULL OR o.sent_hash != o.desired_hash)",
    );
    assert!(!owed.is_empty(), "still owed while unconfirmed");

    github.stall("owner/lost", None);
    eventually_within(Duration::from_secs(30), || {
        let owed = rows(
            "SELECT o.kind FROM outbox o JOIN works w ON w.id = o.work \
             WHERE w.repo = 'owner/lost' AND w.pull = 306 \
             AND (o.sent_hash IS NULL OR o.sent_hash != o.desired_hash)",
        );
        owed.is_empty().then_some(()).ok_or(format!("{owed:?}"))
    });
    let runs = github.check_runs("owner/lost", &head);
    assert_eq!(runs.len(), 1, "one check run: {runs:?}");
    assert_eq!(runs[0].state(), "success", "{runs:?}");
    let comments = github.comments("owner/lost", 306);
    assert_eq!(comments.len(), 1, "one comment: {comments:?}");
}

/// A write GitHub refuses for good (`422`) is blocked with GitHub's reason, and not tried again
/// until the review moves.
pub(crate) fn a_publish_github_refuses_is_blocked_with_its_reason() {
    let github = &world().github;
    let head = commit("a307");
    let job = Job::pull("owner/refused", 307, "refused/work").at(&head, 1307);
    github.stall("owner/refused", Some(github::Stall::Refuse));
    let run = job.open(&["tests"]);
    let blocked = |kind: &str| {
        rows(&format!(
            "SELECT o.blocked FROM outbox o JOIN works w ON w.id = o.work \
             WHERE w.repo = 'owner/refused' AND w.pull = 307 AND o.kind = '{kind}'"
        ))
        .first()
        .map_or(Value::Null, |row| row["blocked"].clone())
    };
    let reason = eventually(|| {
        let reason = blocked("check_run");
        reason
            .as_str()
            .map(str::to_owned)
            .ok_or(format!("{reason}"))
    });
    assert!(reason.contains("422"), "{reason}");
    let refused = github.stalled("owner/refused");
    // The app's installation on the account coming back does not make a wrong body right.
    let answer = webhook(
        "installation",
        &json!({
            "action": "new_permissions_accepted",
            "installation": {"id": 18, "account": {"login": "owner"}},
        }),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        github.stalled("owner/refused"),
        refused,
        "a refused write is not tried again: {:#?}",
        github.stalled_writes("owner/refused")
    );

    // The review moves and GitHub takes writes again: the newer review is written.
    github.stall("owner/refused", None);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    eventually(|| {
        let runs = github.check_runs("owner/refused", &head);
        let state = runs.last().map(github::CheckRun::state);
        (state.as_deref() == Some("success"))
            .then_some(())
            .ok_or(format!("{runs:?}"))
    });
    assert_eq!(blocked("check_run"), Value::Null, "unblocked");
}

/// An attempt GitHub says waits for a person to approve it has not ended: once its work is
/// observed, its head still waits for CI.
pub(crate) fn an_attempt_waiting_for_approval_keeps_its_head_waiting() {
    review_proven();
    let head = commit("a308");
    let branch = "reconcile/approval";
    webhook("pull_request", &pull_request("opened", 308, branch, &head));
    send_run(&workflow_run("requested", 1308, 1, branch, &head));
    world().github.attempt(
        ("owner/review", 1308, 1),
        "completed",
        Some("action_required"),
    );
    let sweep = Sweep::hold();
    overdue(&sweep, 308);
    let held = eventually(|| {
        let held =
            rows("SELECT status FROM attempts WHERE repo = 'owner/review' AND workflow_run = 1308");
        (held.first().map(|r| r["status"].clone()) == Some(json!("action_required")))
            .then_some(held.clone())
            .ok_or(format!("{held:?}"))
    });
    assert_eq!(held.len(), 1, "{held:?}");
    let review = published(308);
    assert_eq!(review["state"], "ci", "{review:#}");
}

/// A person's comment that quotes the marker the app's comment carries is never taken for the
/// app's: the app makes its own and leaves theirs as it was.
pub(crate) fn a_person_s_comment_quoting_the_marker_is_never_taken() {
    let github = &world().github;
    let head = commit("a309");
    let quoted = "The app's comment ends with <!-- fearlezz-review -->";
    github.commented("owner/review", 309, "visitor", quoted);
    let job = Job::pull("owner/review", 309, "review/quoted").at(&head, 1309);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    published(309);
    let all = github.all_comments("owner/review", 309);
    let theirs: Vec<_> = all.iter().filter(|c| c.by.is_some()).collect();
    assert_eq!(theirs.len(), 1, "{all:?}");
    assert_eq!(theirs[0].bodies, vec![quoted.to_owned()], "left as it was");
    let ours = github.comments("owner/review", 309);
    assert_eq!(ours.len(), 1, "the app made its own: {all:?}");
    assert!(
        ours[0].bodies.iter().all(|b| b.contains("Fearlezz review")),
        "{ours:?}"
    );
}

/// A closed work is observed daily for a week after it closed, then no more: the schedule
/// leaves it alone. A webhook that names it (the pull request opened again, a push) wakes it.
pub(crate) fn a_work_closed_over_a_week_ago_is_observed_only_when_a_hint_names_it() {
    let github = &world().github;
    let head = commit("a310");
    let branch = "review/aged";
    let job = Job::pull("owner/review", 310, branch).at(&head, 1310);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    published(310);
    webhook("pull_request", &pull_request("closed", 310, branch, &head));
    eventually(|| {
        let closed = rows(
            "SELECT 1 FROM pulls WHERE repo = 'owner/review' AND number = 310 AND closed != 0",
        );
        (!closed.is_empty()).then_some(()).ok_or("open".to_owned())
    });

    let closed_at = rows(
        "SELECT closed_at FROM pulls WHERE repo = 'owner/review' AND number = 310 \
         AND closed_at IS NOT NULL",
    );
    assert!(!closed_at.is_empty(), "observing keeps when it closed");

    // A week and a day on, its last daily observing finds nothing more to watch.
    let sweep = Sweep::hold();
    world().worker.sql(
        "UPDATE pulls SET closed_at = unixepoch() - 8 * 86400 \
         WHERE repo = 'owner/review' AND number = 310",
    );
    overdue(&sweep, 310);
    eventually(|| {
        let left = rows(
            "SELECT due FROM works WHERE repo = 'owner/review' AND pull = 310 AND due IS NULL",
        );
        (!left.is_empty())
            .then_some(())
            .ok_or("still due".to_owned())
    });
    let pull = "/repos/owner/review/pulls/310";
    let asked = github.asked("GET", pull);
    let answer = sweep.run();
    assert_eq!(answer.status, 200, "{}", answer.text());
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(
        github.asked("GET", pull),
        asked,
        "the schedule leaves it alone"
    );
    drop(sweep);

    // Opened again: the webhook makes it due and its room observes it.
    webhook(
        "pull_request",
        &pull_request("reopened", 310, branch, &head),
    );
    assert!(github.asked("GET", pull) > asked, "a hint wakes it");
    let open = rows(
        "SELECT 1 FROM pulls WHERE repo = 'owner/review' AND number = 310 AND closed = 0 \
         AND closed_at IS NULL",
    );
    assert!(!open.is_empty(), "observed open again");
}

/// GitHub's installation webhooks are hints too: once the app's installation on a repository
/// is back, what GitHub refused while it was suspended is sent again at once.
pub(crate) fn an_installation_given_back_sends_what_was_refused_meanwhile() {
    let github = &world().github;
    let head = commit("a311");
    let job = Job::pull("owner/suspended", 311, "suspended/work").at(&head, 1311);
    let run = job.open(&["tests"]);
    github.suspend("owner/suspended");
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let blocked = || {
        rows(
            "SELECT o.kind FROM outbox o JOIN works w ON w.id = o.work \
             WHERE w.repo = 'owner/suspended' AND o.blocked IS NOT NULL",
        )
    };
    eventually(|| {
        let now = blocked();
        (!now.is_empty())
            .then_some(())
            .ok_or("not blocked".to_owned())
    });

    github.unsuspend("owner/suspended");
    let answer = webhook(
        "installation",
        &json!({
            "action": "unsuspend",
            "installation": {"id": 20, "account": {"login": "owner"}},
        }),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    eventually(|| {
        let runs = github.check_runs("owner/suspended", &head);
        let done = runs.last().is_some_and(|r| r.state() == "success");
        (done && blocked().is_empty())
            .then_some(())
            .ok_or(format!("{runs:?}"))
    });
}

/// Observing an unchanged pull request costs no rate limit: the host asks with the ETag of
/// GitHub's last answer, and GitHub answers `304 Not Modified`.
pub(crate) fn observing_an_unchanged_pull_request_asks_with_its_etag() {
    let github = &world().github;
    let head = commit("a312");
    let job = Job::pull("owner/review", 312, "review/etag").at(&head, 1312);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    published(312);
    let pull = "/repos/owner/review/pulls/312";
    let before = github.unchanged(pull);
    let sweep = Sweep::hold();
    overdue(&sweep, 312);
    eventually(|| {
        let now = github.unchanged(pull);
        (now > before).then_some(()).ok_or(format!("{now}"))
    });
}
