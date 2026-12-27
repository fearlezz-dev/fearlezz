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

/// The home of the person signed in with `cookie` once `ready` holds for it: a load learns only
/// a few repositories, and other tests add newer ones meanwhile.
fn home_once(cookie: &str, ready: impl Fn(&Value) -> bool) -> Value {
    eventually(|| {
        let home = home(cookie);
        ready(&home)
            .then_some(home.clone())
            .ok_or(format!("{home:#}"))
    })
}

/// Whether `home` lists `repository`.
fn lists(home: &Value, repository: &str) -> bool {
    home["repositories"]
        .as_array()
        .is_some_and(|r| r.iter().any(|w| w["repository"] == repository))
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

pub(crate) fn the_list_of_works_and_repositories_is_a_page() {
    let cookie = sign_in("reader-code", "/");
    let page = navigate("/repositories", &[("Cookie", &cookie)]);
    assert_eq!(page.status, 200, "{}", page.text());
    assert!(
        page.text().contains(r#""kind":"home""#),
        "the list is in the page, as the home page has it"
    );
}

/// The pages and calls of agent session tracking are gone, whoever asks.
pub(crate) fn nothing_of_agent_session_tracking_is_served() {
    let cookie = sign_in("reader-code", "/");
    for path in [
        "/board",
        "/recent",
        "/-/efforts/12",
        "/live/board",
        "/api/track/v1/board",
        "/api/track/v1/inbox",
    ] {
        let answer = navigate(path, &[("Cookie", &cookie)]);
        assert_eq!(answer.status, 404, "{path}: {}", answer.text());
    }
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
    // A branch no pull request was opened for (a spike): its weakening has no merge to hold,
    // so it waits for no one.
    let spike = Job::push("owner/listing", "home/spike");
    let run = spike.open(&["tests"]);
    let answer = spike.close_with(&run.id, &[entry("tests", "passed")], &[], &[], &weakened());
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
    let mine = home_once(&writer, |home| {
        paths(home, "mine").contains(&"/owner/listing/pull/404")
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

    let admins = home_once(&admin, |home| {
        paths(home, "waits").contains(&"/owner/listing/pull/404")
    });
    assert!(
        !paths(&admins, "mine").contains(&"/owner/listing/pull/404"),
        "{admins:#}"
    );
    assert!(
        !paths(&admins, "waits").contains(&"/owner/listing/work/home/spike"),
        "only an open pull request waits for anyone: {admins:#}"
    );
    // Once the reader's home lists the repository, what waits there is known.
    let readers = home_once(&reader, |home| lists(home, "owner/listing"));
    assert!(
        !paths(&readers, "waits").contains(&"/owner/listing/pull/404"),
        "a reader says nothing, so nothing waits for them: {readers:#}"
    );

    // Someone GitHub shows nothing of the repository never sees it here, also once the host
    // has asked GitHub about it for them.
    let stranger = sign_in("stranger-code", "/");
    home_once(&stranger, |_| {
        world().github.asked_as("stranger", "/repos/owner/listing") > 0
    });
    // GitHub counts an ask as it arrives, before the host keeps the answer, so read once more.
    let strangers = home(&stranger);
    assert!(!lists(&strangers, "owner/listing"), "{strangers:#}");
}

/// What pull request `pull` of `owner/review` asks of the person whose `home` this is.
fn asked(home: &Value, pull: u64) -> Vec<&str> {
    let path = format!("/owner/review/pull/{pull}");
    home["asks"]
        .as_array()
        .unwrap_or_else(|| panic!("no asks: {home:#}"))
        .iter()
        .filter(|a| a["path"] == path.as_str())
        .filter_map(|a| a["kind"].as_str())
        .collect()
}

pub(crate) fn the_overview_asks_each_person_only_what_they_may_do() {
    // Pictures to look at, a weaker proof, one ready to merge, one that no longer merges and one
    // whose tests failed, which waits for a push and so for nobody here.
    let (_, run) = review_with_pictures(770, "home/look", &json!({}));
    let job = Job::pull("owner/review", 771, "home/accept").at(&commit("a771"), 771);
    let weaker = job.open(&["tests"]);
    let answer = job.close_with(
        &weaker.id,
        &[entry("tests", "passed")],
        &[],
        &[],
        &weakened(),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    merge::passed(772, "home/merge");
    world()
        .github
        .mergeable("owner/review", 773, &commit("a773"), Some(false));
    merge::passed(773, "home/conflict");
    let job = Job::pull("owner/review", 774, "home/failed").at(&commit("a774"), 774);
    let failed = job.open(&["tests"]);
    let answer = job.done(&failed.id, &[entry("tests", "failed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    for pull in [770, 771, 774] {
        observed_pull(pull);
    }

    let writer = sign_in("writer-code", "/");
    let admin = sign_in("admin-code", "/");
    let reader = sign_in("reader-code", "/");
    for cookie in [&writer, &admin, &reader] {
        let page = live("/owner/review", &[("Cookie", cookie)]);
        assert_eq!(page.status, 200, "{}", page.text());
    }
    let writers = home_once(&writer, |home| {
        asked(home, 770) == ["look"]
            && asked(home, 772) == ["merge"]
            && asked(home, 773) == ["conflict"]
    });
    assert_eq!(
        asked(&writers, 771),
        Vec::<&str>::new(),
        "only an admin accepts a weaker proof: {writers:#}"
    );
    assert_eq!(
        asked(&writers, 774),
        Vec::<&str>::new(),
        "a failed proof waits for a push: {writers:#}"
    );
    let since: Vec<f64> = writers["asks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["since"].as_f64())
        .collect();
    assert!(since.is_sorted(), "the longest waiting first: {writers:#}");
    home_once(&admin, |home| {
        asked(home, 771) == ["accept"] && asked(home, 770) == ["look"]
    });
    let readers = home_once(&reader, |home| lists(home, "owner/review"));
    for pull in 770..=774 {
        assert_eq!(
            asked(&readers, pull),
            Vec::<&str>::new(),
            "a reader may do none of it: {readers:#}"
        );
    }

    // Once every picture looks right, the look is no ask any more and the merge is.
    for picture in review_of(770)["pictures"].as_array().unwrap() {
        let body = json!({"check": picture["check"], "picture": picture["name"]});
        let given = say(&run, "verdicts", Some(&writer), &[], &body);
        assert_eq!(given.status, 201, "{}", given.text());
    }
    home_once(&writer, |home| asked(home, 770) == ["merge"]);

    // What a passed head asked goes with the head: the new one is CI's to prove first.
    let newer = commit("b770");
    webhook(
        "pull_request",
        &pull_request("synchronize", 770, "home/look", &newer),
    );
    home_once(&writer, |home| asked(home, 770).is_empty());
    // Closed, a pull request asks nothing any more.
    webhook(
        "pull_request",
        &pull_request("closed", 773, "home/conflict", &commit("a773")),
    );
    home_once(&writer, |home| {
        asked(home, 773).is_empty() && asked(home, 772) == ["merge"]
    });

    // How long an ask waits counts from when it started to, not from the last activity.
    world().worker.sql(
        "UPDATE asks SET since = 1000 WHERE kind = 'merge' AND work = \
         (SELECT id FROM works WHERE repo = 'owner/review' AND pull = 772)",
    );
    let writers = home(&writer);
    let first = &writers["asks"][0];
    assert_eq!(
        (
            first["work"]["pull"]["number"].as_u64(),
            first["since"].as_f64()
        ),
        (Some(772), Some(1000.0)),
        "the one waiting longest is first: {writers:#}"
    );
}

pub(crate) fn what_github_does_not_say_is_never_nothing_waiting() {
    Job::push("owner/doubted", "main").open(&["tests"]);
    let github = &world().github;
    github.take_login("doubter-code", "doubter");
    let doubter = sign_in("doubter-code", "/");
    let page = live("/owner/doubted", &[("Cookie", &doubter)]);
    assert_eq!(page.status, 200, "{}", page.text());
    let known = home_once(&doubter, |home| lists(home, "owner/doubted"));
    assert_eq!(known["unsure"], 0, "GitHub said all of it: {known:#}");
    // The word it gave is old, and it fails as it is asked again.
    let forget = || {
        world().worker.sql(
            "DELETE FROM cache WHERE key IN ('reads:doubter:owner/doubted', 'public:owner/doubted')",
        );
        world()
            .worker
            .sql("UPDATE readable SET checked = checked - 1000 WHERE login = 'doubter'");
    };
    forget();
    let failing = github.fail("/repos/owner/doubted", github::Failure::Down);
    let doubted = home(&doubter);
    assert!(!lists(&doubted, "owner/doubted"), "{doubted:#}");
    assert_eq!(
        doubted["unsure"], 1,
        "it says what it does not know: {doubted:#}"
    );
    drop(failing);
    let again = home_once(&doubter, |home| lists(home, "owner/doubted"));
    assert_eq!(again["unsure"], 0, "{again:#}");

    // They read it, but what waits there needs a role GitHub does not say.
    let job = Job::pull("owner/doubted", 780, "home/doubted").at(&commit("a780"), 780);
    let run = job.open(&["tests"]);
    let answer = job.close_with(&run.id, &[entry("tests", "passed")], &[], &[], &weakened());
    assert_eq!(answer.status, 200, "{}", answer.text());
    let role = "/repos/owner/doubted/collaborators/doubter/permission";
    let failing = github.fail(role, github::Failure::Down);
    // The repository itself is read, so only the role can be what is not known.
    home_once(&doubter, |home| {
        lists(home, "owner/doubted") && home["unsure"] == 1
    });
    drop(failing);
    home_once(&doubter, |home| home["unsure"] == 0);
}

pub(crate) fn someone_new_is_told_while_their_repositories_are_still_found() {
    Job::push("owner/doubted", "main").open(&["tests"]);
    let github = &world().github;
    github.take_login("newcomer-code", "newcomer");
    let newcomer = sign_in("newcomer-code", "/");
    let failing = github.fail("@newcomer", github::Failure::Down);
    let first = home(&newcomer);
    assert_eq!(first["asks"], json!([]), "{first:#}");
    assert_eq!(
        first["unsure"], 0,
        "never how many repositories there are of others: {first:#}"
    );
    assert_eq!(
        first["finding"], true,
        "nothing known yet is not nothing waiting: {first:#}"
    );
    drop(failing);
    // GitHub answers, but there are more than one load asks about.
    for repo in [
        "owner/found-1",
        "owner/found-2",
        "owner/found-3",
        "owner/found-4",
        "owner/found-5",
        "owner/found-6",
        "owner/found-7",
    ] {
        Job::push(repo, "main").open(&["tests"]);
    }
    let more = home(&newcomer);
    assert_eq!(more["finding"], true, "some are left to ask: {more:#}");

    // Every repository but one gets its word at once, and they read one of them: how many loads
    // asking takes depends on how many the tests beside this one make.
    let all_but_one = || {
        world().worker.sql(
            "INSERT OR REPLACE INTO readable (login, repo, reads, checked) \
             SELECT DISTINCT 'newcomer', LOWER(repo), LOWER(repo) = 'owner/found-1', unixepoch() \
             FROM works WHERE LOWER(repo) != 'owner/doubted'",
        );
    };
    world()
        .worker
        .sql("DELETE FROM readable WHERE login = 'newcomer' AND repo = 'owner/doubted'");
    world().worker.sql(
        "DELETE FROM cache WHERE key IN ('reads:newcomer:owner/doubted', 'public:owner/doubted')",
    );
    all_but_one();
    let failing = github.fail("/repos/owner/doubted", github::Failure::Down);
    let unanswered = home(&newcomer);
    assert!(lists(&unanswered, "owner/found-1"), "{unanswered:#}");
    assert_eq!(
        unanswered["finding"], true,
        "one GitHub did not answer about may hold what waits: {unanswered:#}"
    );
    drop(failing);

    // One GitHub refuses them for good is not theirs, so nothing is left to find.
    let _refusing = github.fail("/repos/owner/doubted", github::Failure::Refused);
    let known = home_once(&newcomer, |home| {
        all_but_one();
        home["finding"] == false
    });
    assert!(!lists(&known, "owner/doubted"), "{known:#}");
    assert_eq!(known["unsure"], 0, "{known:#}");
}

pub(crate) fn the_health_of_a_repository_counts_its_ci_runs() {
    let first = Job::push("owner/health", "main").at(&commit("e001"), 501);
    let run = first.open(&["tests", "fmt"]);
    let mut flaky = entry("tests", "passed");
    flaky["seconds"] = json!(40.0);
    flaky["key"] = json!("the same inputs");
    flaky["cases"] = json!([{"name": "a::b", "failed": false, "flaky": true}]);
    let answer = first.done(&run.id, &[flaky, entry("fmt", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let second = Job::push("owner/health", "main").at(&commit("e002"), 502);
    let run = second.open(&["tests"]);
    let mut failed = entry("tests", "failed");
    failed["seconds"] = json!(90.0);
    failed["key"] = json!("the same inputs");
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
    assert_eq!(health["flips"][0]["check"], "tests", "{health:#}");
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

    // Each run is a job of its own attempt, timed in one lane named after its job.
    assert_eq!(health["time"]["attempts"], 2, "{health:#}");
    assert_eq!(
        health["time"]["lanes"].as_array().map(Vec::len),
        Some(1),
        "{health:#}"
    );
    assert_eq!(health["time"]["lanes"][0]["name"], "proof", "{health:#}");

    // A proof split over two legs and a gate: one lane per leg, the gate last, and a check is
    // in its lane once the host heard it start.
    let linux = Job::push("owner/health", "feat/split")
        .at(&commit("e004"), 504)
        .leg("linux", &["linux", "macos"]);
    let run = linux.open(&["tests"]);
    let answer = linux.started(&run.id, "tests");
    assert_eq!(answer.status, 200, "{}", answer.text());
    let answer = linux.done(&run.id, &[entry("tests", "passed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let macos = linux.on("runner-mac").leg("macos", &["linux", "macos"]);
    let run = macos.open(&["ios"]);
    let answer = macos.done(&run.id, &[entry("ios", "failed")], &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let gate = linux.gate(&["linux", "macos"]);
    let run = gate.open(&[]);
    let answer = gate.done(
        &run.id,
        &[entry("tests", "passed"), entry("ios", "failed")],
        &[],
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let health = get("/api/v2/health/owner/health", &[("Cookie", &reader)]).json();
    assert_eq!(
        health["runs"], 4,
        "the gate is no run of its own: {health:#}"
    );
    assert_eq!(health["time"]["attempts"], 3, "{health:#}");
    let lanes: Vec<&str> = health["time"]["lanes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l["name"].as_str())
        .collect();
    assert_eq!(lanes.last(), Some(&"gate"), "{health:#}");
    assert!(
        lanes.contains(&"linux") && lanes.contains(&"macos"),
        "{health:#}"
    );
    let linux = health["time"]["lanes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| l["name"] == "linux")
        .expect("the linux lane");
    assert_eq!(linux["checks"][0]["check"], "tests", "{health:#}");
    let macos = health["time"]["lanes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| l["name"] == "macos")
        .expect("the macos lane");
    assert_eq!(
        macos["checks"],
        json!([]),
        "a check never heard to start has no place in its lane: {health:#}"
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

/// A home page load asks GitHub nothing while the person's word on what they read is fresh:
/// each repository's default branch is what the schedule stored, never a question per load, so
/// the page does not wait for GitHub one repository after another.
pub(crate) fn a_home_page_load_asks_github_nothing_while_its_word_is_fresh() {
    Job::push("owner/quick", "main")
        .at(&commit("q001"), 9701)
        .open(&["tests"]);
    let quick = sign_in("quick-code", "/");
    // Being on the repository's page gives the host GitHub's word that they read it.
    let page = live("/owner/quick", &[("Cookie", &quick)]);
    assert_eq!(page.status, 200, "{}", page.text());
    home_once(&quick, |home| lists(home, "owner/quick"));
    // The host keeps asking GitHub about the work in the background: opening the run made it due
    // at once, and it is due again a minute on. Once observed, it is not due for a day, so the
    // count below is only what the loads asked.
    observed_work("owner/quick", "main");
    world()
        .worker
        .sql("UPDATE works SET due = unixepoch() + 86400 WHERE repo = 'owner/quick'");
    // Whatever the host kept of GitHub's word on the default branch is gone, as five minutes
    // after it asked.
    world()
        .worker
        .sql("DELETE FROM cache WHERE key LIKE 'showcase:%'");

    let github = &world().github;
    // Nor does the schedule, which reads what waits to be started there, run meanwhile.
    let sweep = Sweep::hold();
    let before = github.asked_about("owner/quick", Some("quick"));
    let loaded = home(&quick);
    let listing = live("/owner/quick", &[("Cookie", &quick)]);
    assert_eq!(listing.status, 200, "{}", listing.text());
    assert_eq!(
        github.asked_about("owner/quick", Some("quick"))[before.len()..].to_vec(),
        Vec::<String>::new(),
        "a load asks GitHub nothing about a repository whose word is fresh"
    );
    drop(sweep);
    let quick = loaded["repositories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["repository"] == "owner/quick")
        .unwrap_or_else(|| panic!("owner/quick is not listed: {loaded:#}"));
    assert_eq!(quick["main"]["work"]["branch"], "main", "{quick:#}");
    assert_eq!(
        listing.json()["main"],
        "main",
        "the repository page names the stored default branch"
    );
}

/// The default branch a page shows apart is what the app's installations say: once the app is
/// removed from a repository or its installation is suspended, the next schedule forgets it,
/// and the others stay.
pub(crate) fn the_default_branch_follows_the_apps_installations() {
    for (repo, run) in [
        ("owner/leaving", 9702),
        ("owner/paused", 9703),
        ("owner/staying", 9704),
    ] {
        Job::push(repo, "main")
            .at(&commit(&format!("v{run}")), run)
            .open(&["tests"]);
    }
    let listing = live("/owner/leaving", &[]);
    assert_eq!(listing.status, 200, "{}", listing.text());
    assert_eq!(
        listing.json()["main"],
        "main",
        "the default branch while the app is installed"
    );

    world().github.uninstall("owner/leaving");
    world().github.suspend("owner/paused");
    let sweep = Sweep::hold();
    // Ten minutes pass, so the schedule lists the installations again.
    world()
        .worker
        .sql("UPDATE repositories SET seen = seen - 600");
    let answer = sweep.run();
    assert_eq!(answer.status, 200, "{}", answer.text());
    let listing = live("/owner/leaving", &[]);
    assert_eq!(listing.status, 200, "{}", listing.text());
    let listing = listing.json();
    assert!(listing.get("main").is_none(), "{listing:#}");
    let paused = live("/owner/paused", &[]).json();
    assert!(paused.get("main").is_none(), "{paused:#}");
    let kept = live("/owner/staying", &[]);
    assert_eq!(kept.status, 200, "{}", kept.text());
    let kept = kept.json();
    assert_eq!(kept["main"], "main", "other installations stay: {kept:#}");
}

/// GitHub's installation webhooks are hints for the stored repositories too: once the app is
/// removed from a repository, its webhook makes the host list the installations again at once,
/// without waiting for the schedule.
pub(crate) fn an_installation_webhook_lists_the_installations_at_once() {
    Job::push("owner/removed", "main")
        .at(&commit("v9705"), 9705)
        .open(&["tests"]);
    let listing = live("/owner/removed", &[]);
    assert_eq!(listing.status, 200, "{}", listing.text());
    assert_eq!(listing.json()["main"], "main", "while the app is installed");

    world().github.uninstall("owner/removed");
    let answer = webhook(
        "installation_repositories",
        &json!({
            "action": "removed",
            "installation": {"id": 20, "account": {"login": "owner"}},
            "repositories_added": [],
            "repositories_removed": [{"full_name": "owner/removed"}],
        }),
    );
    assert_eq!(answer.status, 202, "{}", answer.text());
    let listing = live("/owner/removed", &[]).json();
    assert!(
        listing.get("main").is_none(),
        "the removal shows without the schedule: {listing:#}"
    );
}

/// Every query a listing or the home page reads is bounded and served by an index: no plan
/// scans a whole table, and each reads at most a limit or the rows its keys name.
pub(crate) fn listing_queries_are_bounded_and_indexed() {
    let answer = get("/__test/plans", &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let plans = answer.json();
    let plans = plans.as_array().unwrap();
    assert_ne!(plans.len(), 0, "the host names the queries it reads");
    for plan in plans {
        let query = plan["query"].as_str().unwrap();
        let steps: Vec<&str> = plan["plan"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        for step in &steps {
            let whole = step.starts_with("SCAN ")
                && !step.contains("INDEX")
                && !step.contains("VIRTUAL TABLE")
                && !step.contains("SUBQUERY")
                && !step.starts_with("SCAN (subquery");
            assert!(!whole, "{query}\nscans a whole table: {steps:#?}");
        }
        let keyed = query.contains("json_each") || query.contains("w.id = ?1");
        assert!(
            query.contains("LIMIT ?") || keyed,
            "{query}\nhas no limit: {steps:#?}"
        );
    }
}

/// The home page holds what it shows inline: the person's home, or that nobody is signed in.
pub(crate) fn the_home_page_draws_with_its_data_inline() {
    let anyone = get("/", &[]);
    assert_eq!(anyone.status, 200, "{}", anyone.text());
    assert!(
        anyone.text().contains(
            r#"<script type="application/json" id="data">{"kind":"signed-out"}</script>"#
        ),
        "{}",
        anyone.text()
    );
    let reader = sign_in("reader-code", "/");
    let page = get("/", &[("Cookie", &reader)]);
    assert_eq!(page.status, 200, "{}", page.text());
    let text = page.text();
    let (_, data) = text
        .split_once(r#"<script type="application/json" id="data">"#)
        .unwrap_or_else(|| panic!("no data in the page: {text}"));
    let (data, _) = data.split_once("</script>").unwrap();
    let data: Value = serde_json::from_str(data).unwrap();
    assert_eq!(data["kind"], "home", "{data:#}");
    assert_eq!(data["home"]["login"], "reader", "{data:#}");
}
