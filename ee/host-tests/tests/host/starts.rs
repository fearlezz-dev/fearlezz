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

pub(crate) fn a_held_workflow_github_no_longer_answers_for_is_not_shown_for_long() {
    let repo = "owner/unheard";
    Job::push(repo, "main").open(&["tests"]);
    let writer = sees("writer-code", repo);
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
    let failing = world().github.fail(
        &format!("/repos/{repo}/actions/runs"),
        github::Failure::Down,
    );
    sql("due = 0");
    Sweep::hold().run();
    assert_eq!(
        starts(&writer, repo),
        [821],
        "one failed read drops nothing"
    );
    sql("read = unixepoch() - 7300");
    assert_eq!(
        starts(&writer, repo),
        Vec::<u64>::new(),
        "nobody knows that it still waits"
    );
    drop(failing);
}
