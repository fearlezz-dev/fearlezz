//! Pull requests whose workflows GitHub holds until someone who may write starts them: the home
//! page leads there, quietly. The schedule reads them, never a page, and the host starts none.

use super::*;

/// The `pull_request` webhook of a pull request from someone's fork of `repo`.
fn fork_pull(action: &str, repo: &str, number: u64, head: &str) -> Value {
    json!({
        "action": action,
        "number": number,
        "pull_request": {
            "number": number,
            "title": format!("Pull request {number}"),
            "html_url": format!("https://github.com/{repo}/pull/{number}"),
            "head": {"sha": head, "ref": format!("fix-{number}"), "repo": {"full_name": "someone/fork"}},
            "base": {"ref": "main", "repo": {"full_name": repo}},
            "user": {"login": "someone"},
        },
        "repository": {"full_name": repo},
        "installation": {"id": 44},
    })
}

/// The `workflow_run` webhook of run `run` of that pull request's commit `head`.
fn fork_run(repo: &str, number: u64, run: u64, head: &str, status: &str, ended: &Value) -> Value {
    json!({
        "action": if status == "completed" && *ended != "action_required" { "completed" } else { "requested" },
        "workflow_run": {
            "id": run,
            "run_attempt": 1,
            "event": "pull_request",
            "path": ".github/workflows/test.yml",
            "head_sha": head,
            "head_branch": format!("fix-{number}"),
            "status": status,
            "conclusion": ended,
            "head_repository": {"full_name": "someone/fork"},
        },
        "repository": {"full_name": repo},
        "installation": {"id": 44},
    })
}

/// Opens pull request `number` from a fork, with run `run` held at its commit.
fn hold(repo: &str, number: u64, run: u64) -> String {
    let head = commit(&format!("f{number}"));
    webhook("pull_request", &fork_pull("opened", repo, number, &head));
    send_run(&fork_run(
        repo,
        number,
        run,
        &head,
        "completed",
        &json!("action_required"),
    ));
    head
}

/// The home of the person signed in with `cookie`.
fn home(cookie: &str) -> Value {
    let answer = get("/api/v2/home", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

/// The numbers of the pull requests of `repo` the home of `cookie` says wait to be started.
fn starts(cookie: &str, repo: &str) -> Vec<u64> {
    let home = home(cookie);
    let listed = home["starts"].as_array().unwrap().iter();
    listed
        .filter(|s| s["repository"] == repo)
        .filter_map(|s| s["pull"].as_u64())
        .collect()
}

/// Whether the home of `cookie` says that `repo` may hold workflows nobody read since.
fn unread(cookie: &str, repo: &str) -> bool {
    let home = home(cookie);
    let named = home["starts_unread"].as_array();
    named.is_some_and(|named| named.iter().any(|r| r == repo))
}

/// Runs the schedule until it read `repo`, which is due, and GitHub failed it: only a failed read
/// makes the next one half an hour on. Other repositories may be read first.
fn read_failed(repo: &str) {
    swept(|| {
        let rows = world().worker.query(&format!(
            "SELECT due - unixepoch() AS until FROM start_reads WHERE repo = '{repo}'"
        ));
        match rows.first().and_then(|row| row["until"].as_i64()) {
            Some(1..=1800) => Ok(()),
            until => Err(format!("no failed read yet: {until:?}")),
        }
    });
}

/// Whether the home of `cookie` says that pull request `pull` of `repo` waits, else what it says.
fn shows(cookie: &str, repo: &str, pull: u64) -> Result<(), String> {
    if starts(cookie, repo).contains(&pull) {
        return Ok(());
    }
    Err(format!("{:#}", home(cookie)))
}

/// Runs the schedule until `ready` holds: it reads a few repositories each time.
fn swept(ready: impl Fn() -> Result<(), String>) {
    eventually(|| {
        Sweep::hold().run();
        ready()
    });
}

/// Signs in with `code` and finds `repo`, whose page gives the host GitHub's word on them.
fn sees(code: &str, repo: &str) -> String {
    let cookie = sign_in(code, "/");
    let page = live(&format!("/{repo}"), &[("Cookie", &cookie)]);
    assert_eq!(page.status, 200, "{}", page.text());
    cookie
}

pub(crate) fn a_held_workflow_is_shown_to_who_may_start_it_until_it_moves() {
    let repo = "owner/starts";
    Job::push(repo, "main").open(&["tests"]);
    let (writer, reader) = (sees("writer-code", repo), sees("reader-code", repo));
    let head = hold(repo, 801, 8010);
    let github = &world().github;
    // A page reads what the schedule stored, and asks GitHub nothing for it.
    // Only the schedule lists the open pull requests; the work's room lists runs too.
    let listed = format!("/repos/{repo}/pulls");
    swept(|| shows(&writer, repo, 801));
    let sweep = Sweep::hold();
    let asked = github.asked("GET", &listed);
    let seen = home(&writer);
    assert_eq!(
        github.asked("GET", &listed),
        asked,
        "a page asked GitHub for them"
    );
    drop(sweep);
    let start = &seen["starts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["pull"] == 801)
        .unwrap();
    assert_eq!(
        start["url"],
        format!("https://github.com/{repo}/pull/801"),
        "{start:#}"
    );
    // It is no ask, and nobody who may not start it hears of it.
    let asks = seen["asks"].as_array().unwrap();
    assert!(
        asks.iter().all(|a| a["work"]["repository"] != repo),
        "{seen:#}"
    );
    assert_eq!(
        starts(&reader, repo),
        Vec::<u64>::new(),
        "a reader may start none"
    );
    assert!(!unread(&writer, repo), "it was read: {seen:#}");

    // Someone started it on GitHub: it goes with the webhook, before the schedule runs.
    send_run(&fork_run(
        repo,
        801,
        8010,
        &head,
        "in_progress",
        &Value::Null,
    ));
    assert!(
        !starts(&writer, repo).contains(&801),
        "it runs, and still shows"
    );

    // Another one, closed while it waits.
    let head = hold(repo, 802, 8020);
    swept(|| shows(&writer, repo, 802));
    webhook("pull_request", &fork_pull("closed", repo, 802, &head));
    assert!(
        !starts(&writer, repo).contains(&802),
        "it closed, and still shows"
    );

    // Another one, which gets a new commit while it waits.
    hold(repo, 803, 8030);
    swept(|| shows(&writer, repo, 803));
    let pushed = commit("f803b");
    webhook(
        "pull_request",
        &fork_pull("synchronize", repo, 803, &pushed),
    );
    assert!(
        !starts(&writer, repo).contains(&803),
        "it moved on, and still shows"
    );
    assert_eq!(
        github.asked("POST", &format!("/repos/{repo}/actions/runs/8010/approve")),
        0,
        "the host started one"
    );
    assert_eq!(
        github.asked("POST", &format!("/repos/{repo}/actions/runs/8020/approve")),
        0,
        "the host started one"
    );
}

pub(crate) fn only_a_workflow_that_waits_to_start_is_shown() {
    let repo = "owner/unstarted";
    Job::push(repo, "main").open(&["tests"]);
    let writer = sees("writer-code", repo);
    // One waits for an environment, one ended so though it had a job, one was replaced by a newer
    // run, one is of a commit pushed over since.
    let head = commit("f811");
    webhook("pull_request", &fork_pull("opened", repo, 811, &head));
    send_run(&fork_run(repo, 811, 8110, &head, "waiting", &Value::Null));
    let head = hold(repo, 812, 8120);
    webhook(
        "workflow_job",
        &json!({
            "action": "completed",
            "workflow_job": {
                "id": 81200, "run_id": 8120, "run_attempt": 1, "name": "test", "runner_name": "r",
                "status": "completed", "conclusion": "action_required", "head_sha": head, "head_branch": "fix-812",
            },
            "repository": {"full_name": repo},
        }),
    );
    let head = hold(repo, 813, 8130);
    send_run(&fork_run(repo, 813, 8131, &head, "queued", &Value::Null));
    hold(repo, 814, 8140);
    let pushed = commit("f814b");
    webhook(
        "pull_request",
        &fork_pull("synchronize", repo, 814, &pushed),
    );
    // The one that does wait says the schedule read them all.
    hold(repo, 815, 8150);
    swept(|| match starts(&writer, repo).as_slice() {
        [815] => Ok(()),
        other => Err(format!("{other:?}")),
    });
}

/// What was read too long ago is not shown, and that it may still wait is said instead, to who may
/// start it, until GitHub answers again.
pub(crate) fn a_held_workflow_github_no_longer_answers_for_is_said_to_be_unknown() {
    let repo = "owner/unheard";
    Job::push(repo, "main").open(&["tests"]);
    let (writer, reader) = (sees("writer-code", repo), sees("reader-code", repo));
    hold(repo, 821, 8210);
    swept(|| match starts(&writer, repo).as_slice() {
        [821] => Ok(()),
        other => Err(format!("{other:?}")),
    });
    let sql = |set: &str| {
        world().worker.sql(&format!(
            "UPDATE start_reads SET {set} WHERE repo = '{repo}'"
        ));
    };
    let github = &world().github;
    let failing = github.fail(
        &format!("/repos/{repo}/actions/runs"),
        github::Failure::Down,
    );
    sql("due = 0");
    read_failed(repo);
    assert_eq!(
        starts(&writer, repo),
        [821],
        "one failed read drops nothing"
    );
    assert!(!unread(&writer, repo), "what was read is still trusted");

    sql("read = unixepoch() - 7300");
    let sweep = Sweep::hold();
    let listed = format!("/repos/{repo}/pulls");
    let asked = github.asked("GET", &listed);
    let seen = home(&writer);
    assert_eq!(
        starts(&writer, repo),
        Vec::<u64>::new(),
        "nobody knows that it still waits"
    );
    assert!(unread(&writer, repo), "that it may is not said: {seen:#}");
    let named = seen["starts_unread"].to_string();
    assert!(!named.contains("821"), "what was read shows: {named}");
    let asks = seen["asks"].as_array().unwrap();
    assert!(
        asks.iter().all(|a| a["work"]["repository"] != repo),
        "it became an ask: {seen:#}"
    );
    assert!(!unread(&reader, repo), "a reader may start none");
    let stranger = sign_in("stranger-code", "/");
    assert!(!unread(&stranger, repo), "a stranger hears of it");
    assert_eq!(
        github.asked("GET", &listed),
        asked,
        "a page asked GitHub for them"
    );
    // Where the app is gone nobody reads it again, so nothing says so for good. Another test's
    // installation webhook may list it again meanwhile.
    eventually(|| {
        world()
            .worker
            .sql(&format!("DELETE FROM repositories WHERE repo = '{repo}'"));
        if unread(&writer, repo) {
            return Err("it is said to be unknown without the app".to_owned());
        }
        Ok(())
    });
    world().worker.sql(&format!(
        "INSERT OR IGNORE INTO repositories (repo, installation, default_branch, seen) \
         VALUES ('{repo}', 44, 'main', unixepoch())"
    ));
    assert!(unread(&writer, repo), "the app is back, and no read is");
    drop(sweep);

    // Asked again and failed again, it is known no better.
    sql("due = 0");
    read_failed(repo);
    assert!(unread(&writer, repo), "a failed read settled it");
    drop(failing);
    sql("due = 0");
    swept(|| shows(&writer, repo, 821));
    assert!(!unread(&writer, repo), "GitHub answered again");
}

/// A webhook said GitHub holds a run, and no read since could say which: that is known to be
/// missing, unlike a repository the schedule reads for the first time, or fails to.
pub(crate) fn a_held_workflow_only_a_webhook_told_of_is_said_to_be_unknown() {
    let repo = "owner/untold";
    let failing = world().github.fail(
        &format!("/repos/{repo}/actions/runs"),
        github::Failure::Down,
    );
    Job::push(repo, "main").open(&["tests"]);
    let (writer, reader) = (sees("writer-code", repo), sees("reader-code", repo));
    assert!(
        !unread(&writer, repo),
        "nobody read it yet, and all is well"
    );
    // Its first routine read, made due at once: others were never read either.
    world().worker.sql(&format!(
        "INSERT INTO start_reads (repo, due) VALUES ('{repo}', 0) \
         ON CONFLICT (repo) DO UPDATE SET due = 0"
    ));
    read_failed(repo);
    assert!(!unread(&writer, repo), "nothing says that it holds any");

    // One that runs counts as a webhook, and holds nothing.
    let hinted = || {
        let rows = world().worker.query(&format!(
            "SELECT hinted FROM start_reads WHERE repo = '{repo}'"
        ));
        rows[0]["hinted"].as_f64().unwrap()
    };
    let before = hinted();
    let head = commit("f824");
    send_run(&fork_run(
        repo,
        824,
        8240,
        &head,
        "in_progress",
        &Value::Null,
    ));
    assert!(hinted() > before, "that webhook was not counted");
    world().worker.sql(&format!(
        "UPDATE start_reads SET due = 0 WHERE repo = '{repo}'"
    ));
    read_failed(repo);
    assert!(!unread(&writer, repo), "a run that runs is not held");

    hold(repo, 825, 8250);
    assert!(unread(&writer, repo), "a webhook said it holds one");
    assert!(!unread(&reader, repo), "a reader may start none");
    read_failed(repo);
    assert!(unread(&writer, repo), "a failed read settled it");
    assert_eq!(
        starts(&writer, repo),
        Vec::<u64>::new(),
        "which one is not known"
    );

    drop(failing);
    world().worker.sql(&format!(
        "UPDATE start_reads SET due = 0 WHERE repo = '{repo}'"
    ));
    swept(|| shows(&writer, repo, 825));
    assert!(!unread(&writer, repo), "GitHub answered");
}

/// A workflow of a commit runs, which says nothing of another one held at it: the pull request goes
/// from the page at once, quietly, and only when the read after it fails is that said to be unknown.
pub(crate) fn a_started_workflow_does_not_settle_the_others_of_its_commit() {
    let repo = "owner/siblings";
    Job::push(repo, "main").open(&["tests"]);
    let (writer, reader) = (sees("writer-code", repo), sees("reader-code", repo));
    let sql = |set: &str| {
        world().worker.sql(&format!(
            "UPDATE start_reads SET {set} WHERE repo = '{repo}'"
        ));
    };
    let fail = || {
        world().github.fail(
            &format!("/repos/{repo}/actions/runs"),
            github::Failure::Down,
        )
    };
    let runs = |number: u64, run: u64, head: &str| {
        send_run(&fork_run(
            repo,
            number,
            run,
            head,
            "in_progress",
            &Value::Null,
        ));
    };
    let head = hold(repo, 881, 8810);
    let mut other = fork_run(
        repo,
        881,
        8811,
        &head,
        "completed",
        &json!("action_required"),
    );
    other["workflow_run"]["path"] = json!(".github/workflows/lints.yml");
    send_run(&other);
    swept(|| shows(&writer, repo, 881));
    assert!(!unread(&writer, repo), "both were read");

    let failing = fail();
    let sweep = Sweep::hold();
    runs(881, 8810, &head);
    assert_eq!(starts(&writer, repo), Vec::<u64>::new(), "one of it runs");
    assert!(!unread(&writer, repo), "it was started, and is read soon");
    drop(sweep);
    read_failed(repo);
    assert!(unread(&writer, repo), "the other one may still be held");
    assert!(!unread(&reader, repo), "a reader may start none");
    assert_eq!(
        starts(&writer, repo),
        Vec::<u64>::new(),
        "which one is not known"
    );
    drop(failing);
    sql("due = 0");
    swept(|| shows(&writer, repo, 881));
    assert!(!unread(&writer, repo), "GitHub answered");

    // What was read of it is too old already when one of it runs: it stays unknown.
    let sweep = Sweep::hold();
    sql("read = unixepoch() - 7300");
    assert!(unread(&writer, repo), "it was read too long ago");
    runs(881, 8811, &head);
    assert!(unread(&writer, repo), "no read was kept since");
    drop(sweep);

    // The read after a start answers, and nothing is held any more: never a word of it.
    let nothing = || {
        let rows = world().worker.query(&format!(
            "SELECT due - unixepoch() AS until FROM start_reads WHERE repo = '{repo}'"
        ));
        match rows[0]["until"].as_i64() {
            Some(80_000..) => Ok(()),
            until => Err(format!("not read as holding none: {until:?}")),
        }
    };
    swept(nothing);
    assert!(!unread(&writer, repo), "nothing is held");
    let head = hold(repo, 882, 8820);
    swept(|| shows(&writer, repo, 882));
    let sweep = Sweep::hold();
    runs(882, 8820, &head);
    assert!(!unread(&writer, repo), "it was started");
    drop(sweep);
    swept(nothing);
    assert!(!unread(&writer, repo), "nothing is held");

    // One that closes takes all that is held at it along, so a failed read leaves nothing open.
    let head = hold(repo, 883, 8830);
    swept(|| shows(&writer, repo, 883));
    let failing = fail();
    webhook("pull_request", &fork_pull("closed", repo, 883, &head));
    read_failed(repo);
    assert!(!unread(&writer, repo), "it closed");
    drop(failing);
}

/// Where the app has no token, GitHub was not asked what it holds, so that settles nothing.
pub(crate) fn a_read_without_the_app_does_not_say_that_nothing_is_held() {
    let worker = &world().worker;
    let rows = eventually(|| {
        let sweep = Sweep::hold();
        make_ten();
        // Named by a webhook and never tried, so they are among the first five: one said to hold
        // a run, and one of which a run that was held was started.
        worker.sql(
            "INSERT INTO start_reads (repo, due, hinted, held, recheck) \
             VALUES ('aaa/made-1', 0, 1, 1, 0), ('aaa/made-2', 0, 1, 0, 1)",
        );
        sweep.run();
        let rows = worker.query(
            "SELECT due > unixepoch() + 80000 AS later, read, held FROM start_reads \
             WHERE repo IN ('aaa/made-1', 'aaa/made-2') AND due > 0",
        );
        drop_ten();
        match rows.len() {
            2 => Ok(rows),
            read => Err(format!("{read} of the two were read yet")),
        }
    });
    for row in rows {
        assert_eq!(row["later"].as_f64(), Some(1.0), "a day on: {row}");
        assert!(row["read"].is_null(), "it counts as read: {row}");
        assert_eq!(row["held"].as_f64(), Some(1.0), "it settled it: {row}");
    }
}

/// More repositories nobody read yet than the schedule reads at once must not keep it from what
/// it already shows: that would go from the page while GitHub still holds it. One a webhook named
/// comes before both.
pub(crate) fn a_held_workflow_is_read_again_before_repositories_never_read() {
    let repo = "owner/backlog";
    Job::push(repo, "main").open(&["tests"]);
    let writer = sees("writer-code", repo);
    hold(repo, 831, 8310);
    swept(|| shows(&writer, repo, 831));

    // Its hour is over, and what was read of it is too old to show until it is read again. No
    // webhook named it lately.
    let (shown, read) = read_beside(
        &writer,
        repo,
        &[],
        "due = unixepoch() - 60, read = unixepoch() - 7300, hinted = 0",
    );
    assert_eq!(
        shown,
        [831],
        "it waited behind repositories never read, of which {read} were"
    );
    // One run still reads five at most, and what is left of them goes to the others.
    assert!(
        (1..=4).contains(&read),
        "{read} of the repositories never read were read beside it"
    );

    // Now nothing is stored of it and a webhook named it, while the others are due with some shown.
    let (shown, read) = read_beside(
        &writer,
        repo,
        &[
            &format!("DELETE FROM starts WHERE repo = '{repo}'"),
            "INSERT INTO start_reads (repo, due, read) \
             SELECT repo, unixepoch() - 60, 1 FROM repositories WHERE repo LIKE 'aaa/made-%'",
            "INSERT INTO starts (repo, pull, repository, head, title, url, since) \
             SELECT repo, 1, repo, 'made', 'Made up', 'https://github.com', 1 \
             FROM repositories WHERE repo LIKE 'aaa/made-%'",
        ],
        "due = 0, read = NULL",
    );
    assert_eq!(
        shown,
        [831],
        "one a webhook named waited behind those with some shown, of which {read} were read"
    );
}

/// How many rows `rows` (what follows `FROM`) has.
fn count(rows: &str) -> u64 {
    let counted = world()
        .worker
        .query(&format!("SELECT COUNT(*) AS n FROM {rows}"));
    counted[0]["n"].as_u64().unwrap()
}

/// Makes up ten repositories the host holds works of, `aaa/made-1` to `aaa/made-10`, which are on
/// no GitHub. Only while the schedule is held, and until `drop_ten`.
fn make_ten() {
    let worker = &world().worker;
    let ten = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10)";
    worker.sql(&format!(
        "INSERT INTO works (id, repo, repository, branch, active, gone) \
         {ten} SELECT 'made-' || i, 'aaa/made-' || i, 'aaa/made-' || i, 'main', 1, 1 FROM n"
    ));
    // Seen just now, so the schedule does not list the repositories again and drop them.
    worker.sql(&format!(
        "INSERT INTO repositories (repo, installation, default_branch, seen) \
         {ten} SELECT 'aaa/made-' || i, 44, 'main', unixepoch() FROM n"
    ));
}

/// Takes what `make_ten` made up away again.
fn drop_ten() {
    for table in ["starts", "start_reads", "works", "repositories"] {
        world()
            .worker
            .sql(&format!("DELETE FROM {table} WHERE repo LIKE 'aaa/made-%'"));
    }
}

/// More repositories than one run reads, named by a webhook again before each run, some shown
/// already and some GitHub fails each time, must not keep another one a webhook named out.
pub(crate) fn a_repository_a_webhook_named_gets_its_turn_however_often_others_are() {
    let repo = "owner/turns";
    Job::push(repo, "main").open(&["tests"]);
    let writer = sees("writer-code", repo);
    hold(repo, 841, 8410);
    let worker = &world().worker;
    let _failing: Vec<_> = (1..=5)
        .map(|i| {
            let asked = format!("/repos/aaa/made-{i}/installation");
            world().github.fail(&asked, github::Failure::Down)
        })
        .collect();
    let shown = eventually(|| {
        let sweep = Sweep::hold();
        make_ten();
        worker.sql(&format!("DELETE FROM starts WHERE repo = '{repo}'"));
        worker.sql(&format!("DELETE FROM start_reads WHERE repo = '{repo}'"));
        worker.sql(&format!(
            "INSERT INTO start_reads (repo, due, hinted) VALUES ('{repo}', 0, 1)"
        ));
        // Eleven take three runs; the others leave room for what other tests name.
        let shown = (0..8).any(|_| {
            worker.sql(
                "INSERT INTO start_reads (repo, due, hinted) \
                 SELECT repo, 0, 1 FROM repositories WHERE repo LIKE 'aaa/made-%' \
                 ON CONFLICT (repo) DO UPDATE SET due = 0, hinted = hinted + 1",
            );
            worker.sql(
                "INSERT OR IGNORE INTO starts (repo, pull, repository, head, title, url, since) \
                 SELECT repo, 1, repo, 'made', 'Made up', 'https://github.com', 1 \
                 FROM repositories WHERE repo LIKE 'aaa/made-%'",
            );
            sweep.run();
            starts(&writer, repo) == [841]
        });
        let kept = count("repositories WHERE repo LIKE 'aaa/made-%'");
        // A failed read is an attempt, never a read pages trust.
        let trusted = count("start_reads WHERE repo IN ('aaa/made-1', 'aaa/made-2') AND read > 0");
        drop_ten();
        // Another test's installation webhook lists them all again, which leaves no others.
        if kept < 10 {
            return Err(format!("only {kept} of the 10 repositories stayed"));
        }
        assert_eq!(trusted, 0, "a failed read counts as one pages trust");
        Ok(shown)
    });
    assert!(shown, "others a webhook named kept it out of eight runs");
}

/// What GitHub answered before a webhook said otherwise is not kept: the pull request would come
/// back on the page although its workflow runs.
pub(crate) fn a_webhook_during_a_read_wins_over_what_it_found() {
    let repo = "owner/overlap";
    Job::push(repo, "main").open(&["tests"]);
    let writer = sees("writer-code", repo);
    let github = &world().github;
    let sweep = Sweep::hold();
    // Read a minute ago, when it held nothing, so pages show what is stored of it.
    let worker = &world().worker;
    worker.sql(&format!("DELETE FROM start_reads WHERE repo = '{repo}'"));
    worker.sql(&format!(
        "INSERT INTO start_reads (repo, due, read) VALUES ('{repo}', 1, unixepoch() - 60)"
    ));
    let kept = || {
        let rows = worker.query(&format!(
            "SELECT due, read, tried FROM start_reads WHERE repo = '{repo}'"
        ));
        rows[0].clone()
    };
    let before = kept();
    let head = hold(repo, 851, 8510);
    // The last thing a read asks: by then it holds that the run waits.
    let jobs = format!("/repos/{repo}/actions/runs/8510/jobs");
    github.hold(&jobs);
    std::thread::scope(|scope| {
        // Repositories other tests named may be read first.
        let reading = scope.spawn(|| {
            eventually(|| {
                sweep.run();
                match github.asked("GET", &jobs) {
                    0 => Err("the schedule never read it".to_owned()),
                    _ => Ok(()),
                }
            });
        });
        eventually(|| match github.asked("GET", &jobs) {
            0 => Err("no read is under way".to_owned()),
            _ => Ok(()),
        });
        send_run(&fork_run(
            repo,
            851,
            8510,
            &head,
            "in_progress",
            &Value::Null,
        ));
        assert!(
            !reading.is_finished(),
            "the read ended before the webhook came"
        );
        github.finish(&jobs);
        reading.join().unwrap();
    });
    assert_eq!(
        starts(&writer, repo),
        Vec::<u64>::new(),
        "it runs, and an older answer brought it back"
    );
    let after = kept();
    assert_eq!(after["due"], 0.0, "it is read again: {after}");
    assert_eq!(
        after["read"], before["read"],
        "that read is not trusted: {after}"
    );
    assert!(after["tried"].is_number(), "it had its turn: {after}");
    assert!(
        unread(&writer, repo),
        "a read that webhook overtook settled what GitHub holds"
    );
    eventually(|| {
        sweep.run();
        if unread(&writer, repo) {
            return Err("it is not read again yet".to_owned());
        }
        Ok(())
    });
    assert_eq!(starts(&writer, repo), Vec::<u64>::new(), "it runs");
}

/// One read looks at ten pull requests and at three held runs of each, however many there are, and
/// where it left some out the page says that more may wait there.
pub(crate) fn one_read_looks_at_so_many_pull_requests_and_runs_only() {
    let repo = "owner/many";
    Job::push(repo, "main").open(&["tests"]);
    let writer = sees("writer-code", repo);
    let github = &world().github;
    // All there before the first read.
    let sweep = Sweep::hold();
    // Four workflows that each had a job, so none of them waits to be started.
    let head = commit("f860");
    webhook("pull_request", &fork_pull("opened", repo, 860, &head));
    let ran = [8601_u64, 8602, 8603, 8604];
    for (n, run) in ran.into_iter().enumerate() {
        let mut held = fork_run(
            repo,
            860,
            run,
            &head,
            "completed",
            &json!("action_required"),
        );
        held["workflow_run"]["path"] =
            json!(format!(".github/workflows/{}.yml", "x".repeat(n + 1)));
        send_run(&held);
        webhook(
            "workflow_job",
            &json!({
                "action": "completed",
                "workflow_job": {
                    "id": run * 10, "run_id": run, "run_attempt": 1, "name": "test", "runner_name": "r",
                    "status": "completed", "conclusion": "action_required", "head_sha": head, "head_branch": "fix-860",
                },
                "repository": {"full_name": repo},
            }),
        );
    }
    for number in 861..=870 {
        hold(repo, number, number * 10);
    }
    drop(sweep);
    // It and the nine after it are the ten.
    let ten: Vec<u64> = (861..=869).collect();
    swept(|| {
        let mut shown = starts(&writer, repo);
        shown.sort_unstable();
        if shown == ten {
            return Ok(());
        }
        Err(format!("{shown:?}"))
    });
    let looked = ran
        .iter()
        .filter(|run| github.asked("GET", &format!("/repos/{repo}/actions/runs/{run}/jobs")) > 0)
        .count();
    assert_eq!(looked, 3, "of its four held runs");
    assert!(unread(&writer, repo), "an eleventh one was not looked at");

    // Without the eleventh all ten are looked at, but one held run of the first still is not.
    webhook(
        "pull_request",
        &fork_pull("closed", repo, 870, &commit("f870")),
    );
    world().worker.sql(&format!(
        "UPDATE start_reads SET due = 0, held = 0 WHERE repo = '{repo}'"
    ));
    swept(|| {
        unread(&writer, repo)
            .then_some(())
            .ok_or_else(|| "a fourth held run was not looked at".to_owned())
    });
}

/// What the home of `cookie` shows of `repo`, whose `start_reads` row is `set`, after one run of
/// the schedule with ten more repositories due, and how many of those that run read. They are
/// made up and on no GitHub, so each costs one call, and are as `more` leaves them: never read
/// without it.
fn read_beside(cookie: &str, repo: &str, more: &[&str], set: &str) -> (Vec<u64>, u64) {
    let worker = &world().worker;
    eventually(|| {
        let sweep = Sweep::hold();
        // Those a webhook of another test named are rightly read before all others.
        let named = count("start_reads JOIN repositories USING (repo) WHERE due = 0");
        if named > 0 {
            sweep.run();
            return Err(format!("webhooks named {named} repositories"));
        }
        make_ten();
        for statement in more {
            worker.sql(statement);
        }
        worker.sql(&format!(
            "UPDATE start_reads SET {set} WHERE repo = '{repo}'"
        ));
        let before = starts(cookie, repo);
        sweep.run();
        let kept = count("repositories WHERE repo LIKE 'aaa/made-%'");
        let read = count("start_reads WHERE repo LIKE 'aaa/made-%' AND tried > 0");
        let shown = starts(cookie, repo);
        drop_ten();
        assert_eq!(before, Vec::<u64>::new(), "it showed before it was read");
        // Another test's installation webhook lists them all again, which leaves no others.
        if kept < 10 {
            return Err(format!("only {kept} of the 10 repositories stayed"));
        }
        Ok((shown, read))
    })
}
