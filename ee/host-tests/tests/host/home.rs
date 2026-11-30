//! The home page: `/` is the app for anyone, and `GET /api/v2/home` tells a signed in person
//! what waits for them, their own works and the repositories they may see.

use super::repository::listing_pull;
use super::*;

/// What the home page shows the person signed in with `cookie`.
fn home(cookie: &str) -> Value {
    let answer = get("/api/v2/home", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The paths of the works in `section` of `home`.
fn paths<'a>(home: &'a Value, section: &str) -> Vec<&'a str> {
    home[section]
        .as_array()
        .unwrap_or_else(|| panic!("no {section}: {home:#}"))
        .iter()
        .filter_map(|w| w["path"].as_str())
        .collect()
}

pub(crate) fn the_home_page_is_for_anyone_and_its_data_needs_a_sign_in() {
    let page = get("/", &[]);
    assert_eq!(page.status, 200, "{}", page.text());
    assert!(page.text().contains("id=\"app\""), "{}", page.text());
    let data = get("/api/v2/home", &[]);
    assert_eq!(data.status, 401, "{}", data.text());
}

pub(crate) fn the_home_page_shows_what_waits_for_each_person_and_their_own_work() {
    Job::push("owner/listing", "main").open(&["tests"]);
    // The writer's pull request, whose weakening waits for an admin.
    let head = commit("h404");
    let answer = webhook(
        "pull_request",
        &listing_pull("opened", 404, "home/weakened", &head),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    let job = Job::pull("owner/listing", 404, "home/weakened").at(&head, 404);
    let run = job.open(&["tests"]);
    let answer = job.close_with(&run.id, &[entry("tests", "passed")], &[], &[], &weakened());
    assert_eq!(answer.status, 200, "{}", answer.text());
    // The writer's pull request that closed: nothing of it waits any more.
    let gone = commit("h405");
    Job::pull("owner/listing", 405, "home/closed")
        .at(&gone, 405)
        .open(&["tests"]);
    webhook(
        "pull_request",
        &listing_pull("opened", 405, "home/closed", &gone),
    );
    webhook(
        "pull_request",
        &listing_pull("closed", 405, "home/closed", &gone),
    );

    let admin = sign_in("admin-code", "/");
    let writer = sign_in("writer-code", "/");
    let reader = sign_in("reader-code", "/");
    // Each has been on the repository's page, so the host holds GitHub's word that they read it.
    // A load finds only a few repositories it holds no word on (`FINDS` in `home.rs`), and the
    // tests running beside this one make newer ones.
    for cookie in [&admin, &writer, &reader] {
        let page = live("/owner/listing", &[("Cookie", cookie)]);
        assert_eq!(page.status, 200, "{}", page.text());
    }
    // The webhooks' work ends after their answers.
    let mine = eventually(|| {
        let home = home(&writer);
        let mine: Vec<String> = paths(&home, "mine")
            .into_iter()
            .map(str::to_owned)
            .collect();
        mine.contains(&"/owner/listing/pull/404".to_owned())
            .then_some(home.clone())
            .ok_or(format!("{home:#}"))
    });
    assert_eq!(mine["login"], "writer", "the home is of who signed in");
    assert!(
        !paths(&mine, "mine").contains(&"/owner/listing/pull/405"),
        "a closed pull request is no one's work any more: {mine:#}"
    );
    assert!(
        !paths(&mine, "waits").contains(&"/owner/listing/pull/404"),
        "a weakening waits for an admin, not a writer: {mine:#}"
    );
    let listing = mine["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["repository"] == "owner/listing")
        .unwrap_or_else(|| panic!("owner/listing is not listed: {mine:#}"));
    assert_eq!(listing["main"]["work"]["branch"], "main", "{listing:#}");

    let admins = home(&admin);
    assert!(
        paths(&admins, "waits").contains(&"/owner/listing/pull/404"),
        "{admins:#}"
    );
    assert!(
        !paths(&admins, "mine").contains(&"/owner/listing/pull/404"),
        "{admins:#}"
    );
    let readers = home(&reader);
    assert!(
        !paths(&readers, "waits").contains(&"/owner/listing/pull/404"),
        "a reader says nothing, so nothing waits for them: {readers:#}"
    );

    // Someone GitHub shows nothing of the repository never sees it here.
    let stranger = sign_in("stranger-code", "/");
    let strangers = home(&stranger);
    assert!(
        strangers["repositories"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["repository"] != "owner/listing"),
        "{strangers:#}"
    );
}

pub(crate) fn the_health_of_a_repository_counts_its_ci_runs() {
    let first = Job::push("owner/health", "main").at(&commit("e001"), 501);
    let run = first.open(&["tests", "fmt"]);
    let mut flaky = entry("tests", "passed");
    flaky["seconds"] = json!(40.0);
    flaky["cases"] = json!([{"name": "a::b", "failed": false, "flaky": true}]);
    let answer = first.done(&run.id, &[flaky, entry("fmt", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let second = Job::push("owner/health", "main").at(&commit("e002"), 502);
    let run = second.open(&["tests"]);
    let mut failed = entry("tests", "failed");
    failed["seconds"] = json!(90.0);
    let answer = second.done(&run.id, &[failed], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    // A run still going counts once it ends with its proof.
    Job::push("owner/health", "feat/going")
        .at(&commit("e003"), 503)
        .open(&["tests"]);

    let reader = sign_in("reader-code", "/");
    let answer = get("/api/v2/health/owner/health", &[("Cookie", &reader)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let health = answer.json();
    assert_eq!(health["runs"], 2, "{health:#}");
    assert_eq!(
        health["checks"][0]["id"], "tests",
        "slowest first: {health:#}"
    );
    assert_eq!(health["checks"][0]["ran"], 2, "{health:#}");
    assert_eq!(health["checks"][0]["failed"], 1, "{health:#}");
    assert_eq!(health["checks"][0]["slowest"], 90.0, "{health:#}");
    assert_eq!(health["checks"][0]["newest"], 90.0, "{health:#}");
    assert_eq!(health["flaky"][0]["name"], "a::b", "{health:#}");
    assert_eq!(health["flaky"][0]["times"], 1, "{health:#}");
    assert_eq!(
        health["history"].as_array().map(Vec::len),
        Some(2),
        "one per run: {health:#}"
    );
    assert_eq!(
        health["history"][0]["passed"], false,
        "newest first: {health:#}"
    );
    assert_eq!(
        health["history"][0]["failed"],
        json!(["tests"]),
        "{health:#}"
    );
    assert_eq!(health["history"][0]["branch"], "main", "{health:#}");
    assert_eq!(
        health["history"][0]["path"], "/owner/health/work/main",
        "{health:#}"
    );
    assert_eq!(health["history"][1]["passed"], true, "{health:#}");
    assert_eq!(
        health["checks"][0]["trail"].as_array().map(Vec::len),
        Some(2),
        "aligned with the runs: {health:#}"
    );

    // A private repository's health is as hidden as its pages.
    let stranger = sign_in("stranger-code", "/");
    let answer = get("/api/v2/health/owner/health", &[("Cookie", &stranger)]);
    assert_eq!(answer.status, 404, "{}", answer.text());
    let answer = get("/api/v2/health/owner/health", &[]);
    assert_ne!(answer.status, 200, "{}", answer.text());
}

/// The landing page shows the host's own public repository to anyone: where its showcase
/// pictures load from and how its checks hold up.
pub(crate) fn the_landing_page_shows_the_showcase_repository_to_anyone() {
    let answer = get("/api/v2/landing", &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let landing = answer.json();
    assert_eq!(landing["repository"], "owner/showcase", "{landing:#}");
    assert!(
        landing["files"]
            .as_str()
            .is_some_and(|f| f.starts_with("http")),
        "the files origin: {landing:#}"
    );
    assert!(
        landing["health"]["checks"].is_array(),
        "a public repository's health: {landing:#}"
    );
}

/// The home page asks GitHub about a few repositories each time it loads, the unknown ones
/// first, and lists every one it has learned the person reads.
pub(crate) fn the_home_page_finds_a_persons_repositories_a_few_at_a_time() {
    let github = &world().github;
    // A job names its repository for as long as the tests run.
    let repos: Vec<&'static str> = (0..github::FOUND)
        .map(|i| &*Box::leak(format!("owner/found-{i}").into_boxed_str()))
        .collect();
    for (i, repo) in repos.iter().enumerate() {
        Job::push(repo, "main")
            .at(&commit(&format!("f{i:03}")), 600 + i as u64)
            .open(&["tests"]);
    }
    let asked = || -> usize {
        repos
            .iter()
            .map(|r| github.asked_as("finder", &format!("/repos/{r}")))
            .sum()
    };
    let finder = sign_in("finder-code", "/");
    let before = asked();
    let first = home(&finder);
    assert!(
        asked() - before <= 6,
        "one load asks GitHub about a few repositories, not every one: {} asks",
        asked() - before
    );
    let listed = |home: &Value| -> Vec<String> {
        home["repositories"]
            .as_array()
            .map(|r| {
                r.iter()
                    .filter_map(|w| w["repository"].as_str().map(str::to_owned))
                    .filter(|r| r.starts_with("owner/found-"))
                    .collect()
            })
            .unwrap_or_default()
    };
    assert!(
        listed(&first).len() < github::FOUND,
        "the first load cannot know them all yet: {first:#}"
    );
    // Each load learns a few more, until it knows them all.
    let all = eventually(|| {
        let home = home(&finder);
        (listed(&home).len() == github::FOUND)
            .then_some(home.clone())
            .ok_or(format!("{home:#}"))
    });
    let settled = asked();
    let again = home(&finder);
    assert_eq!(
        listed(&again),
        listed(&all),
        "the same list, from what it learned"
    );
    assert_eq!(
        asked(),
        settled,
        "a repository it knows of is not asked again so soon"
    );
}
