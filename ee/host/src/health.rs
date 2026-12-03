//! A repository's proof health, at `GET /api/v2/health/<owner>/<repo>`: each run with its
//! work's page, each check's failures and time, the tests that failed or passed only when run
//! again, the time reused passes saved and how a run spends its time over its CI jobs, over its
//! newest CI runs that ended with their proof, any branch. A gate run, which combines a split
//! proof's legs, repeats their checks, so it only counts in how a run spends its time, for the
//! attempts of those runs. Who may read the repository may read it.
//!
//! The landing page, at `GET /api/v2/landing`, shows the host's own repository the same way
//! (`SHOWCASE_REPOSITORY`), with where its showcase pictures load from; its health only when
//! anyone may read it.

use std::collections::{BTreeMap, BTreeSet};

use fearlezz_proof::Check;
use fearlezz_proof::events::Source;
use fearlezz_proof::health::{CiJob, Counted, Health};
use serde::Deserialize;
use worker::{Env, Headers, Request, Response, wasm_bindgen::JsValue};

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
    source: String,
    started: Option<f64>,
    entry: String,
}

/// A gate run, which has no checks of its own.
#[derive(Deserialize)]
struct Gate {
    opened: f64,
    touched: f64,
    repository: String,
    branch: String,
    pull: Option<f64>,
    source: String,
}

/// The page of the work on `branch` of `repository`, its pull request's when it has one.
fn path_of(repository: &str, branch: &str, pull: Option<f64>) -> String {
    page_path(repository, branch, pull.map(|n| n as u64))
}

/// The CI job a run's `source` names; a run from no CI job is its own.
fn job_of(source: &str, run: &str) -> worker::Result<CiJob> {
    Ok(match read::<Source>(source)? {
        Source::Ci {
            job,
            run_id,
            run_attempt,
            leg,
            planned,
            gate,
            ..
        } => CiJob {
            attempt: format!("{run_id}/{run_attempt}"),
            name: if gate {
                "gate".to_owned()
            } else {
                leg.unwrap_or(job)
            },
            gate,
            planned,
        },
        Source::Local { .. } => CiJob {
            attempt: run.to_owned(),
            name: "local".to_owned(),
            gate: false,
            planned: Vec::new(),
        },
    })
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
            "SELECT r.id AS run, r.opened, r.touched, w.repository, w.branch, w.pull, r.source, c.started, c.entry \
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
        if runs.last().is_none_or(|(run, _)| *run != row.run) {
            let job = job_of(&row.source, &row.run)?;
            runs.push((
                row.run.clone(),
                Counted {
                    at: row.opened,
                    took: row.touched - row.opened,
                    path: path_of(&row.repository, &row.branch, row.pull),
                    branch: row.branch,
                    checks: Vec::new(),
                    job,
                    started: BTreeMap::new(),
                },
            ));
        }
        if let Some((_, counted)) = runs.last_mut() {
            if let Some(started) = row.started {
                counted.started.insert(check.id.clone(), started);
            }
            counted.checks.push(check);
        }
    }
    let mut runs: Vec<Counted> = runs.into_iter().map(|(_, counted)| counted).collect();
    runs.extend(gates(env, repo, &runs).await?);
    Ok(Health::of(&runs))
}

/// The gates of the workflow attempts `runs` were jobs of, found by their workflow runs (an
/// index on `runs`), at most one per attempt.
async fn gates(env: &Env, repo: &str, runs: &[Counted]) -> worker::Result<Vec<Counted>> {
    let attempts: BTreeSet<&str> = runs.iter().map(|r| r.job.attempt.as_str()).collect();
    let workflow_runs: BTreeSet<u64> = attempts
        .iter()
        .filter_map(|a| a.split_once('/')?.0.parse::<u64>().ok())
        .collect();
    if workflow_runs.is_empty() {
        return Ok(Vec::new());
    }
    let marks = (2..workflow_runs.len() + 2)
        .map(|n| format!("?{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut binds: Vec<JsValue> = vec![repo.into()];
    // D1 binds numbers as doubles; a workflow run id fits one exactly.
    binds.extend(workflow_runs.iter().map(|&id| JsValue::from(id as f64)));
    let rows = env
        .d1("DB")?
        .prepare(format!(
            "SELECT r.opened, r.touched, w.repository, w.branch, w.pull, r.source \
             FROM runs r JOIN works w ON w.id = r.work WHERE json_extract(r.source, '$.run_id') IN ({marks}) \
             AND w.repo = ?1 AND r.state = 'done' AND json_extract(r.source, '$.kind') = 'ci' \
             AND COALESCE(json_extract(r.source, '$.gate'), 0) = 1"
        ))
        .bind(&binds)?
        .all()
        .await?
        .results::<Gate>()?;
    let mut gates = Vec::new();
    for row in rows {
        let job = job_of(&row.source, "")?;
        if !attempts.contains(job.attempt.as_str()) {
            continue;
        }
        gates.push(Counted {
            at: row.opened,
            took: row.touched - row.opened,
            path: path_of(&row.repository, &row.branch, row.pull),
            branch: row.branch,
            checks: Vec::new(),
            job,
            started: BTreeMap::new(),
        });
    }
    Ok(gates)
}
