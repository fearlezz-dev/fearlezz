//! A pull request that conflicts with its base: GitHub cannot build its merge commit, so no
//! `pull_request` workflow runs and no CI run of its head ever reaches the host. Each time the
//! work is observed the host asks GitHub, as the app, whether its pull request merges, and while
//! its head has no CI run and no workflow attempt the review says the conflict, until a push
//! brings a new head. The repository page lists it as a merge conflict too.

use super::*;

/// How pull request `number` of `owner/review` stands on its repository page's listing.
fn listed(number: u64) -> Value {
    let reader = sign_in("reader-code", "/");
    let answer = live("/owner/review", &[("Cookie", &reader)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let listing = answer.json();
    let path = format!("/owner/review/pull/{number}");
    listing["works"]
        .as_array()
        .and_then(|w| w.iter().find(|w| w["path"] == path.as_str()))
        .cloned()
        .unwrap_or_else(|| panic!("{path} is not listed: {listing:#}"))
}

/// Makes the work of pull request `number` of `owner/review` due long ago, as if its room's
/// alarm never ran, so the schedule wakes its room and it is observed; waits until it was.
fn age(sweep: &Sweep, number: u64) {
    world().worker.sql(&format!(
        "UPDATE works SET due = 1 WHERE repo = 'owner/review' AND pull = {number}"
    ));
    let answer = sweep.run();
    assert_eq!(answer.status, 200, "{}", answer.text());
    eventually(|| {
        let due = world().worker.query(&format!(
            "SELECT due FROM works WHERE repo = 'owner/review' AND pull = {number} AND due <= unixepoch()"
        ));
        due.is_empty().then_some(()).ok_or(format!("{due:?}"))
    });
}

pub(crate) fn a_conflicting_pull_request_says_so_once_its_ci_never_came() {
    review_proven();
    let github = &world().github;
    let asked = "/repos/owner/review/pulls/292";
    let branch = "review/conflict";
    let head = commit("a292");
    github.mergeable("owner/review", 292, &head, None);
    webhook("pull_request", &pull_request("opened", 292, branch, &head));
    let review = published(292);
    assert_eq!(review["state"], "ci", "{review:#}");

    // No CI came. GitHub still computes whether it merges: nothing to say yet.
    let sweep = Sweep::hold();
    age(&sweep, 292);
    assert!(github.asked("GET", asked) > 0, "GitHub is asked");
    assert_eq!(
        review_of(292)["state"],
        "ci",
        "still waiting while GitHub computes"
    );

    // An open repository page lists it as waiting for its first run.
    let mut browser = browser::Browser::start();
    browser.sign_in(&world().worker.url, &sign_in("reader-code", "/"));
    browser.open(&format!("{}/owner/review", world().worker.url));
    let shown = r#"document.querySelector('[data-listed="/owner/review/pull/292"]')"#;
    browser.wait_for(&format!("{shown}?.dataset.state === 'none'"));
    browser.eval("window.stayed = true");

    // GitHub says it conflicts: the review says so, and the required check fails.
    github.mergeable("owner/review", 292, &head, Some(false));
    age(&sweep, 292);
    let review = published(292);
    assert_eq!(review["state"], "conflict", "{review:#}");
    assert_eq!(review["conflict"], "main", "{review:#}");
    let title = format!(
        "Merge conflict with main at {}: rebase on main or merge it in",
        head.get(..7).unwrap_or_default()
    );
    assert_eq!(title_of(&review), Some(&json!(title)), "{review:#}");
    let run = check_run(&head);
    assert_eq!(run.state(), "failure", "the required check completes");
    assert_eq!(
        run.field("output")["title"],
        json!(title),
        "the check run says why"
    );
    let comments = github.comments("owner/review", 292);
    assert_eq!(comments.len(), 1, "the comment says it: {comments:?}");
    assert!(
        comments[0]
            .bodies
            .last()
            .is_some_and(|b| b.contains(&title)),
        "{comments:?}"
    );

    // Its repository page lists it as a merge conflict with its base, with the failing works.
    let row = listed(292);
    assert_eq!(row["standing"], "conflict", "{row:#}");
    assert_eq!(row["conflict"], "main", "{row:#}");
    assert_eq!(row["word"], "merge conflict with main", "{row:#}");
    // The open page hears it live, without a reload.
    browser.wait_for(&format!("{shown}?.dataset.state === 'conflict'"));
    assert_eq!(
        browser.eval("window.stayed === true"),
        json!(true),
        "no reload"
    );

    // A push that resolves it starts over: its new head waits for CI.
    let fixed = commit("b292");
    webhook(
        "pull_request",
        &pull_request("synchronize", 292, branch, &fixed),
    );
    let review = published(292);
    assert_eq!(review["state"], "ci", "{review:#}");
    assert_eq!(review.get("conflict"), None, "{review:#}");
    assert_eq!(
        check_run(&fixed).state(),
        "queued",
        "the new head waits for CI"
    );
    let row = listed(292);
    assert_eq!(row["standing"], "none", "{row:#}");
    assert_eq!(row.get("conflict"), None, "{row:#}");
}

/// A head whose proof workflow GitHub started has CI: a conflict GitHub says of it is not the
/// review's word, which waits for that CI.
pub(crate) fn a_head_with_a_workflow_attempt_is_not_asked_about() {
    review_proven();
    let github = &world().github;
    let branch = "review/attempted";
    let head = commit("a293");
    github.mergeable("owner/review", 293, &head, Some(false));
    webhook("pull_request", &pull_request("opened", 293, branch, &head));
    published(293);
    send_run(&workflow_run("requested", 4193, 1, branch, &head));
    let sweep = Sweep::hold();
    age(&sweep, 293);
    assert_eq!(published(293)["state"], "ci", "it waits for its CI");
}
