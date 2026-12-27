//! A repository's releases, as its page lists them: what GitHub shows the app, never a draft,
//! for whoever may read the repository, and an honest answer when GitHub gives none.

use super::github::Failure;
use super::*;

/// A release as GitHub lists it; one without `published` is a draft.
fn release(tag: &str, name: &Value, published: Option<&str>) -> Value {
    json!({
        "tag_name": tag,
        "name": name,
        "draft": published.is_none(),
        "prerelease": tag.contains("-rc"),
        "created_at": "2026-01-01T00:00:00Z",
        "published_at": published,
        "html_url": format!("https://github.com/owner/any/releases/tag/{tag}"),
        "body": "Notes nobody asked the host to pass on.",
    })
}

fn listed(repo: &str) -> String {
    format!("/repos/{repo}/releases")
}

/// GitHub lists drafts to an app that may write, so the host leaves them out itself, and it
/// lists what is left by when it was published.
pub(crate) fn releases_are_the_published_ones_newest_first() {
    let github = &world().github;
    let mut all = vec![
        release("v3.0.0", &json!("The next one, still secret"), None),
        // It says it is no draft, yet nothing says when it was published.
        json!({"tag_name": "v2.9.0", "draft": false, "published_at": null, "html_url": "https://github.com/x"}),
        // A draft that carries a date is still a draft.
        json!({"tag_name": "v2.8.0", "name": "Also secret", "draft": true, "published_at": "2026-04-02T10:00:00Z", "html_url": "https://github.com/x"}),
        release("v1.0.0", &json!("First"), Some("2026-02-01T10:00:00Z")),
        release("v2.0.0-rc.1", &json!(""), Some("2026-03-01T10:00:00Z")),
        release("v2.0.0", &Value::Null, Some("2026-04-01T10:00:00Z")),
    ];
    github.set_releases("owner/releases", all.clone());
    let reader = sign_in("reader-code", "/");
    let path = "/api/v2/releases/owner/releases";
    let answer = get(path, &[("Cookie", &reader)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let url = |tag: &str| format!("https://github.com/owner/any/releases/tag/{tag}");
    assert_eq!(
        answer.json(),
        json!({
            "kind": "listed",
            "releases": [
                {"tag": "v2.0.0", "name": "v2.0.0", "published": 1_775_037_600.0, "prerelease": false, "url": url("v2.0.0")},
                {"tag": "v2.0.0-rc.1", "name": "v2.0.0-rc.1", "published": 1_772_359_200.0, "prerelease": true, "url": url("v2.0.0-rc.1")},
                {"tag": "v1.0.0", "name": "First", "published": 1_769_940_000.0, "prerelease": false, "url": url("v1.0.0")},
            ],
            "more": false,
        }),
        "only what is published, newest first, a release without a name by its tag"
    );
    assert!(
        !answer.text().contains("secret"),
        "nothing says a draft is there: {}",
        answer.text()
    );

    // Kept a while: a second look asks GitHub nothing.
    let asked = github.asked("GET", &listed("owner/releases"));
    assert_eq!(asked, 1, "asked once so far");
    all.push(release(
        "v4.0.0",
        &Value::Null,
        Some("2026-05-01T10:00:00Z"),
    ));
    github.set_releases("owner/releases", all);
    assert_eq!(
        get(path, &[("Cookie", &reader)]).status,
        200,
        "a second look is answered"
    );
    assert_eq!(
        github.asked("GET", &listed("owner/releases")),
        asked,
        "and asks GitHub nothing"
    );

    // Past ten, the page is told there are more.
    let many = (1..=12)
        .map(|n| {
            release(
                &format!("v0.{n}.0"),
                &Value::Null,
                Some(&format!("2026-01-{n:02}T00:00:00Z")),
            )
        })
        .collect();
    github.set_releases("owner/many-releases", many);
    let answer = get("/api/v2/releases/owner/many-releases", &[]).json();
    assert_eq!(
        answer["releases"].as_array().unwrap().len(),
        10,
        "at most ten are listed"
    );
    assert_eq!(
        answer["releases"][0]["tag"], "v0.12.0",
        "the last published first"
    );
    assert_eq!(answer["more"], true, "two are left out");
}

/// A private repository's releases are as hidden as its pages, and asking for them asks GitHub
/// nothing about them.
pub(crate) fn a_private_repositorys_releases_show_only_to_who_may_read_it() {
    let github = &world().github;
    github.set_releases(
        "owner/private-releases",
        vec![release(
            "v1.0.0",
            &Value::Null,
            Some("2026-02-01T10:00:00Z"),
        )],
    );
    let path = "/api/v2/releases/owner/private-releases";
    let stranger = sign_in("stranger-code", "/");
    let reader = sign_in("reader-code", "/");
    // Also once a reader's look has the host keep them.
    for round in ["before", "after"] {
        let answer = get(path, &[("Cookie", &stranger)]);
        assert_eq!(answer.status, 404, "{round}: {}", answer.text());
        let answer = get(path, &[]);
        assert_eq!(answer.status, 401, "{round}: {}", answer.text());
        if round == "before" {
            assert_eq!(
                github.asked("GET", &listed("owner/private-releases")),
                0,
                "a stranger has GitHub asked nothing"
            );
            assert_eq!(
                get(path, &[("Cookie", &reader)]).status,
                200,
                "who may read it sees them"
            );
        }
    }
    let answer = get(path, &[("Cookie", &reader)]);
    assert_eq!(
        answer.json()["releases"][0]["tag"],
        "v1.0.0",
        "a reader sees the release"
    );
    assert_eq!(
        answer.header("cache-control"),
        Some("no-store"),
        "a browser keeps none of it"
    );
}

/// No release, one GitHub does not show the app, and a GitHub that says nothing are three
/// answers: only the last is an error, and none of them is kept as a list.
pub(crate) fn releases_github_does_not_give_are_never_called_none() {
    let github = &world().github;
    github.set_releases("owner/no-releases", Vec::new());
    let path = "/api/v2/releases/owner/no-releases";
    let list = listed("owner/no-releases");
    for how in [
        Failure::Down,
        Failure::Limited,
        Failure::Secondary,
        Failure::Empty,
    ] {
        let failing = github.fail(&list, how);
        let answer = get(path, &[]);
        assert!(
            answer.status >= 500,
            "{how:?}: {} {}",
            answer.status,
            answer.text()
        );
        drop(failing);
    }
    let failing = github.fail(&list, Failure::Refused);
    let answer = get(path, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({"kind": "unavailable"}),
        "the app may not see them"
    );
    drop(failing);
    // Kept too, for a shorter while, so a page nobody may see releases on does not ask GitHub
    // at each look.
    let asked = github.asked("GET", &list);
    assert_eq!(
        get(path, &[]).json(),
        json!({"kind": "unavailable"}),
        "what GitHub refused is kept"
    );
    assert_eq!(github.asked("GET", &list), asked, "asked nothing again");
    world()
        .worker
        .sql("UPDATE cache SET expires = expires - 61 WHERE key = 'releases:owner/no-releases'");
    let answer = get(path, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({"kind": "listed", "releases": [], "more": false}),
        "a minute later the app may see them"
    );
}

/// Drafts fill GitHub's first page: the host reads on to what is published, and never says
/// there are more when only drafts are left.
pub(crate) fn releases_behind_many_drafts_are_still_found() {
    let github = &world().github;
    let drafts = |from: usize, to: usize| {
        (from..to).map(|n| release(&format!("v9.{n}.0"), &Value::Null, None))
    };
    let mut all: Vec<Value> = drafts(0, 100).collect();
    all.push(release(
        "v1.0.0",
        &Value::Null,
        Some("2026-02-01T10:00:00Z"),
    ));
    all.extend(drafts(100, 150));
    github.set_releases("owner/drafted-releases", all);
    // Its first page answers and the next one fails: that is an error, never a list cut short.
    let next = "/repos/owner/drafted-releases/releases?per_page=100&page=2";
    let failing = github.fail(next, Failure::Down);
    let answer = get("/api/v2/releases/owner/drafted-releases", &[]);
    assert!(answer.status >= 500, "{} {}", answer.status, answer.text());
    drop(failing);
    let before = github.asked("GET", &listed("owner/drafted-releases"));
    let answer = get("/api/v2/releases/owner/drafted-releases", &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let said = answer.json();
    assert_eq!(said["releases"].as_array().unwrap().len(), 1, "{said}");
    assert_eq!(
        said["releases"][0]["tag"], "v1.0.0",
        "the one published release is found"
    );
    assert_eq!(said["more"], false, "only drafts are left");
    let asked = github.asked("GET", &listed("owner/drafted-releases"));
    assert_eq!(asked - before, 2, "both pages, and no further");
}

/// What an older host kept in another shape is asked again, never an error.
pub(crate) fn kept_releases_that_no_longer_read_are_asked_again() {
    let github = &world().github;
    github.set_releases(
        "owner/kept-releases",
        vec![release(
            "v1.0.0",
            &Value::Null,
            Some("2026-02-01T10:00:00Z"),
        )],
    );
    let path = "/api/v2/releases/owner/kept-releases";
    assert_eq!(get(path, &[]).status, 200, "the list is kept");
    world()
        .worker
        .sql("UPDATE cache SET value = '{\"kind\":\"older\"}' WHERE key = 'releases:owner/kept-releases'");
    let answer = get(path, &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json()["releases"][0]["tag"],
        "v1.0.0",
        "asked again, the release is listed"
    );
}

/// One page is enough once it holds more than the page shows. Ten pages are the most: past them
/// a published one may be left, so the host fails instead of saying there is none.
pub(crate) fn releases_are_read_only_as_far_as_they_are_needed() {
    let github = &world().github;
    let published = |n: usize| {
        release(
            &format!("v1.{n}.0"),
            &Value::Null,
            Some("2026-02-01T10:00:00Z"),
        )
    };
    github.set_releases("owner/full-releases", (0..150).map(published).collect());
    let answer = get("/api/v2/releases/owner/full-releases", &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(answer.json()["more"], true, "there are more than are shown");
    assert_eq!(
        github.asked("GET", &listed("owner/full-releases")),
        1,
        "one page was enough"
    );

    let mut all: Vec<Value> = (0..1000)
        .map(|n| release(&format!("v9.{n}.0"), &Value::Null, None))
        .collect();
    all.push(published(0));
    github.set_releases("owner/only-drafts", all);
    let answer = get("/api/v2/releases/owner/only-drafts", &[]);
    assert_eq!(answer.status, 500, "{}", answer.text());
    assert!(!answer.text().contains("draft"), "{}", answer.text());
    assert_eq!(
        github.asked("GET", &listed("owner/only-drafts")),
        10,
        "ten pages and no further"
    );
}
