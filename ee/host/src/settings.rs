//! A person's own settings: where they are signed in (this browser's session and each CLI
//! token, with when each ends) and the share links they made. Only the person sees them, by
//! their session alone, and may end only their own sign ins.
//!
//! A CLI token lives 30 days from its last use (`cli.rs`), a browser's session 8 hours
//! (`session.rs`). Signing out a CLI deletes its token; signing out everywhere else deletes
//! every other session and every CLI token of the person. A share's token is kept only as its
//! HMAC (`share.rs`), so the list names each link but cannot show it again.

use serde::{Deserialize, Serialize};
use serde_json::json;
use wasm_bindgen::JsValue;
use worker::{Env, Headers, Request, Response};

use std::collections::BTreeMap;

use crate::access::{self, Action, Person, Viewer};
use crate::work;
use crate::{Answer, Config, Refusal, cli, not_found, now, pages, session};

/// `/settings`: the person's settings page; someone not signed in signs in first.
pub(crate) async fn page(req: &Request, env: &Env, config: &Config) -> Answer {
    if session::read(req, env).await?.is_none() {
        return session::to_sign_in("/settings");
    }
    pages::app(env, config, &Headers::new()).await
}

/// Who the rows of a person are: their GitHub user id, which never changes hands as a login
/// may. A row kept before ids were, which `0021_people_by_id.sql` could not name, is nobody's.
const MINE: &str = "user_id = ?1";

/// The person's GitHub user id, as `MINE` binds it.
async fn mine(env: &Env, config: &Config, person: &Person) -> Result<JsValue, Refusal> {
    Ok((person.id(env, config).await? as f64).into())
}

#[derive(Deserialize, Serialize)]
struct Cli {
    id: f64,
    used: f64,
    ends: f64,
    signed_in: Option<f64>,
    client: Option<String>,
}

#[derive(Deserialize)]
struct Shared {
    id: String,
    repo: String,
    repository: String,
    branch: String,
    pull: Option<f64>,
    title: Option<String>,
    made_at: f64,
    opened: f64,
    opened_at: Option<f64>,
}

/// `GET /api/v2/settings`: `{"login", "session": {"ends"}, "clis": [{"id", "used", "ends",
/// "signed_in", "client"}], "shares": [{"id", "hidden", "repository", "branch", "pull", "title",
/// "path", "made_at", "opened", "opened_at"}]}`, newest first. A share of a repository the person
/// can no longer read is `hidden`, naming nothing of it, so they can still revoke it.
pub(crate) async fn data(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = signed_in(req, env).await?;
    let db = env.d1("DB")?;
    let id = mine(env, config, &person).await?;
    let ends: Option<f64> = db
        .prepare("SELECT expires FROM sessions WHERE id = ?1")
        .bind(&[person.session().unwrap_or_default().into()])?
        .first(Some("expires"))
        .await?;
    let clis: Vec<Cli> = db
        .prepare(format!(
            "SELECT rowid AS id, used, used + ?2 AS ends, signed_in, client FROM cli_tokens \
             WHERE {MINE} AND used > ?3 ORDER BY used DESC"
        ))
        .bind(&[
            id.clone(),
            (cli::IDLE_SECONDS as f64).into(),
            ((now() - cli::IDLE_SECONDS) as f64).into(),
        ])?
        .all()
        .await?
        .results()?;
    let shares: Vec<Shared> = db
        .prepare(
            "SELECT s.id, w.repo, w.repository, w.branch, w.pull, w.pull_title AS title, s.made_at, s.opened, s.opened_at \
             FROM shares s JOIN works w ON w.id = s.work WHERE s.made_by_id = ?1 \
             ORDER BY s.made_at DESC, s.rowid DESC",
        )
        .bind(&[id])?
        .all()
        .await?
        .results()?;
    // Whether the person still reads each repository, asked once per repository.
    let mut reads: BTreeMap<String, bool> = BTreeMap::new();
    let viewer = Viewer::Person(&person);
    for share in &shares {
        if !reads.contains_key(&share.repo) {
            let read = access::can(
                env,
                config,
                viewer,
                Action::Read { work: None },
                &share.repo,
            )
            .await
            .is_ok();
            reads.insert(share.repo.clone(), read);
        }
    }
    let shares: Vec<serde_json::Value> = shares
        .into_iter()
        .map(|s| {
            if !reads[&s.repo] {
                return json!({
                    "id": s.id, "hidden": true, "made_at": s.made_at,
                    "opened": s.opened, "opened_at": s.opened_at,
                });
            }
            let path = work::page_path(&s.repository, &s.branch, s.pull.map(|p| p as u64));
            json!({
                "id": s.id, "hidden": false, "repository": s.repository, "branch": s.branch,
                "pull": s.pull, "title": s.title, "path": path, "made_at": s.made_at,
                "opened": s.opened, "opened_at": s.opened_at,
            })
        })
        .collect();
    let headers = Headers::new();
    headers.set("Cache-Control", "no-store")?;
    let answer = json!({
        "login": person.login,
        "session": {"ends": ends},
        "clis": clis,
        "shares": shares,
    });
    Ok(Response::from_json(&answer)?.with_headers(headers))
}

/// The person of the request's session; a CLI token never reads settings.
async fn signed_in(req: &Request, env: &Env) -> Result<Person, Refusal> {
    session::read(req, env)
        .await?
        .ok_or_else(|| Refusal::new(401, "sign in to see your settings"))
}

/// What sign out ends: one CLI token by its id, or every sign in but this browser's.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ending {
    Cli(f64),
    Others(bool),
}

/// `POST /api/v2/settings/sign-out`, `{"cli": <id>}` or `{"others": true}`: ends one of the
/// person's CLI sign ins, or every one but this browser's session. `200 {"ended": <count>}`; a CLI
/// that is not theirs, or gone, is `404`.
pub(crate) async fn sign_out(mut req: Request, env: &Env, config: &Config) -> Answer {
    let person = access::speaker(&req, env, config, "sign out").await?;
    let ending: Ending = req
        .json()
        .await
        .map_err(|_| Refusal::new(400, "send {\"cli\": <id>} or {\"others\": true}"))?;
    let db = env.d1("DB")?;
    let id = mine(env, config, &person).await?;
    let ended = match ending {
        Ending::Cli(cli) => {
            let gone = db
                .prepare(format!(
                    "DELETE FROM cli_tokens WHERE rowid = ?2 AND {MINE}"
                ))
                .bind(&[id, cli.into()])?
                .run()
                .await?;
            let n = changed(&gone);
            if n == 0 {
                return Err(not_found());
            }
            n
        }
        Ending::Others(false) => {
            return Err(Refusal::new(
                400,
                "send {\"others\": true} to sign out everywhere else",
            ));
        }
        Ending::Others(true) => {
            let this = person.session().unwrap_or_default();
            let results = db
                .batch(vec![
                    db.prepare(format!("DELETE FROM sessions WHERE id != ?2 AND {MINE}"))
                        .bind(&[id.clone(), this.into()])?,
                    db.prepare(format!("DELETE FROM cli_tokens WHERE {MINE}"))
                        .bind(&[id])?,
                ])
                .await?;
            results.iter().map(changed).sum()
        }
    };
    Ok(Response::from_json(&json!({ "ended": ended }))?)
}

/// How many rows a statement changed.
fn changed(result: &worker::D1Result) -> u64 {
    result
        .meta()
        .ok()
        .flatten()
        .and_then(|meta| meta.changes)
        .map_or(0, |n| n as u64)
}
