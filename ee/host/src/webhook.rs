//! GitHub's webhooks to the app, at `POST /api/github/webhook`, each signed with the webhook
//! secret (`X-Hub-Signature-256`); an unsigned or badly signed one is refused before anything
//! in it is read.
//!
//! A webhook is a hint, never a fact the host keeps: it makes the work it names due now
//! (`reconcile::hint`), and the work's room asks GitHub where it stands. GitHub does not resend a
//! delivery the host missed, and a late one may say less than GitHub knows now; either way the
//! work is observed on its own cadence too, so nothing depends on a webhook arriving.
//!
//! - `pull_request`, in a repository a CI proof reached before: names the work of its branch, made
//!   if it is new (its pull request's head, title and author come from GitHub when it is
//!   observed). A pull request from a fork is passed over: its CI gets no OIDC token, so no hosted
//!   run comes. A repository no CI proof ever reached does not prove with Fearlezz (the app can
//!   be installed on every repository of an owner), so its pull requests get no work and no check
//!   run that would wait for CI forever. Its first proof makes the work itself.
//! - `delete` of a branch, `workflow_job` and `workflow_run`: name the work of their branch.

use serde::Deserialize;
use worker::{D1Database, Env, Request, Response};

use crate::{Answer, Config, Refusal, crypto, reconcile};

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
    head: Head,
}

#[derive(Deserialize)]
struct Head {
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
    workflow_job: WorkflowJob,
    repository: Repository,
}

#[derive(Deserialize)]
struct WorkflowJob {
    head_branch: Option<String>,
}

#[derive(Deserialize)]
struct RunEvent {
    workflow_run: WorkflowRun,
    repository: Repository,
}

#[derive(Deserialize)]
struct WorkflowRun {
    head_branch: Option<String>,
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
        "delete" => delete(env, serde_json::from_slice(&body).map_err(bad)?).await?,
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
    // A pull request that closed makes no work; the one it had is observed.
    if !matches!(event.action.as_str(), "opened" | "synchronize" | "reopened") {
        return reconcile::hint_branch(env, &repo, &pull.head.branch).await;
    }
    let db = env.d1("DB")?;
    if !proven(&db, &repo).await? {
        return Ok(());
    }
    // The branch's work is the pull request's: one opened on a branch whose last one closed
    // takes its place. What else GitHub holds of it is read when it is observed.
    let id: Option<String> = db
        .prepare(
            "INSERT INTO works (id, repo, repository, branch, pull) VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT (repo, branch) DO UPDATE SET pull = excluded.pull \
             RETURNING id",
        )
        .bind(&[
            crypto::random_id()?.into(),
            repo.as_str().into(),
            repository.as_str().into(),
            pull.head.branch.as_str().into(),
            (pull.number as f64).into(),
        ])?
        .first(Some("id"))
        .await?;
    match id {
        Some(id) => reconcile::hint(env, &id).await,
        None => Ok(()),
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

async fn delete(env: &Env, event: DeleteEvent) -> worker::Result<()> {
    if event.ref_type != "branch" {
        return Ok(());
    }
    let repo = event.repository.full_name.to_lowercase();
    reconcile::hint_branch(env, &repo, &event.name).await
}

async fn workflow_job(env: &Env, event: JobEvent) -> worker::Result<()> {
    let repo = event.repository.full_name.to_lowercase();
    match &event.workflow_job.head_branch {
        Some(branch) => reconcile::hint_branch(env, &repo, branch).await,
        None => Ok(()),
    }
}

async fn workflow_run(env: &Env, event: RunEvent) -> worker::Result<()> {
    let run = &event.workflow_run;
    let repository = &event.repository.full_name;
    let from = run.head_repository.as_ref().map(|r| r.full_name.as_str());
    if !from.is_some_and(|f| f.eq_ignore_ascii_case(repository)) {
        return Ok(());
    }
    let repo = repository.to_lowercase();
    match &run.head_branch {
        Some(branch) => reconcile::hint_branch(env, &repo, branch).await,
        None => Ok(()),
    }
}
