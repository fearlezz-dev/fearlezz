//! A repository's proof health, at `GET /api/v2/health/<owner>/<repo>`: each run with its
//! work's page, each check's failures and time, the tests that failed or passed only when run
//! again and the time reused passes saved, over its newest CI runs that ended
//! with their proof, any branch. A gate run, which combines a split proof's legs, repeats
//! their checks, so it is left out. Who may read the repository may read it.
//!
//! The landing page, at `GET /api/v2/landing`, shows the host's own repository the same way
//! (`SHOWCASE_REPOSITORY`), with where its showcase pictures load from; its health only when
//! anyone may read it.

use fearlezz_proof::Check;
use fearlezz_proof::health::{Counted, Health};
use serde::Deserialize;
use worker::{Env, Headers, Request, Response};

use crate::access::{self, Action, Viewer};
use crate::work::{page_path, read};
use crate::{Answer, Config, repo_key, session};

/// How many of the newest runs it counts.
const RUNS: u32 = 50;

#[derive(Deserialize)]
struct Row {
    run: String,
    opened: f64,
    touched: f64,
    repository: String,
    branch: String,
    pull: Option<f64>,
    entry: String,
}

pub(crate) async fn health(
    req: &Request,
    env: &Env,
    config: &Config,
    owner: &str,
    name: &str,
) -> Answer {
    let repo = repo_key(owner, name);
    let person = session::read(req, env).await?;
    let read_it = Action::Read { work: None };
    access::can(env, config, Viewer::of(person.as_ref()), read_it, &repo).await?;
    let health = of(env, &repo).await?;
    let headers = Headers::new();
    headers.set("Cache-Control", "no-store")?;
    Ok(Response::from_json(&health)?.with_headers(headers))
}

/// What the landing page shows of the host's own repository, for anyone.
pub(crate) async fn landing(env: &Env, config: &Config) -> Answer {
    let repository = &config.showcase_repository;
    let repo = repository.to_lowercase();
    let read_it = Action::Read { work: None };
    let health = match access::can(env, config, Viewer::Anonymous, read_it, &repo).await {
        Ok(()) => Some(of(env, &repo).await?),
        Err(_) => None,
    };
    let headers = Headers::new();
    // The same for everyone, and a push changes it within minutes.
    headers.set("Cache-Control", "public, max-age=300")?;
    let body = serde_json::json!({
        "repository": repository,
        "files": config.files_origin,
        "health": health,
    });
    Ok(Response::from_json(&body)?.with_headers(headers))
}

/// The health of the repository `repo` (lowercased) over its newest CI runs.
async fn of(env: &Env, repo: &str) -> worker::Result<Health> {
    let rows = env
        .d1("DB")?
        .prepare(
            "SELECT r.id AS run, r.opened, r.touched, w.repository, w.branch, w.pull, c.entry \
             FROM checks c JOIN runs r ON r.id = c.run JOIN works w ON w.id = r.work WHERE c.entry IS NOT NULL AND r.id IN \
             (SELECT r2.id FROM runs r2 JOIN works w2 ON w2.id = r2.work WHERE w2.repo = ?1 AND r2.state = 'done' \
              AND json_extract(r2.source, '$.kind') = 'ci' AND COALESCE(json_extract(r2.source, '$.gate'), 0) = 0 ORDER BY r2.opened DESC, r2.rowid DESC LIMIT ?2) \
             ORDER BY r.opened DESC, r.rowid DESC, c.position",
        )
        .bind(&[repo.into(), RUNS.into()])?
        .all()
        .await?
        .results::<Row>()?;
    let mut runs: Vec<(String, Counted)> = Vec::new();
    for row in rows {
        let check = read::<Check>(&row.entry)?;
        match runs.last_mut() {
            Some((run, counted)) if *run == row.run => counted.checks.push(check),
            _ => runs.push((
                row.run,
                Counted {
                    at: row.opened,
                    took: row.touched - row.opened,
                    path: page_path(&row.repository, &row.branch, row.pull.map(|n| n as u64)),
                    branch: row.branch,
                    checks: vec![check],
                },
            )),
        }
    }
    let runs: Vec<Counted> = runs.into_iter().map(|(_, counted)| counted).collect();
    Ok(Health::of(&runs))
}
