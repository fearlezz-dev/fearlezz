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
//!   One that merged, a fork's too, moved its base on, and a push to its branch moved the base of those stacked
//!   on it: the open pull requests into that branch are observed too (`reconcile::hint_into`).
//! - `delete` of a branch, `workflow_job` and `workflow_run`: name the work of their branch. A
//!   workflow run a push started says that branch moved on, so the pull requests into it are
//!   observed again.
//!   One a pull request started, a fork's too, also says that GitHub holds it until someone starts
//!   it, or that what it held runs now (`starts`); so does a pull request that moved on or closed.
//! - `installation` and `installation_repositories`, of any action: the stored repositories and
//!   their default branches are listed again at once (`repository::store`). When created,
//!   unsuspended, new permissions accepted or repositories added, the app may also write where
//!   it could not, so what GitHub refused there over the app's access (no installation or
//!   token, or a `403` or `404` without a wait) is owed again (`outbox::unblock`) and their
//!   works are due now. A write GitHub refused for its body (a `422`) stays refused: access does
//!   not make it right. An installation removed or suspended needs
//!   nothing more: GitHub refuses the next write, which blocks it with GitHub's reason.

use serde::Deserialize;
use worker::{D1Database, Env, Request, Response};

use crate::starts::{self, Moved};
use crate::{Answer, Config, Refusal, crypto, github, reconcile};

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
    base: Base,
    /// Whether it merged, once closed.
    #[serde(default)]
    merged: bool,
}

#[derive(Deserialize)]
struct Base {
    #[serde(rename = "ref")]
    branch: String,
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
struct InstallationEvent {
    action: String,
    installation: Installation,
}

#[derive(Deserialize)]
struct Installation {
    account: Account,
}

#[derive(Deserialize)]
struct Account {
    login: String,
}

#[derive(Deserialize)]
struct InstallationRepositoriesEvent {
    action: String,
    #[serde(default)]
    repositories_added: Vec<Repository>,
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
    action: String,
    workflow_run: WorkflowRun,
    repository: Repository,
}

#[derive(Deserialize)]
struct WorkflowRun {
    head_branch: Option<String>,
    /// What started it, such as `push` or `pull_request`.
    event: Option<String>,
    /// The repository its commit is from: a fork's for a pull request from one.
    head_repository: Option<Repository>,
    #[serde(default)]
    head_sha: String,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    conclusion: Option<String>,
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
        "installation" => {
            let event: InstallationEvent = serde_json::from_slice(&body).map_err(bad)?;
            let given = ["created", "unsuspend", "new_permissions_accepted"];
            // The event may not list its repositories (an installation on all of them), so every
            // repository of its account counts.
            if given.contains(&event.action.as_str()) {
                let owner = event.installation.account.login.to_lowercase();
                installed(env, &format!("{}/%", literal(&owner))).await?;
            }
            listed(env, config).await;
        }
        "installation_repositories" => {
            let event: InstallationRepositoriesEvent =
                serde_json::from_slice(&body).map_err(bad)?;
            if event.action == "added" {
                for repository in &event.repositories_added {
                    installed(env, &literal(&repository.full_name.to_lowercase())).await?;
                }
            }
            listed(env, config).await;
        }
        _ => {}
    }
    Ok(Response::empty()?.with_status(202))
}

async fn pull_request(env: &Env, event: PullEvent) -> worker::Result<()> {
    let pull = &event.pull_request;
    let repository = &event.repository.full_name;
    if matches!(event.action.as_str(), "synchronize" | "closed") {
        let moved = Moved::Pull(pull.number);
        logged(starts::drop_moved(env, &repository.to_lowercase(), moved).await);
    }
    let from = pull.head.repo.as_ref().map(|r| r.full_name.as_str());
    let own = from.is_some_and(|f| f.eq_ignore_ascii_case(repository));
    // Its own work first: the pull requests into a base may be many, and are looked at hourly.
    if own {
        named(env, &event).await?;
    }
    let moved = match event.action.as_str() {
        "closed" if pull.merged => &pull.base.branch,
        "synchronize" if own => &pull.head.branch,
        _ => return Ok(()),
    };
    reconcile::hint_into(env, &repository.to_lowercase(), moved).await
}

/// Makes the work `event`'s pull request names due now, made if new.
async fn named(env: &Env, event: &PullEvent) -> worker::Result<()> {
    let pull = &event.pull_request;
    let repository = &event.repository.full_name;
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
             ON CONFLICT (repo, branch) DO UPDATE SET pull = excluded.pull, \
             asked_shown = CASE WHEN works.pull IS excluded.pull THEN works.asked_shown ELSE 'null' END \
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

/// `name` as a `LIKE` pattern that matches only itself (`\` escapes).
fn literal(name: &str) -> String {
    name.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Lists the app's installations again for an installation webhook. A listing GitHub fails is
/// logged, not refused: the schedule lists them again within ten minutes.
async fn listed(env: &Env, config: &Config) {
    if let Err(error) = crate::repository::store(env, config).await {
        worker::console_error!("the installed repositories were not listed again: {error}");
    }
}

/// The app may write to the repositories `repos` names again (a repository, or `owner/%` for
/// every one of an account): what GitHub refused there over the app's access is owed again, and
/// each work it was for is due now.
async fn installed(env: &Env, repos: &str) -> worker::Result<()> {
    let db = env.d1("DB")?;
    for work in crate::outbox::unblock(&db, repos).await? {
        reconcile::hint(env, &work).await?;
    }
    Ok(())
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

/// Logs that what waits to be started was not kept up: the schedule reads it again, and the rest
/// of the webhook counts more.
fn logged(kept: worker::Result<()>) {
    if let Err(error) = kept {
        worker::console_error!("the workflows that wait to be started did not move: {error}");
    }
}

async fn workflow_run(env: &Env, event: RunEvent) -> worker::Result<()> {
    let run = &event.workflow_run;
    let repository = &event.repository.full_name;
    if run.event.as_deref() == Some("pull_request") {
        let repo = repository.to_lowercase();
        let status = run.status.as_deref().unwrap_or_default();
        logged(match github::stands(status, run.conclusion.as_deref()) {
            "action_required" => starts::hint(env, &repo).await,
            _ => starts::drop_moved(env, &repo, Moved::Head(&run.head_sha)).await,
        });
    }
    let from = run.head_repository.as_ref().map(|r| r.full_name.as_str());
    if !from.is_some_and(|f| f.eq_ignore_ascii_case(repository)) {
        return Ok(());
    }
    let repo = repository.to_lowercase();
    let Some(branch) = &run.head_branch else {
        return Ok(());
    };
    reconcile::hint_branch(env, &repo, branch).await?;
    if event.action == "requested" && run.event.as_deref() == Some("push") {
        reconcile::hint_into(env, &repo, branch).await?;
    }
    Ok(())
}
