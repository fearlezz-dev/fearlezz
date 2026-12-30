//! The repository page: `/<owner>/<repo>` lists every work of the repository, newest activity
//! first, with where its latest run stands and what waits on it, live, for the people who may
//! see the repository's work pages.

use super::notes::{ask, cli_token};
use super::*;

/// The works of `owner/listing` as its page's live connection lists them, for `cookie`.
fn listing(cookie: &str) -> Value {
    let answer = live("/owner/listing", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The listed work whose page is at `path`.
fn listed<'a>(listing: &'a Value, path: &str) -> &'a Value {
    listing["works"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["path"] == path)
        .unwrap_or_else(|| panic!("{path} is not listed: {listing:#}"))
}

pub fn the_repository_page_lists_its_works_with_what_waits() {
    // A pull request whose pictures wait for a look and whose weakening waits for an admin.
    let job = Job::pull("owner/listing", 401, "list/pictures").at(&commit("l401"), 401);
    let pictures = job.open(&["screens"]);
    run_with_pictures(&job, &pictures.id);
    let shots = shots();
    let files: Vec<(&str, &[u8])> = shots
        .files
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    let answer = job.close_with(
        &pictures.id,
        &[entry("screens", "passed")],
        std::slice::from_ref(&shots.look),
        &files,
        &weakened(),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    // A branch whose proof failed.
    let failing = Job::push("owner/listing", "list/failed");
    let run = failing.open(&["tests"]);
    let answer = failing.done(&run.id, &[entry("tests", "failed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    // A developer's local run, still going.
    let local = Job::local("owner/listing", "list/local", &cli_token("writer"));
    local.open(&["tests"]);
    // A CI run still going.
    Job::push("owner/listing", "list/running").open(&["tests"]);
    // Last, a note on the pull request's pictures: its newest activity.
    let writer = sign_in("writer-code", "/");
    let body = ask(
        "card/light.png",
        "after",
        [0.1, 0.6, 0.3, 0.2],
        "Too tight.",
    );
    let answer = say(&pictures.id, "notes", Some(&writer), &[], &body);
    assert_eq!(answer.status, 201, "{}", answer.text());

    let reader = sign_in("reader-code", "/");
    let all = listing(&reader);
    assert_eq!(all["kind"], "snapshot");
    assert_eq!(all["repository"], "owner/listing");
    let order: Vec<&str> = all["works"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|w| w["path"].as_str())
        .filter(|p| {
            [
                "/owner/listing/pull/401",
                "/owner/listing/work/list/failed",
                "/owner/listing/work/list/local",
                "/owner/listing/work/list/running",
            ]
            .contains(p)
        })
        .collect();
    assert_eq!(
        order,
        [
            "/owner/listing/pull/401",
            "/owner/listing/work/list/running",
            "/owner/listing/work/list/local",
            "/owner/listing/work/list/failed",
        ],
        "newest activity first"
    );

    let pull = listed(&all, "/owner/listing/pull/401");
    assert_eq!(pull["work"]["branch"], "list/pictures");
    assert_eq!(pull["work"]["pull"]["number"], 401);
    assert_eq!(pull["work"]["pull"]["title"], "Pull request 401");
    assert_eq!(pull["latest"]["state"], "done");
    assert_eq!(pull["latest"]["source"]["kind"], "ci");
    // Two changed stills, a new one and a changed film; the flaky and the same one never wait,
    // and the one with a note needs change.
    assert_eq!(pull["pictures"], 3, "{pull:#}");
    assert_eq!(pull["notes"], 1, "{pull:#}");
    assert_eq!(pull["weakened"], true, "{pull:#}");

    let failed = listed(&all, "/owner/listing/work/list/failed");
    assert_eq!(failed["latest"]["state"], "done");
    assert_eq!(failed["latest"]["failed"], 1);
    assert_eq!(failed["pictures"], 0);
    assert_eq!(failed["weakened"], false);

    let local = listed(&all, "/owner/listing/work/list/local");
    assert_eq!(local["latest"]["state"], "running");
    assert_eq!(local["latest"]["source"]["kind"], "local");
    assert_eq!(local["latest"]["source"]["login"], "writer");
}

pub fn a_private_repository_page_needs_a_reader() {
    Job::push("owner/listing", "list/access").open(&["tests"]);
    let answer = navigate("/owner/listing", &[]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    assert_eq!(
        answer.header("location").unwrap(),
        "/login?next=%2Fowner%2Flisting"
    );
    let answer = live("/owner/listing", &[]);
    assert_eq!(answer.status, 401, "{}", answer.text());
    assert!(!answer.text().contains("list/"), "{}", answer.text());
    let stranger = sign_in("stranger-code", "/");
    assert_eq!(
        navigate("/owner/listing", &[("Cookie", &stranger)]).status,
        404
    );
    assert_eq!(live("/owner/listing", &[("Cookie", &stranger)]).status, 404);
    let reader = sign_in("reader-code", "/");
    let answer = navigate("/owner/listing", &[("Cookie", &reader)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    // A repository the host holds no work of is not found.
    let answer = navigate("/owner/nothing", &[("Cookie", &reader)]);
    assert_eq!(answer.status, 404, "{}", answer.text());
}

pub fn a_live_page_of_a_private_repository_ends_with_its_access() {
    let job = Job::push("owner/watched", "watched/live");
    let run = job.open(&["logout", "expiry", "kept", "lost"]);
    let url = world().worker.url.clone();
    let page = format!("{url}/owner/watched/work/watched/live");
    let running = |check: &str| {
        format!(r#"document.querySelector('[data-check="{check}"]')?.dataset.state === "running""#)
    };
    let gone = "!document.querySelector('[data-check]') && document.body.textContent.includes('sign in again')";
    let mut browser = browser::Browser::start();

    // Signed out: the page ends at the next event.
    let watcher = sign_in("watcher-code", "/");
    browser.sign_in(&url, &watcher);
    browser.open(&page);
    browser.wait_for("!!document.querySelector('[data-check=\"logout\"]')");
    let answer = get("/logout", &[("Cookie", &watcher)]);
    assert_eq!(answer.status, 302, "{}", answer.text());
    job.started(&run.id, "logout");
    browser.wait_for(gone);

    // The session expires: eight hours pass.
    let watcher = sign_in("watcher-code", "/");
    browser.sign_in(&url, &watcher);
    browser.open(&page);
    browser.wait_for("!!document.querySelector('[data-check=\"expiry\"]')");
    let id = watcher.strip_prefix("session=").unwrap();
    world().worker.sql(&format!(
        "UPDATE sessions SET expires = 0 WHERE id = '{id}'"
    ));
    job.started(&run.id, "expiry");
    browser.wait_for(gone);

    // GitHub takes the access away: the page keeps it while GitHub's word is cached, and ends
    // once it is asked again, five minutes later.
    let leaver = sign_in("leaver-code", "/");
    browser.sign_in(&url, &leaver);
    browser.open(&page);
    browser.wait_for("!!document.querySelector('[data-check=\"kept\"]')");
    world().github.stop_reading("owner/watched", "leaver");
    job.started(&run.id, "kept");
    browser.wait_for(&running("kept"));
    world()
        .worker
        .sql("UPDATE cache SET expires = 0 WHERE key = 'reads:leaver:owner/watched'");
    job.started(&run.id, "lost");
    browser.wait_for(gone);
}

pub fn the_repository_page_updates_live() {
    let job = Job::push("owner/listing", "list/live");
    Job::push("owner/listing", "list/before").open(&["tests"]);
    let reader = sign_in("reader-code", "/");
    let mut browser = browser::Browser::start();
    browser.sign_in(&world().worker.url, &reader);
    browser.open(&format!("{}/owner/listing", world().worker.url));
    browser.wait_for("!!document.querySelector('[data-listed]')");
    browser.eval("window.stayed = true");
    let row = r#"document.querySelector('[data-listed="/owner/listing/work/list/live"]')"#;
    let run = job.open(&["tests"]);
    browser.wait_for(&format!("{row}?.dataset.state === 'running'"));
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    browser.wait_for(&format!("{row}?.dataset.state === 'passed'"));
    // Each row leads to its work's page.
    assert_eq!(
        browser.eval(&format!("{row}.querySelector('a').getAttribute('href')")),
        json!("/owner/listing/work/list/live")
    );
    assert_eq!(
        browser.eval("window.stayed === true"),
        json!(true),
        "no reload"
    );
}

/// Pictures of the repository page, light and dark, wide and at phone width. Part of the
/// ignored `pictures`.
pub fn pictures(shoot: &dyn Fn(&mut browser::Browser, &str)) {
    the_repository_page_lists_its_works_with_what_waits();
    let mut browser = browser::Browser::start();
    browser.sign_in(&world().worker.url, &sign_in("reader-code", "/"));
    browser.open(&format!("{}/owner/listing", world().worker.url));
    for (view, (width, height, mobile)) in
        [("wide", (1280, 900, false)), ("phone", (390, 844, true))]
    {
        for dark in [false, true] {
            browser.view(width, height, mobile, dark);
            browser.wait_for("document.querySelectorAll('[data-listed]').length >= 4");
            let scheme = if dark { "dark" } else { "light" };
            shoot(&mut browser, &format!("repository-{view}-{scheme}"));
        }
    }
}

/// The `pull_request` webhook of `action` for pull request `number` of `owner/listing`, opened
/// by `writer`.
pub(crate) fn listing_pull(action: &str, number: u64, branch: &str, head: &str) -> Value {
    json!({
        "action": action,
        "number": number,
        "pull_request": {
            "number": number,
            "title": format!("Pull request {number}"),
            "html_url": format!("https://github.com/owner/listing/pull/{number}"),
            "head": {"sha": head, "ref": branch, "repo": {"full_name": "owner/listing"}},
            "base": {"ref": "main", "repo": {"full_name": "owner/listing"}},
            "user": {"login": "writer"},
        },
        "repository": {"full_name": "owner/listing"},
        "installation": {"id": 9},
    })
}

pub(crate) fn the_repository_page_names_its_default_branch_and_closed_pull_requests() {
    Job::push("owner/listing", "main").open(&["tests"]);
    let head = commit("l402");
    let job = Job::pull("owner/listing", 402, "list/closing").at(&head, 402);
    job.open(&["tests"]);
    let reader = sign_in("reader-code", "/");

    let before = listing(&reader);
    assert_eq!(before["main"], "main", "{before:#}");
    let open = listed(&before, "/owner/listing/pull/402");
    assert!(open["work"].get("closed").is_none(), "{open:#}");

    let answer = webhook(
        "pull_request",
        &listing_pull("closed", 402, "list/closing", &head),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    // The webhook's work ends after its answer.
    let pull = eventually(|| {
        let all = listing(&reader);
        let pull = listed(&all, "/owner/listing/pull/402").clone();
        (pull["work"]["closed"] == true)
            .then_some(pull)
            .ok_or(format!("{all:#}"))
    });
    assert!(
        pull["seq"].as_u64() > open["seq"].as_u64(),
        "the close is an event of the work"
    );
    let page = live("/owner/listing/pull/402", &[("Cookie", &reader)]);
    assert_eq!(page.json()["work"]["closed"], true, "{}", page.text());

    let answer = webhook(
        "pull_request",
        &listing_pull("reopened", 402, "list/closing", &head),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    eventually(|| {
        let all = listing(&reader);
        let pull = listed(&all, "/owner/listing/pull/402");
        pull["work"]
            .get("closed")
            .is_none()
            .then_some(())
            .ok_or(format!("{all:#}"))
    });
}

/// The `delete` webhook GitHub sends when `name`, a `kind` of ref of `owner/listing`, is deleted.
fn deleted(kind: &str, name: &str) -> Value {
    json!({
        "ref": name,
        "ref_type": kind,
        "pusher_type": "user",
        "repository": {"full_name": "owner/listing"},
        "installation": {"id": 9},
    })
}

/// A work without a pull request (a spike) has nothing else to close it: its branch deleted
/// closes it, once GitHub says it is gone, and a new run on the branch opens it again.
pub(crate) fn a_deleted_branch_closes_its_work() {
    let job = Job::push("owner/listing", "list/deleted");
    job.open(&["tests"]);
    // A tag of a work's branch name is no branch.
    Job::push("owner/listing", "list/tagged").open(&["tests"]);
    // A delete that comes late, after the branch was pushed again: GitHub still has it.
    Job::push("owner/listing", "list/pushed-again").open(&["tests"]);
    let reader = sign_in("reader-code", "/");
    let path = "/owner/listing/work/list/deleted";
    let before = listing(&reader);
    assert!(
        listed(&before, path)["work"].get("closed").is_none(),
        "{before:#}"
    );

    for answer in [
        webhook("delete", &deleted("tag", "list/tagged")),
        webhook("delete", &deleted("branch", "list/pushed-again")),
    ] {
        assert_eq!(answer.status, 202, "{}", answer.text());
    }
    world()
        .github
        .delete_branch("owner/listing", "list/deleted");
    let answer = webhook("delete", &deleted("branch", "list/deleted"));
    assert_eq!(answer.status, 202, "{}", answer.text());
    // The webhook's work ends after its answer.
    let all = eventually(|| {
        let all = listing(&reader);
        (listed(&all, path)["work"]["closed"] == true)
            .then_some(all.clone())
            .ok_or(format!("{all:#}"))
    });
    assert!(
        listed(&all, path)["seq"].as_u64() > listed(&before, path)["seq"].as_u64(),
        "the close is an event of the work"
    );
    for open in ["list/tagged", "list/pushed-again"] {
        let work = listed(&all, &format!("/owner/listing/work/{open}"));
        assert!(work["work"].get("closed").is_none(), "{open}: {all:#}");
    }
    let page = live(path, &[("Cookie", &reader)]);
    assert_eq!(page.json()["work"]["closed"], true, "{}", page.text());

    // GitHub has the branch again before CI runs on it: the room asks as soon as the run opens.
    let github = &world().github;
    github.push_branch("owner/listing", "list/deleted");
    let refs = "/repos/owner/listing/git/matching-refs/heads/list/deleted";
    let asked = github.asked("GET", refs);
    job.at(&commit("l403"), 403).open(&["tests"]);
    let after = listing(&reader);
    assert!(
        listed(&after, path)["work"].get("closed").is_none(),
        "a run on the branch again opens its work: {after:#}"
    );
    observed_work("owner/listing", "list/deleted");
    assert!(github.asked("GET", refs) > asked, "GitHub is asked again");
    let after = listing(&reader);
    assert!(
        listed(&after, path)["work"].get("closed").is_none(),
        "GitHub has the branch, so its work stays open: {after:#}"
    );
}

/// GitHub may have said that a branch is gone just before it was pushed again, and the room keep
/// that answer after CI or a developer began to open a run there and before the run is in. A
/// trigger on this one work alone keeps it at that very moment, as `reconcile::observe` does. The
/// run still opens the work, and only the branch deleted after it closes the work again.
pub(crate) fn a_branch_said_gone_as_its_run_opens_stays_open() {
    let branch = "list/pushed-as-asked";
    let path = &format!("/owner/listing/work/{branch}");
    let ci = Job::push("owner/listing", branch);
    ci.open(&["tests"]);
    observed_work("owner/listing", branch);
    let worker = &world().worker;
    let which = format!("repo = 'owner/listing' AND branch = '{branch}'");
    let works = worker.query(&format!("SELECT id FROM works WHERE {which}"));
    let work = works[0]["id"].as_str().unwrap();
    let reader = sign_in("reader-code", "/");

    let local = Job::local("owner/listing", branch, &cli_token("writer"));
    // `head_at` holds the round, which says that the trigger ran in it.
    for (round, who, job) in [
        (1, "CI", ci.at(&commit("l410"), 410)),
        (2, "a developer", local.at(&commit("l411"), 0)),
    ] {
        worker.sql(&format!(
            "CREATE TRIGGER said_gone_as_its_run_opens BEFORE INSERT ON runs WHEN NEW.work = '{work}' \
             BEGIN UPDATE works SET gone = 1, head_at = {round} WHERE id = NEW.work AND gone IS NULL; END"
        ));
        job.open(&["tests"]);
        worker.sql("DROP TRIGGER said_gone_as_its_run_opens");
        let kept = worker.query(&format!("SELECT head_at FROM works WHERE {which}"));
        assert_eq!(kept[0]["head_at"].as_f64(), Some(f64::from(round)), "{who}");
        let all = listing(&reader);
        assert!(
            listed(&all, path)["work"].get("closed").is_none(),
            "a run of {who} opens its work: {all:#}"
        );
    }

    world().github.delete_branch("owner/listing", branch);
    let answer = webhook("delete", &deleted("branch", branch));
    assert_eq!(answer.status, 202, "{}", answer.text());
    let all = listing(&reader);
    assert_eq!(listed(&all, path)["work"]["closed"], true, "{all:#}");
}

/// Has the schedule find the works `which` names overdue and waits until their rooms observed
/// each again, so each read what GitHub says now.
fn swept(sweep: &Sweep, which: &str) {
    overdue_where(which);
    let answer = sweep.run();
    assert_eq!(answer.status, 200, "{}", answer.text());
    observed_where(which);
}

/// Each open work is observed on its own cadence, which asks GitHub whether its branch is still
/// there, so a branch deleted while no webhook said so (before the app heard deletes) closes its
/// work too. A work only a local run made is never asked about: its branch may never have been
/// pushed.
pub(crate) fn the_schedule_closes_a_work_whose_branch_is_gone() {
    Job::push("owner/listing", "list/swept").open(&["tests"]);
    Job::push("owner/listing", "list/kept").open(&["tests"]);
    Job::local("owner/listing", "list/unpushed", &cli_token("writer")).open(&["tests"]);
    world().github.delete_branch("owner/listing", "list/swept");
    let asked = |branch: &str| {
        world().github.asked(
            "GET",
            &format!("/repos/owner/listing/git/matching-refs/heads/{branch}"),
        )
    };
    let reader = sign_in("reader-code", "/");
    let sweep = Sweep::hold();
    swept(
        &sweep,
        "repo = 'owner/listing' AND branch IN ('list/swept', 'list/kept', 'list/unpushed')",
    );
    let all = listing(&reader);
    let gone = listed(&all, "/owner/listing/work/list/swept");
    assert_eq!(gone["work"]["closed"], true, "{all:#}");
    assert_ne!(
        asked("list/kept"),
        0,
        "an open work's branch is asked about"
    );
    for open in ["list/kept", "list/unpushed"] {
        let work = listed(&all, &format!("/owner/listing/work/{open}"));
        assert!(work["work"].get("closed").is_none(), "{open}: {all:#}");
    }
    assert_eq!(
        asked("list/unpushed"),
        0,
        "a local run's branch is not asked about"
    );
}

/// A pull request merged or closed while no `closed` webhook reached the host (a delivery
/// lost) leaves its branch on GitHub, so no look at the branch closes its work. Observing the
/// work asks GitHub whether the pull request is still open instead, and closes the work of one
/// that is not.
pub(crate) fn the_schedule_closes_a_work_whose_pull_request_closed_unheard() {
    Job::pull("owner/listing", 406, "list/merged-unheard")
        .at(&commit("l406"), 406)
        .open(&["tests"]);
    Job::pull("owner/listing", 407, "list/still-open")
        .at(&commit("l407"), 407)
        .open(&["tests"]);
    world().github.close_pull("owner/listing", 406);
    let asked = |number: u64| {
        world()
            .github
            .asked("GET", &format!("/repos/owner/listing/pulls/{number}"))
    };
    let reader = sign_in("reader-code", "/");
    let sweep = Sweep::hold();
    swept(&sweep, "repo = 'owner/listing' AND pull IN (406, 407)");
    let all = listing(&reader);
    let merged = listed(&all, "/owner/listing/pull/406");
    assert_eq!(merged["work"]["closed"], true, "{all:#}");
    assert_ne!(asked(407), 0, "an open pull request is asked about");
    let open = listed(&all, "/owner/listing/pull/407");
    assert!(open["work"].get("closed").is_none(), "{all:#}");
    let page = live("/owner/listing/pull/406", &[("Cookie", &reader)]);
    assert_eq!(page.json()["work"]["closed"], true, "{}", page.text());
}

/// A listed work stands where the stored review of its head says, as its own page does: a push
/// no CI has opened a run of yet waits for CI, though the newest run, of the head before, passed.
pub(crate) fn a_listed_work_stands_where_its_review_says() {
    let head = commit("l409");
    let answer = webhook(
        "pull_request",
        &listing_pull("opened", 409, "list/standing", &head),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    let job = Job::pull("owner/listing", 409, "list/standing").at(&head, 409);
    let run = job.open(&["tests"]);
    let answer = job.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reader = sign_in("reader-code", "/");
    eventually(|| {
        let all = listing(&reader);
        let pull = listed(&all, "/owner/listing/pull/409").clone();
        (pull["standing"] == "passed")
            .then_some(())
            .ok_or(format!("{pull:#}"))
    });

    let next = commit("m409");
    let answer = webhook(
        "pull_request",
        &listing_pull("synchronize", 409, "list/standing", &next),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    // The webhook's work ends after its answer.
    let pull = eventually(|| {
        let all = listing(&reader);
        let pull = listed(&all, "/owner/listing/pull/409").clone();
        (pull["word"] == "waits for CI")
            .then_some(pull.clone())
            .ok_or(format!("{pull:#}"))
    });
    assert_eq!(pull["standing"], "running", "{pull:#}");
    assert_eq!(pull["latest"]["state"], "done", "{pull:#}");
    assert_eq!(pull["latest"]["head"], head.as_str(), "{pull:#}");
}

/// A listed work whose newest run is a local one says that CI failed its newest head, for more than
/// what it weakens, and stands where that run does all the same; a push ends it.
pub(crate) fn a_listed_local_run_says_that_ci_failed_the_newest_head() {
    let reader = sign_in("reader-code", "/");
    let shown = |number: u64, ready: &dyn Fn(&Value) -> bool| {
        eventually(|| {
            let all = listing(&reader);
            let pull = listed(&all, &format!("/owner/listing/pull/{number}")).clone();
            ready(&pull)
                .then(|| pull.clone())
                .ok_or(format!("{pull:#}"))
        })
    };
    let failed = |pull: &Value| pull["ci_failed"] == true;
    let silent = |pull: &Value| pull.get("ci_failed").is_none();
    // A failed check, one beside a weakening, and a weakening alone.
    let cases = [
        (411, "failed", json!({}), true),
        (412, "failed", weakened(), true),
        (413, "passed", weakened(), false),
    ];
    for (number, outcome, more, says) in &cases {
        let head = commit(&format!("l{number}"));
        let branch = format!("list/ci-failed-{number}");
        let answer = webhook(
            "pull_request",
            &listing_pull("opened", *number, &branch, &head),
        );
        assert_eq!(answer.status, 202, "{}", answer.text());
        let ci = Job::pull("owner/listing", *number, &branch).at(&head, *number);
        let run = ci.open(&["tests"]);
        let answer = ci.close_with(&run.id, &[entry("tests", outcome)], &[], &[], more);
        assert_eq!(answer.status, 200, "{}", answer.text());
        // CI's own run says it itself.
        let before = shown(*number, &|pull| pull["latest"]["state"] == "done");
        assert!(silent(&before), "{before:#}");

        let local = Job::local("owner/listing", &branch, &cli_token("writer")).at(&head, 0);
        let run = local.open(&["tests"]);
        let going = shown(*number, &|pull| pull["latest"]["source"]["kind"] == "local");
        assert_eq!(failed(&going), *says, "{going:#}");
        assert_eq!(going["standing"], "running", "{going:#}");
        let answer = local.done(&run.id, &[entry("tests", "passed")], &[]);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let done = shown(*number, &|pull| pull["latest"]["state"] == "done");
        assert_eq!(failed(&done), *says, "{done:#}");
        let stands = if *more == json!({}) {
            "passed"
        } else {
            "waits"
        };
        assert_eq!(done["standing"], stands, "{done:#}");
        assert!(done["seq"].as_u64() > before["seq"].as_u64(), "{done:#}");
    }

    // A push no CI proved yet: the failure was an older head's.
    let next = commit("m411");
    let answer = webhook(
        "pull_request",
        &listing_pull("synchronize", 411, "list/ci-failed-411", &next),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    let pushed = shown(411, &silent);
    assert_eq!(pushed["latest"]["source"]["kind"], "local", "{pushed:#}");
}

/// CI may fail the newest head only after a local run of it opened. The row says so from then on,
/// whether that run still goes or passed already, and stands as it did in everything else.
pub(crate) fn a_listed_local_run_says_that_ci_failed_since_it_opened() {
    let reader = sign_in("reader-code", "/");
    for (number, passes_first) in [(414, false), (415, true)] {
        let head = commit(&format!("l{number}"));
        let branch = format!("list/ci-fails-later-{number}");
        let path = format!("/owner/listing/pull/{number}");
        let shown = |ready: &dyn Fn(&Value) -> bool| {
            eventually(|| {
                let all = listing(&reader);
                let pull = listed(&all, &path).clone();
                ready(&pull)
                    .then(|| pull.clone())
                    .ok_or(format!("{pull:#}"))
            })
        };
        let stands = |pull: &Value| {
            [
                "latest", "standing", "word", "waits", "pictures", "notes", "weakened", "conflict",
            ]
            .map(|field| pull[field].clone())
        };
        let answer = webhook(
            "pull_request",
            &listing_pull("opened", number, &branch, &head),
        );
        assert_eq!(answer.status, 202, "{}", answer.text());
        // CI's run opens first and still goes when the local one opens.
        let ci = Job::pull("owner/listing", number, &branch).at(&head, number);
        let proof = ci.open(&["tests"]);
        let local = Job::local("owner/listing", &branch, &cli_token("writer")).at(&head, 0);
        let run = local.open(&["tests"]);
        let pass = || {
            let answer = local.done(&run.id, &[entry("tests", "passed")], &[]);
            assert_eq!(answer.status, 200, "{}", answer.text());
            shown(&|pull| pull["latest"]["state"] == "done")
        };
        let before = if passes_first {
            pass()
        } else {
            shown(&|pull| pull["latest"]["source"]["kind"] == "local")
        };
        assert_eq!(before["latest"]["source"]["kind"], "local", "{before:#}");
        let standing = if passes_first { "passed" } else { "running" };
        assert_eq!(before["standing"], standing, "{before:#}");
        assert!(before.get("ci_failed").is_none(), "{before:#}");

        let answer = ci.done(&proof.id, &[entry("tests", "failed")], &[]);
        assert_eq!(answer.status, 200, "{}", answer.text());
        let failed = shown(&|pull| pull["ci_failed"] == true);
        assert_eq!(stands(&failed), stands(&before), "{failed:#}");
        assert!(
            failed["seq"].as_u64() > before["seq"].as_u64(),
            "{failed:#}"
        );

        if !passes_first {
            let passed = pass();
            assert_eq!(passed["ci_failed"], true, "{passed:#}");
            assert_eq!(passed["latest"]["source"]["kind"], "local", "{passed:#}");
            assert_eq!(passed["standing"], "passed", "{passed:#}");
        }
    }
}

/// The repository page holds its listing inline, so it draws without asking the host again; a
/// pull request's title is anyone's words, so nothing in it ends the block or opens a tag.
pub(crate) fn the_repository_page_draws_with_its_listing_inline() {
    let head = commit("l408");
    Job::pull("owner/listing", 408, "list/inline")
        .at(&head, 408)
        .open(&["tests"]);
    let mut reopened = listing_pull("reopened", 408, "list/inline", &head);
    reopened["pull_request"]["title"] = json!("</script><b id=x>&");
    let answer = webhook("pull_request", &reopened);
    assert_eq!(answer.status, 202, "{}", answer.text());
    let reader = sign_in("reader-code", "/");
    // The webhook's work ends after its answer.
    let page = eventually(|| {
        let page = navigate("/owner/listing", &[("Cookie", &reader)]);
        let text = page.text();
        text.contains("id=x").then_some(text.clone()).ok_or(text)
    });
    assert!(
        page.contains(r#"<script type="application/json" id="data">{"kind":"snapshot""#),
        "{page}"
    );
    assert!(!page.contains("<b id=x>"), "{page}");
    assert!(
        page.contains(r"\u003c/script\u003e\u003cb id=x\u003e\u0026"),
        "{page}"
    );
}

/// The page lists only so many works: closed ones never take the place of an open one, however
/// quiet, and it is told when open ones alone fill the list, so it never says all is well then.
pub(crate) fn an_open_work_is_listed_before_any_closed_one() {
    let quiet = Job::push("owner/busy", "busy/quiet");
    let run = quiet.open(&["tests"]);
    let answer = quiet.done(&run.id, &[entry("tests", "failed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let worker = &world().worker;
    // Closed since, each with newer activity.
    worker.sql(
        "INSERT INTO works (id, repo, repository, branch, active, gone) \
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200) \
         SELECT 'busy-' || i, 'owner/busy', 'owner/busy', 'busy/' || i, 4000000000 + i, 1 FROM n",
    );
    let path = "/owner/busy/work/busy/quiet";
    let page = || live("/owner/busy", &[]).json();
    let reader = sign_in("reader-code", "/");
    let admin = || get("/api/v2/admin/owner/busy", &[("Cookie", &reader)]).json();
    assert_eq!(
        admin()["swept"]["cut"],
        false,
        "Admin looked at every open work"
    );
    let all = page();
    assert_eq!(
        listed(&all, path)["standing"],
        "failed",
        "the quiet work is listed as it stands"
    );
    assert!(all.get("cut").is_none(), "every open one is listed");
    let works = all["works"].as_array().unwrap();
    assert_eq!(works.len(), 200, "closed ones fill what is left");
    assert_eq!(
        works[0]["work"]["branch"], "busy/200",
        "newest activity first"
    );
    assert_eq!(works[199]["path"], path, "the quiet open work is last");
    // All open: the oldest does not fit, and the page is told.
    worker.sql("UPDATE works SET gone = NULL WHERE repo = 'owner/busy'");
    let all = page();
    assert_eq!(
        all["works"].as_array().unwrap().len(),
        200,
        "as many as fit"
    );
    assert_eq!(all["cut"], true, "open ones alone fill the list");
    // Admin looks at fewer, and says so too.
    assert_eq!(
        admin()["swept"]["cut"],
        true,
        "Admin did not look at every one"
    );
    worker.sql("DELETE FROM works WHERE id LIKE 'busy-%'");
}
