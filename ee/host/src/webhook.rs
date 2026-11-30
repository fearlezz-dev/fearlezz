//! GitHub's webhooks to the app, at `POST /api/github/webhook`, each signed with the webhook
//! secret (`X-Hub-Signature-256`); an unsigned or badly signed one is refused before anything
//! in it is read.
//!
//! - `pull_request` (opened, synchronize, reopened), in a repository a CI proof reached before:
//!   the pull request's head becomes its work's head, so its check run says it waits for CI;
//!   closed: the app no longer comments on it and only finishes the head's check run
//!   (`review::publish`). Its work's pages hear that it closed or opened again. A pull request
//!   from a fork is passed over: its CI gets no OIDC token, so no hosted run comes. Each opening
//!   starts over whether it merges, which the schedule asks GitHub once its head had no CI for
//!   ten minutes (`review::ask_conflicts`).
//! - `delete` of a branch: its work is closed as a closed pull request's is, since a work
//!   without one (a spike) has nothing else to close it; a run of the branch opens it again.
//!   Branches deleted while no webhook said so are found by the schedule (`branches.rs`).
//! - `workflow_job`: what `jobs.rs` says, a queued job waiting on the page and a completed one
//!   closing the run that never said done. A local run has no job; `api::close_silent` closes
//!   it once it said nothing for an hour.
//! - `workflow_run`: where an attempt of a proof workflow stands (one a CI run of the
//!   repository came from). While one is going the review waits; once it completed, a leg its
//!   plan made that opened no run never will, and a head no run of reached the host ended
//!   without its proof. The review names what to run again; a person or an agent runs it.
//!   GitHub does not resend a delivery the host missed, so the schedule asks GitHub about an
//!   attempt it has not heard completed for ten minutes (`review::ask_attempts`).

use fearlezz_proof::events::Source;
use serde::Deserialize;
use wasm_bindgen::JsValue;
use worker::{D1Database, Env, Request, Response};

use crate::work::{Derive, Event, RUNS, RunRow, Write};
use crate::{Answer, Config, Refusal, api, crypto, github, jobs, now, room};

#[derive(Deserialize)]
struct Repository {
    full_name: String,
}

#[derive(Deserialize)]
struct PullEvent {
    action: String,
    pull_request: Pull,
    repository: Repository,
}

#[derive(Deserialize)]
struct Pull {
    number: u64,
    title: String,
    html_url: Option<String>,
    head: Head,
    user: Option<User>,
}

#[derive(Deserialize)]
struct User {
    login: String,
}

#[derive(Deserialize)]
struct Head {
    sha: String,
    #[serde(rename = "ref")]
    branch: String,
    repo: Option<Repository>,
}

#[derive(Deserialize)]
struct DeleteEvent {
    #[serde(rename = "ref")]
    name: String,
    ref_type: String,
    repository: Repository,
}

#[derive(Deserialize)]
struct JobEvent {
    action: String,
    workflow_job: WorkflowJob,
    repository: Repository,
}

#[derive(Deserialize)]
struct WorkflowJob {
    id: u64,
    run_id: u64,
    run_attempt: u32,
    /// The runner that took it; none while it is queued.
    runner_name: Option<String>,
    name: String,
    head_sha: String,
    head_branch: Option<String>,
    html_url: Option<String>,
}

#[derive(Deserialize)]
struct RunEvent {
    workflow_run: WorkflowRun,
    repository: Repository,
}

#[derive(Deserialize)]
struct WorkflowRun {
    id: u64,
    run_attempt: u32,
    /// Where it stands, with its `conclusion` once completed, which `github::stands` reads.
    status: String,
    conclusion: Option<String>,
    head_sha: String,
    head_branch: Option<String>,
    /// The workflow file (`.github/workflows/proof.yml`).
    path: String,
    /// The repository its commit is from: a fork's for a pull request from one.
    head_repository: Option<Repository>,
}

pub async fn receive(mut req: Request, env: &Env, config: &Config) -> Answer {
    let body = req.bytes().await?;
    let signature = req
        .headers()
        .get("X-Hub-Signature-256")?
        .unwrap_or_default();
    let mac = signature
        .strip_prefix("sha256=")
        .and_then(|h| hex::decode(h).ok());
    let signed = match mac {
        Some(mac) => crypto::hmac_verify(&config.webhook_secret, &body, &mac).await?,
        None => false,
    };
    if !signed {
        return Err(Refusal::new(401, "the webhook's signature does not hold"));
    }
    let event = req.headers().get("X-GitHub-Event")?.unwrap_or_default();
    let bad = |e: serde_json::Error| {
        Refusal::new(400, format!("a {event} event GitHub would not send: {e}"))
    };
    match event.as_str() {
        "pull_request" => pull_request(env, serde_json::from_slice(&body).map_err(bad)?).await?,
        "workflow_job" => workflow_job(env, serde_json::from_slice(&body).map_err(bad)?).await?,
        "workflow_run" => workflow_run(env, serde_json::from_slice(&body).map_err(bad)?).await?,
        "delete" => delete(env, config, serde_json::from_slice(&body).map_err(bad)?).await?,
        _ => {}
    }
    Ok(Response::empty()?.with_status(202))
}

async fn pull_request(env: &Env, event: PullEvent) -> worker::Result<()> {
    let pull = &event.pull_request;
    let repository = &event.repository.full_name;
    let from = pull.head.repo.as_ref().map(|r| r.full_name.as_str());
    if !from.is_some_and(|f| f.eq_ignore_ascii_case(repository)) {
        return Ok(());
    }
    let repo = repository.to_lowercase();
    let db = env.d1("DB")?;
    let number = (pull.number as f64).into();
    match event.action.as_str() {
        "closed" => {
            db.prepare(
                "INSERT INTO pulls (repo, number, closed) VALUES (?1, ?2, 1) ON CONFLICT (repo, number) DO UPDATE SET closed = 1",
            )
            .bind(&[repo.as_str().into(), number])?
            .run()
            .await?;
            told_closed(env, &repo, pull.number).await
        }
        "opened" | "synchronize" | "reopened" => {
            db.prepare(
                "INSERT INTO pulls (repo, number) VALUES (?1, ?2) ON CONFLICT (repo, number) DO UPDATE SET closed = 0",
            )
            .bind(&[repo.as_str().into(), number])?
            .run()
            .await?;
            // A repository no CI proof ever reached does not prove with Fearlezz (the app can be
            // installed on every repository of an owner), so its pull requests get no work and
            // no check run that would wait for CI forever. Its first proof makes the work itself.
            if !proven(&db, &repo).await? {
                return Ok(());
            }
            let id: Option<String> = db
                .prepare(
                    "INSERT INTO works (id, repo, repository, branch, pull, pull_title, pull_url, head, author, head_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
                     ON CONFLICT (repo, branch) DO UPDATE SET repository = excluded.repository, pull = excluded.pull, \
                     pull_title = excluded.pull_title, pull_url = COALESCE(excluded.pull_url, works.pull_url), head = excluded.head, \
                     author = COALESCE(excluded.author, works.author), gone = NULL, head_at = excluded.head_at, mergeable = NULL, base = NULL \
                     RETURNING id",
                )
                .bind(&[
                    crypto::random_id()?.into(),
                    repo.as_str().into(),
                    repository.as_str().into(),
                    pull.head.branch.as_str().into(),
                    (pull.number as f64).into(),
                    pull.title.as_str().into(),
                    pull.html_url.as_deref().map_or(JsValue::NULL, JsValue::from),
                    pull.head.sha.as_str().into(),
                    pull.user
                        .as_ref()
                        .map_or(JsValue::NULL, |u| u.login.as_str().into()),
                    (now() as f64).into(),
                ])?
                .first(Some("id"))
                .await?;
            match id {
                Some(id) => {
                    // An opening (of this pull request again, or of a new one on a branch whose
                    // last one closed) tells its pages whether it is closed now, with the review.
                    let write = Write {
                        statements: Vec::new(),
                        event: (event.action != "synchronize").then_some(Event::Closed),
                        derive: Derive::Review,
                    };
                    room::write(env, &id, &write).await
                }
                None => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

/// Whether a CI run of `repo` ever reached the host: only then does it prove with Fearlezz.
async fn proven(db: &D1Database, repo: &str) -> worker::Result<bool> {
    let found: Option<f64> = db
        .prepare(
            "SELECT 1 AS found FROM runs r JOIN works w ON w.id = r.work \
             WHERE w.repo = ?1 AND json_extract(r.source, '$.kind') = 'ci' LIMIT 1",
        )
        .bind(&[repo.into()])?
        .first(Some("found"))
        .await?;
    Ok(found.is_some())
}

/// Closes the work of a deleted branch, once GitHub says it is gone.
async fn delete(env: &Env, config: &Config, event: DeleteEvent) -> worker::Result<()> {
    if event.ref_type != "branch" {
        return Ok(());
    }
    let repo = event.repository.full_name.to_lowercase();
    crate::branches::deleted(env, config, &repo, &event.name).await
}

/// Tells the pages of the work of pull request `number` of `repo` that it closed.
async fn told_closed(env: &Env, repo: &str, number: u64) -> worker::Result<()> {
    let db = env.d1("DB")?;
    let id: Option<String> = db
        .prepare("SELECT id FROM works WHERE repo = ?1 AND pull = ?2 ORDER BY rowid DESC")
        .bind(&[repo.into(), (number as f64).into()])?
        .first(Some("id"))
        .await?;
    let Some(id) = id else {
        return Ok(());
    };
    let write = Write {
        statements: Vec::new(),
        event: Some(Event::Closed),
        derive: Derive::No,
    };
    room::write(env, &id, &write).await
}

async fn workflow_job(env: &Env, event: JobEvent) -> worker::Result<()> {
    let job = &event.workflow_job;
    let repo = event.repository.full_name.to_lowercase();
    let Some(branch) = &job.head_branch else {
        return Ok(());
    };
    let db = env.d1("DB")?;
    db.prepare(
        "INSERT INTO jobs (repo, id, workflow_run, run_attempt, runner, name, head, branch, state, url, since) \
         VALUES (?1, ?2, ?3, ?10, ?11, ?4, ?5, ?6, ?7, ?8, ?9) \
         ON CONFLICT (repo, id) DO UPDATE SET state = excluded.state, head = excluded.head, \
         runner = COALESCE(excluded.runner, jobs.runner)",
    )
    .bind(&[
        repo.as_str().into(),
        (job.id as f64).into(),
        (job.run_id as f64).into(),
        job.name.as_str().into(),
        job.head_sha.as_str().into(),
        branch.as_str().into(),
        event.action.as_str().into(),
        job.html_url.as_deref().map_or(JsValue::NULL, JsValue::from),
        (now() as f64).into(),
        f64::from(job.run_attempt).into(),
        job.runner_name.as_deref().map_or(JsValue::NULL, JsValue::from),
    ])?
    .run()
    .await?;
    if event.action == "completed" {
        cancel(env, &repo, job).await?;
    }
    let work: Option<String> = db
        .prepare("SELECT id FROM works WHERE repo = ?1 AND branch = ?2")
        .bind(&[repo.as_str().into(), branch.as_str().into()])?
        .first(Some("id"))
        .await?;
    if let Some(work) = work {
        // A runner names the leg of the run the job is, which can move the review.
        let derive = match job.runner_name {
            Some(_) => Derive::Review,
            None => Derive::No,
        };
        let write = Write {
            statements: Vec::new(),
            event: Some(Event::Waiting),
            derive,
        };
        room::write(env, &work, &write).await?;
    }
    Ok(())
}

/// Keeps where an attempt of a proof workflow stands (`github::stands`) and when the host heard
/// it, and derives the review of its branch's work again. Only an attempt of a workflow a CI run of the
/// repository came from, or of a workflow run such a run names, is kept: every other workflow
/// of the repository never moves a review, nor does a fork's run, as with its pull requests.
async fn workflow_run(env: &Env, event: RunEvent) -> worker::Result<()> {
    let run = &event.workflow_run;
    let repository = &event.repository.full_name;
    let from = run.head_repository.as_ref().map(|r| r.full_name.as_str());
    if !from.is_some_and(|f| f.eq_ignore_ascii_case(repository)) {
        return Ok(());
    }
    let repo = repository.to_lowercase();
    let db = env.d1("DB")?;
    let kept: Option<String> = db
        .prepare(
            "INSERT INTO attempts (repo, workflow_run, run_attempt, head, path, status, heard) \
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7 WHERE EXISTS ( \
               SELECT 1 FROM works w JOIN runs r ON r.work = w.id \
               WHERE w.repo = ?1 AND json_extract(r.source, '$.workflow') = ?5) \
             OR EXISTS ( \
               SELECT 1 FROM runs r JOIN works w ON w.id = r.work \
               WHERE json_extract(r.source, '$.run_id') = ?2 AND w.repo = ?1) \
             ON CONFLICT (repo, workflow_run, run_attempt) \
               DO UPDATE SET status = excluded.status, heard = excluded.heard \
               WHERE attempts.status != 'completed' \
             RETURNING status",
        )
        .bind(&[
            repo.as_str().into(),
            (run.id as f64).into(),
            f64::from(run.run_attempt).into(),
            run.head_sha.as_str().into(),
            run.path.as_str().into(),
            github::stands(&run.status, run.conclusion.as_deref()).into(),
            (now() as f64).into(),
        ])?
        .first(Some("status"))
        .await?;
    let (Some(_), Some(branch)) = (kept, &run.head_branch) else {
        return Ok(());
    };
    let work: Option<String> = db
        .prepare("SELECT id FROM works WHERE repo = ?1 AND branch = ?2")
        .bind(&[repo.as_str().into(), branch.as_str().into()])?
        .first(Some("id"))
        .await?;
    match work {
        Some(work) => {
            let write = Write {
                statements: Vec::new(),
                event: None,
                derive: Derive::Review,
            };
            room::write(env, &work, &write).await
        }
        None => Ok(()),
    }
}

/// Closes, as cancelled, the run of `repo` still running that the completed `job` was.
async fn cancel(env: &Env, repo: &str, job: &WorkflowJob) -> worker::Result<()> {
    #[derive(Deserialize)]
    struct NameRow {
        name: String,
    }
    let Some(runner) = &job.runner_name else {
        return Ok(());
    };
    let db = env.d1("DB")?;
    let binds = [
        repo.into(),
        (job.run_id as f64).into(),
        f64::from(job.run_attempt).into(),
        runner.as_str().into(),
    ];
    // Every job of the attempt this runner took, this one stored already.
    let names: Vec<String> = db
        .prepare(
            "SELECT name FROM jobs WHERE repo = ?1 AND workflow_run = ?2 AND run_attempt = ?3 AND runner = ?4",
        )
        .bind(&binds)?
        .all()
        .await?
        .results::<NameRow>()?
        .into_iter()
        .map(|r| r.name)
        .collect();
    let rows = db
        .prepare(format!(
            "{RUNS} WHERE w.repo = ?1 AND r.state = 'running' AND json_extract(r.source, '$.kind') = 'ci' \
             AND json_extract(r.source, '$.run_id') = ?2 AND json_extract(r.source, '$.run_attempt') = ?3 \
             AND json_extract(r.source, '$.runner_name') = ?4"
        ))
        .bind(&binds)?
        .all()
        .await?
        .results::<RunRow>()?;
    for row in rows {
        let own = match row.source()? {
            Source::Ci { job: id, .. } => {
                jobs::own(names.iter().map(String::as_str), &id) == Some(job.name.as_str())
            }
            Source::Local { .. } => false,
        };
        if own {
            api::cancel(env, &row.id, &row.work, false).await?;
        }
    }
    Ok(())
}
