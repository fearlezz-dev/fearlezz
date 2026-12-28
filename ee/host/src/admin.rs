//! What the automation could not settle by itself, for the repository page's admin section, and
//! the tools that settle it now: Check again and Send now.
//!
//! - Stuck work: an open work whose review has not settled though GitHub says its CI ended
//!   (`fearlezz_proof::review::Stuck`), past its grace.
//! - Weaker proof to accept: an open work whose head weakens its proof while no admin accepted
//!   it, with the run an accept is of (`say::accept`).
//! - Owed to GitHub: what the outbox still owes the repository's pull requests, with what GitHub
//!   last answered and when the next try is (`outbox.rs`).
//! - Who may review: the collaborators GitHub lists to the app, kept 5 minutes, to people with
//!   write access, as GitHub itself shows them.
//!
//! Check again (`POST /api/v2/check`) observes a work now, as the sweep does every 10 minutes at
//! the latest (`reconcile::check`), and answers where its review stands after; without a branch
//! it makes every open work of the repository due now and answers at once. Send now (`POST
//! /api/v2/owed/send`) makes everything the repository owes GitHub due now and wakes each work's
//! room. Each takes write access, checked here, and is safe to run twice.

use fearlezz_proof::floor::Weakening;
use fearlezz_proof::review::{Review, Role, Stuck};
use serde::{Deserialize, Serialize};
use serde_json::json;
use worker::{D1Database, Env, Headers, Request, Response};

use crate::access::{self, Action, Person, Viewer};
use crate::work::{self, Place, WorkRow, read};
use crate::{
    Answer, Config, Refusal, cache, github, not_found, now, reconcile, repo_key, room, session,
};

/// How long the host keeps who may review a repository before it asks GitHub again.
const ROLES_SECONDS: i64 = 300;

/// An open work of the repository, as the admin section reads it.
#[derive(Deserialize)]
struct OpenRow {
    #[serde(flatten)]
    work: WorkRow,
    head: Option<String>,
    review: Option<String>,
    observed: Option<f64>,
}

/// A work as a row of the section names it.
#[derive(Serialize)]
struct Named {
    path: String,
    branch: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pull: Option<u64>,
    title: String,
}

impl Named {
    fn of(row: &WorkRow) -> Named {
        let pull = row.pull.map(|p| p as u64);
        Named {
            path: work::page_path(&row.repository, &row.branch, pull),
            branch: row.branch.clone(),
            pull,
            title: row.pull_title.clone().unwrap_or_default(),
        }
    }
}

#[derive(Serialize)]
struct StuckWork {
    #[serde(flatten)]
    work: Named,
    stuck: Stuck,
}

#[derive(Serialize)]
struct Weaker {
    #[serde(flatten)]
    work: Named,
    /// The run an accept is of: the one the review names (`Review::to_accept`), else the newest
    /// finished CI run of the head.
    #[serde(skip_serializing_if = "Option::is_none")]
    run: Option<String>,
    head: String,
    weakened: Vec<Weakening>,
}

/// One record the repository owes GitHub.
#[derive(Deserialize)]
struct OwedRow {
    kind: String,
    pull: f64,
    tried_at: Option<f64>,
    last_error: Option<String>,
    next_at: f64,
    blocked: Option<String>,
}

/// `GET /api/v2/admin/<owner>/<repo>`: the admin section of a signed in person who may read the
/// repository. `{"role", "stuck": [...], "weaker": [...], "owed": {...}, "roles": {...} | null,
/// "swept": {"at", "open", "cut"}}`, `cut` when more works may be open than it looked at.
pub(crate) async fn data(
    req: &Request,
    env: &Env,
    config: &Config,
    owner: &str,
    name: &str,
) -> Answer {
    let person = session::read(req, env)
        .await?
        .ok_or_else(|| Refusal::new(401, "sign in to see what waits on this repository"))?;
    let repo = repo_key(owner, name);
    let viewer = Viewer::Person(&person);
    access::can(env, config, viewer, Action::Read { work: None }, &repo)
        .await
        .map_err(Refusal::hidden)?;
    let repository = format!("{owner}/{name}");
    let role = access::role(env, config, &person, &repository).await?;
    let db = env.d1("DB")?;
    let open = open(&db, &repo).await?;
    let at = now() as f64;
    let mut stuck = Vec::new();
    let mut weaker = Vec::new();
    for row in &open {
        let Some(review) = row.review.as_deref().map(read::<Review>).transpose()? else {
            continue;
        };
        if let Some(s) = review.stuck.clone().filter(|s| s.shown(at)) {
            stuck.push(StuckWork {
                work: Named::of(&row.work),
                stuck: s,
            });
        }
        if review.weakenings_wait() && row.head.as_deref() == Some(review.head.as_str()) {
            let run = match review.to_accept {
                Some(run) => Some(run),
                None => accepted_run(&db, &row.work.id, &review.head).await?,
            };
            weaker.push(Weaker {
                work: Named::of(&row.work),
                run,
                head: review.head.clone(),
                weakened: review.weakened,
            });
        }
    }
    // Who may review, for a person who may see it; null when GitHub could not be asked.
    let roles = if access::can(env, config, viewer, Action::Roles, &repository)
        .await
        .is_ok()
    {
        roles(env, config, &repository).await.ok()
    } else {
        None
    };
    let swept = open.iter().filter_map(|r| r.observed).reduce(f64::max);
    let answer = json!({
        "role": role.word(),
        "stuck": stuck,
        "weaker": weaker,
        "owed": owed(&db, &repo).await?,
        "roles": roles,
        "swept": {"at": swept, "open": open.len(), "cut": open.len() >= OPEN_LIMIT},
    });
    let headers = Headers::new();
    headers.set("Cache-Control", "no-store")?;
    Ok(Response::from_json(&answer)?.with_headers(headers))
}

/// How many open works the admin section reads and Check all again asks: the most active, so
/// a repository with many branches stays within a request's budget of D1 and Durable Object
/// calls.
const OPEN_LIMIT: usize = 100;

/// The open works of the repository `repo` (lowercased), neither closed nor gone, the most
/// active `OPEN_LIMIT` of them.
async fn open(db: &D1Database, repo: &str) -> worker::Result<Vec<OpenRow>> {
    db.prepare(
        "SELECT w.id, w.repository, w.branch, w.pull, w.pull_title, w.pull_url, w.head, w.review, w.observed \
         FROM works w WHERE w.repo = ?1 AND w.gone IS NULL \
         AND NOT COALESCE((SELECT closed FROM pulls p WHERE p.repo = w.repo AND p.number = w.pull), 0) \
         ORDER BY w.active DESC LIMIT ?2",
    )
    .bind(&[repo.into(), (OPEN_LIMIT as f64).into()])?
    .all()
    .await?
    .results()
}

/// The newest finished CI run of `head` of work `work`, for a review that names none to accept: one
/// stored before reviews did, or when no run that has the word is done and weakens something, when
/// the host refuses the accept and says why.
async fn accepted_run(db: &D1Database, work: &str, head: &str) -> worker::Result<Option<String>> {
    db.prepare(
        "SELECT id FROM runs WHERE work = ?1 AND head = ?2 AND state = 'done' \
         AND json_extract(source, '$.kind') = 'ci' ORDER BY rowid DESC LIMIT 1",
    )
    .bind(&[work.into(), head.into()])?
    .first(Some("id"))
    .await
}

/// What the repository `repo` (lowercased) owes GitHub: how many check runs, comments and merges, the
/// last try that failed and what GitHub answered, the next try, and what GitHub refused for good.
async fn owed(db: &D1Database, repo: &str) -> worker::Result<serde_json::Value> {
    let rows: Vec<OwedRow> = db
        .prepare(
            "SELECT kind, pull, tried_at, last_error, next_at, blocked FROM outbox \
             WHERE repo = ?1 AND desired != '' AND (sent_hash IS NULL OR sent_hash != desired_hash)",
        )
        .bind(&[repo.into()])?
        .all()
        .await?
        .results()?;
    let (blocked, waiting): (Vec<&OwedRow>, Vec<&OwedRow>) =
        rows.iter().partition(|r| r.blocked.is_some());
    let count = |kind: &str| waiting.iter().filter(|r| r.kind == kind).count();
    let failed = waiting
        .iter()
        .filter(|r| r.last_error.is_some())
        .max_by(|a, b| {
            a.tried_at
                .unwrap_or(0.0)
                .total_cmp(&b.tried_at.unwrap_or(0.0))
        });
    let next = waiting
        .iter()
        .map(|r| r.next_at)
        .reduce(f64::min)
        .filter(|at| *at > 0.0);
    Ok(json!({
        "check_runs": count("check_run"),
        "comments": count("comment"),
        "merges": count("merge"),
        "tried_at": failed.and_then(|r| r.tried_at),
        "error": failed.and_then(|r| r.last_error.clone()),
        "next_at": next,
        "blocked": blocked
            .iter()
            .map(|r| json!({"kind": r.kind, "pull": r.pull as u64, "why": r.blocked}))
            .collect::<Vec<_>>(),
    }))
}

/// Who has access to a repository, and when GitHub was asked; nobody, never asked, when the app
/// is not installed on it.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct People {
    read_at: Option<f64>,
    pub(crate) people: Vec<github::Collaborator>,
}

/// Who has access to `repository`, as GitHub lists its collaborators to the app. Kept for
/// `ROLES_SECONDS`.
pub(crate) async fn people(
    env: &Env,
    config: &Config,
    repository: &str,
) -> Result<People, Refusal> {
    let key = format!("people:{}", repository.to_lowercase());
    if let Some(kept) = cache::get(env, &key).await? {
        return Ok(serde_json::from_str(&kept)?);
    }
    let Some(token) = github::installation_token(config, repository).await? else {
        return Ok(People::default());
    };
    let people = People {
        read_at: Some(now() as f64),
        people: github::collaborators(&token, config, repository).await?,
    };
    cache::put(env, &key, &serde_json::to_string(&people)?, ROLES_SECONDS).await?;
    Ok(people)
}

/// Who may review `repository`: logins by role, and when GitHub was asked.
async fn roles(env: &Env, config: &Config, repository: &str) -> Result<serde_json::Value, Refusal> {
    let People { read_at, people } = people(env, config, repository).await?;
    let of = |role: Role| -> Vec<&str> {
        people
            .iter()
            .filter(|p| p.role == role)
            .map(|p| p.login.as_str())
            .collect()
    };
    Ok(json!({
        "read_at": read_at,
        "admin": of(Role::Admin),
        "write": of(Role::Write),
        "read": of(Role::Less),
    }))
}

/// What Check again and Send now name: `{"repository": "owner/name", "branch"?}`.
#[derive(Deserialize)]
struct Ask {
    repository: String,
    #[serde(default)]
    branch: Option<String>,
}

/// The repository (lowercased) `ask` names, when `person` may write it: `404` for one they may
/// not see, `403` without write access.
async fn writable(
    env: &Env,
    config: &Config,
    person: &Person,
    ask: &Ask,
    action: Action<'_>,
) -> Result<String, Refusal> {
    let (owner, name) = ask.repository.split_once('/').ok_or_else(not_found)?;
    let repo = repo_key(owner, name);
    let viewer = Viewer::Person(person);
    access::can(env, config, viewer, Action::Read { work: None }, &repo)
        .await
        .map_err(Refusal::hidden)?;
    access::can(env, config, viewer, action, &ask.repository).await?;
    Ok(repo)
}

/// `POST /api/v2/check`: Check again. With a branch, its work is observed now and the answer is
/// `200 {"checked": true, "review": <review>}` once it was, or `202 {"checked": false}` when it
/// took longer than the wait (the page hears of it live). Without one, every open work of the
/// repository is due now: `202 {"asked": <count>}`.
pub(crate) async fn check(mut req: Request, env: &Env, config: &Config) -> Answer {
    let person = access::speaker(&req, env, config, "check a work again").await?;
    let ask: Ask = req
        .json()
        .await
        .map_err(|_| Refusal::new(400, "send {\"repository\": \"owner/name\", \"branch\"}"))?;
    let repo = writable(env, config, &person, &ask, Action::CheckAgain).await?;
    let db = env.d1("DB")?;
    let Some(branch) = &ask.branch else {
        let open = open(&db, &repo).await?;
        for row in &open {
            reconcile::hint(env, &row.work.id).await?;
        }
        return Ok(Response::from_json(&json!({"asked": open.len()}))?.with_status(202));
    };
    let work = work::find(&db, &repo, &Place::Branch(branch.clone()))
        .await?
        .ok_or_else(not_found)?;
    if !reconcile::check(env, &work).await? {
        return Ok(Response::from_json(&json!({"checked": false}))?.with_status(202));
    }
    let review: Option<String> = db
        .prepare("SELECT review FROM works WHERE id = ?1")
        .bind(&[work.as_str().into()])?
        .first(Some("review"))
        .await?;
    let review = review.as_deref().map(read::<Review>).transpose()?;
    Ok(Response::from_json(
        &json!({"checked": true, "review": review}),
    )?)
}

/// `POST /api/v2/owed/send`: Send now. Everything the repository owes GitHub is due now and
/// each work's room is woken to send it; GitHub's answers show on the page. `202 {"works"}`.
pub(crate) async fn send(mut req: Request, env: &Env, config: &Config) -> Answer {
    let person = access::speaker(&req, env, config, "send what GitHub is owed").await?;
    let ask: Ask = req
        .json()
        .await
        .map_err(|_| Refusal::new(400, "send {\"repository\": \"owner/name\"}"))?;
    let repo = writable(env, config, &person, &ask, Action::SendOwed).await?;
    let db = env.d1("DB")?;
    #[derive(Deserialize)]
    struct Owing {
        work: String,
    }
    let works: Vec<Owing> = db
        .prepare(
            "SELECT DISTINCT work FROM outbox WHERE repo = ?1 AND blocked IS NULL AND desired != '' \
             AND (sent_hash IS NULL OR sent_hash != desired_hash)",
        )
        .bind(&[repo.as_str().into()])?
        .all()
        .await?
        .results()?;
    db.prepare(
        "UPDATE outbox SET next_at = 0 WHERE repo = ?1 AND blocked IS NULL AND desired != '' \
         AND (sent_hash IS NULL OR sent_hash != desired_hash)",
    )
    .bind(&[repo.as_str().into()])?
    .run()
    .await?;
    for owing in &works {
        room::wake(env, &owing.work).await?;
    }
    Ok(Response::from_json(&json!({"works": works.len()}))?.with_status(202))
}
