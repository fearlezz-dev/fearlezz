//! A work's review, where the host is the authority: derived again on every event that can
//! change it (a run opening, a look arriving, done, a cancelled job, a verdict, an accept, a new
//! head), sent to the work's open pages when it changed, and written to GitHub as the app, by
//! the work room's alarm right after: one check run per pull request head, `Fearlezz review`,
//! and one comment on the pull request.
//!
//! The check run says `queued` until a CI run of the head opens, `in_progress` while one runs,
//! `failure` when the proof failed (what it weakens fails it until an admin accepts it, and the
//! accept runs the proof job again, see `say.rs`), `cancelled` when a job of the head has no run
//! that said done, a planned leg never reached the host or the proof workflow ended with no run
//! of the head (the review names what a person or an agent runs again), `failure` too while an open note says a picture needs change (its summary lists the notes),
//! `action_required` while a picture waits for a look, `failure` when no CI came because the
//! pull request conflicts with its base (`ask_conflicts`, on the schedule), and `success` once
//! nothing waits. `action_required` needs no requested actions: it
//! completes the check run (so a required check blocks the merge), and GitHub sends people to
//! its `details_url`, the work's page, which is where they act.

use fearlezz_proof::events::WorkChange;
use fearlezz_proof::review::{self, Review, State};
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use worker::{D1Database, Env, Method};

use crate::room::{self, Pages};
use crate::work::{self, Derive, Event, Statement, Write};
use crate::{Config, github, now};

/// The check run's name on GitHub.
pub const NAME: &str = "Fearlezz review";

#[derive(Deserialize)]
struct Row {
    repo: String,
    repository: String,
    branch: String,
    pull: Option<f64>,
    head: Option<String>,
    review: Option<String>,
}

/// Derives the review of work `work` again, stores it and sends it to the work's pages when it
/// changed. Only the work's room calls it, while no other write to the work runs
/// (`work::apply`), so it reads the newest state; it never asks GitHub, which hears of the
/// review from `publish`.
pub async fn refresh(env: &Env, pages: &Pages, work: &str) -> worker::Result<()> {
    let db = env.d1("DB")?;
    let Some(row) = row(&db, work).await? else {
        return Ok(());
    };
    let Some(head) = &row.head else { return Ok(()) };
    let of = work::of_head(&db, work, head).await?;
    let accept = accept(&db, work, head).await?;
    let review = review::review(
        head,
        &of.runs,
        &of.actions,
        &of.verdicts,
        &of.notes,
        accept.as_ref(),
    );
    let text = serde_json::to_string(&review)?;
    if row.review.as_deref() != Some(text.as_str()) {
        let change = WorkChange::Review {
            review: Some(review.clone()),
        };
        work::commit(
            env,
            &db,
            pages,
            work,
            vec![Statement::new(
                "UPDATE works SET review = ?2 WHERE id = ?1",
                [work.into(), text.into()],
            )],
            Some(Event::work(change)),
        )
        .await?;
    }
    Ok(())
}

async fn row(db: &D1Database, work: &str) -> worker::Result<Option<Row>> {
    db.prepare("SELECT repo, repository, branch, pull, head, review FROM works WHERE id = ?1")
        .bind(&[work.into()])?
        .first(None)
        .await
}

/// Writes the review of work `work` last stored to its pull request on GitHub. `first_run` is
/// said once a CI run opened, which creates the pull request's comment when it has none;
/// otherwise it only edits it. Only the work room's alarm calls it, which never runs twice at
/// once and runs again after every write that can move the review, so two never write one
/// comment or check run twice and GitHub ends with the newest review. A failure that may pass
/// later is the room's to try again: the write that moved the review is in, and nothing
/// unchanged is written twice.
pub(crate) async fn publish(env: &Env, work: &str, first_run: bool) -> Result<(), Unpublished> {
    let db = env.d1("DB")?;
    let Some(row) = row(&db, work).await? else {
        return Ok(());
    };
    let (Some(pull), Some(review)) = (row.pull, &row.review) else {
        return Ok(());
    };
    let review: Review = serde_json::from_str(review).map_err(|e| Unpublished::never(e.into()))?;
    let config = Config::from(env).map_err(Unpublished::never)?;
    write(&db, &config, &row, pull as u64, &review, first_run).await
}

/// Why a review did not reach GitHub, and whether trying the same publish again may pass:
/// D1, GitHub not answering, failing or limiting the rate may; a review that does not read,
/// an app no longer installed or a write GitHub refused never does.
pub(crate) struct Unpublished {
    pub(crate) error: worker::Error,
    pub(crate) passing: bool,
}

impl Unpublished {
    fn never(error: worker::Error) -> Unpublished {
        Unpublished {
            error,
            passing: false,
        }
    }
}

impl From<worker::Error> for Unpublished {
    fn from(error: worker::Error) -> Unpublished {
        Unpublished {
            error,
            passing: true,
        }
    }
}

impl From<github::Unwritten> for Unpublished {
    fn from(unwritten: github::Unwritten) -> Unpublished {
        Unpublished {
            passing: unwritten.passing(),
            error: unwritten.error,
        }
    }
}

/// The accept of a head's weakenings, if an admin gave one.
pub async fn accept(
    db: &D1Database,
    work: &str,
    head: &str,
) -> worker::Result<Option<review::Accept>> {
    #[derive(Deserialize)]
    struct AcceptRow {
        weakened: String,
        login: String,
        at: f64,
    }
    let row: Option<AcceptRow> = db
        .prepare("SELECT weakened, login, at FROM accepts WHERE work = ?1 AND head = ?2")
        .bind(&[work.into(), head.into()])?
        .first(None)
        .await?;
    row.map(|r| {
        Ok(review::Accept {
            head: head.to_owned(),
            weakened: serde_json::from_str(&r.weakened)?,
            by: r.login,
            at: r.at,
        })
    })
    .transpose()
}

/// What the app last wrote on a pull request.
#[derive(Deserialize)]
struct PullRow {
    head: Option<String>,
    check_run: Option<f64>,
    sent: Option<String>,
    comment: Option<f64>,
    comment_body: Option<String>,
    closed: f64,
}

/// The check run's status and conclusion for a review.
fn status(state: State) -> (&'static str, Option<&'static str>) {
    match state {
        State::Ci => ("queued", None),
        State::Running => ("in_progress", None),
        State::Failed | State::NeedsChange | State::Conflict => ("completed", Some("failure")),
        State::Cancelled => ("completed", Some("cancelled")),
        State::Waits => ("completed", Some("action_required")),
        State::Approved => ("completed", Some("success")),
    }
}

/// Writes the review to its pull request as the app: the head's check run, created when the
/// head has none or a completed one would go back to running, updated otherwise; and the
/// comment, created only by a run's first word or by a conflict, which no run follows. Once the
/// pull request is closed only its head's check run is still updated. Nothing unchanged is
/// written again.
async fn write(
    db: &D1Database,
    config: &Config,
    row: &Row,
    pull: u64,
    review: &Review,
    first_run: bool,
) -> Result<(), Unpublished> {
    let number = (pull as f64).into();
    let repo: JsValue = row.repo.as_str().into();
    db.prepare("INSERT OR IGNORE INTO pulls (repo, number) VALUES (?1, ?2)")
        .bind(&[repo.clone(), JsValue::clone(&number)])?
        .run()
        .await?;
    let Some(last) = db
        .prepare("SELECT head, check_run, sent, comment, comment_body, closed FROM pulls WHERE repo = ?1 AND number = ?2")
        .bind(&[repo.clone(), JsValue::clone(&number)])?
        .first::<PullRow>(None)
        .await?
    else {
        return Ok(());
    };
    // A pull request merged or closed while CI still proves its head gets that head's check run
    // finished, so nothing waits on it, but no new check run and no comment.
    let closed = last.closed != 0.0;
    let page = work::page_url(config, &row.repository, &row.branch, Some(pull));
    let (status, conclusion) = status(review.state);
    let mut check = json!({
        "name": NAME,
        "details_url": page,
        "status": status,
        "output": {"title": review.title(), "summary": review.summary()},
    });
    if let Some(conclusion) = conclusion {
        check["conclusion"] = json!(conclusion);
    }
    let sent = check.to_string();
    let same_head = last.head.as_deref() == Some(review.head.as_str());
    let check_write = match (same_head, last.check_run) {
        (true, Some(_)) if last.sent.as_deref() == Some(sent.as_str()) => None,
        // GitHub keeps a completed check run completed: running again is a new one.
        (true, Some(id)) if !(was_completed(last.sent.as_deref()) && conclusion.is_none()) => {
            Some((
                Method::Patch,
                format!("/repos/{}/check-runs/{}", row.repository, id as u64),
            ))
        }
        _ if closed => None,
        _ => Some((
            Method::Post,
            format!("/repos/{}/check-runs", row.repository),
        )),
    };
    let preview = review
        .preview
        .as_ref()
        .map(|url| format!(" Preview: {url}"))
        .unwrap_or_default();
    let body = format!(
        "**{NAME}**: {}. See [the work's page]({page}).{preview}",
        review.title()
    );
    let comment_write = match last.comment {
        _ if closed => None,
        Some(_) if last.comment_body.as_deref() == Some(body.as_str()) => None,
        Some(id) => Some((
            Method::Patch,
            format!("/repos/{}/issues/comments/{}", row.repository, id as u64),
        )),
        None if first_run || review.state == State::Conflict => Some((
            Method::Post,
            format!("/repos/{}/issues/{pull}/comments", row.repository),
        )),
        None => None,
    };
    if check_write.is_none() && comment_write.is_none() {
        return Ok(());
    }
    let Some(token) = github::installation_token(config, &row.repository).await? else {
        return Err(Unpublished::never(worker::Error::RustError(
            "the app is not installed".into(),
        )));
    };
    if let Some((method, path)) = check_write {
        let mut payload = check.clone();
        if method == Method::Post {
            payload["head_sha"] = json!(review.head);
        }
        let id = github::write(&token, config, method, &path, &payload).await?;
        db.prepare(
            "UPDATE pulls SET head = ?3, check_run = ?4, sent = ?5 WHERE repo = ?1 AND number = ?2",
        )
        .bind(&[
            repo.clone(),
            JsValue::clone(&number),
            review.head.as_str().into(),
            (id as f64).into(),
            sent.as_str().into(),
        ])?
        .run()
        .await?;
    }
    if let Some((method, path)) = comment_write {
        let id = github::write(&token, config, method, &path, &json!({"body": body})).await?;
        db.prepare(
            "UPDATE pulls SET comment = ?3, comment_body = ?4 WHERE repo = ?1 AND number = ?2",
        )
        .bind(&[repo, number, (id as f64).into(), body.as_str().into()])?
        .run()
        .await?;
    }
    Ok(())
}

/// Whether the check run body last sent completed it.
fn was_completed(sent: Option<&str>) -> bool {
    sent.and_then(|s| serde_json::from_str::<Value>(s).ok())
        .is_some_and(|v| v["status"] == "completed")
}

/// How long a pull request's head waits for its CI before the schedule asks GitHub whether it
/// conflicts with its base.
const QUIET_SECONDS: i64 = 600;

/// How long the schedule keeps asking about a head GitHub has not answered for: a day, after
/// which the head waits for CI as before.
const ASKED_FOR_SECONDS: i64 = 86_400;

/// How many pull requests one run of the schedule asks GitHub about, newest head first, so a
/// run's calls to GitHub stay bounded and a head GitHub keeps not answering never holds a newer
/// one back; the rest wait for the next run.
const ASKED_PER_RUN: f64 = 5.0;

/// Asks GitHub, as the app, whether each open pull request whose head has had no CI run and no
/// workflow attempt since its webhook brought it ten minutes ago merges into its base. GitHub
/// runs no `pull_request` workflow for one that conflicts, so nothing else would end its wait:
/// its review then says the conflict. What GitHub says is kept for the head, so it is asked
/// once: a pull request that merges, that names another head (its own webhook brings that one)
/// or that GitHub or the app no longer knows has nothing to say. While GitHub still computes it
/// (`mergeable` null), or the call fails, it is asked again on the next run. A failure is
/// logged per pull request, so one never holds the others.
pub(crate) async fn ask_conflicts(env: &Env) -> worker::Result<()> {
    #[derive(Deserialize)]
    struct Quiet {
        id: String,
        repository: String,
        pull: f64,
        head: String,
    }
    let db = env.d1("DB")?;
    let now = now();
    let quiet = db
        .prepare(
            "SELECT w.id, w.repository, w.pull, w.head FROM works w \
             JOIN pulls p ON p.repo = w.repo AND p.number = w.pull \
             WHERE w.mergeable IS NULL AND w.head_at < ?1 AND w.head_at > ?2 AND p.closed = 0 \
             AND NOT EXISTS (SELECT 1 FROM runs r WHERE r.work = w.id AND r.head = w.head \
               AND json_extract(r.source, '$.kind') = 'ci') \
             AND NOT EXISTS (SELECT 1 FROM attempts a WHERE a.repo = w.repo AND a.head = w.head) \
             ORDER BY w.head_at DESC LIMIT ?3",
        )
        .bind(&[
            ((now - QUIET_SECONDS) as f64).into(),
            ((now - ASKED_FOR_SECONDS) as f64).into(),
            ASKED_PER_RUN.into(),
        ])?
        .all()
        .await?
        .results::<Quiet>()?;
    if quiet.is_empty() {
        return Ok(());
    }
    let config = Config::from(env)?;
    // One installation token per repository for the whole run.
    let mut tokens: Vec<(String, Option<String>)> = Vec::new();
    for pull in quiet {
        let asked = async {
            let token = match tokens.iter().find(|(r, _)| *r == pull.repository) {
                Some((_, token)) => token.clone(),
                None => {
                    let token = github::installation_token(&config, &pull.repository).await?;
                    tokens.push((pull.repository.clone(), token.clone()));
                    token
                }
            };
            let said = match token {
                Some(token) => {
                    github::pull(&token, &config, &pull.repository, pull.pull as u64).await?
                }
                None => None,
            };
            // A conflict of this head, or nothing to say of it; None to ask again.
            let conflict = match said {
                Some(m) if m.head != pull.head => Some(None),
                Some(m) => match m.mergeable {
                    Some(false) => Some(Some(m.base)),
                    Some(true) => Some(None),
                    None => None,
                },
                None => Some(None),
            };
            let Some(conflict) = conflict else {
                return Ok(());
            };
            let write = Write {
                derive: if conflict.is_some() {
                    Derive::Review
                } else {
                    Derive::No
                },
                statements: vec![Statement::new(
                    "UPDATE works SET mergeable = ?3, base = ?4 WHERE id = ?1 AND head = ?2",
                    [
                        pull.id.as_str().into(),
                        pull.head.as_str().into(),
                        if conflict.is_some() { 0.0 } else { 1.0 }.into(),
                        conflict.map_or(Value::Null, Into::into),
                    ],
                )],
                event: None,
            };
            room::write(env, &pull.id, &write).await
        };
        if let Err(error) = asked.await {
            worker::console_error!(
                "whether pull request {} of {} merges was not asked: {error}",
                pull.pull,
                pull.repository
            );
        }
    }
    Ok(())
}

/// How long the host goes without hearing where an attempt not completed stands before the
/// schedule asks GitHub, and between two asks of one: a little under the schedule's ten
/// minutes, so each run takes what went quiet since the one before.
const UNHEARD_SECONDS: i64 = 540;

/// How many attempts one run of the schedule asks GitHub about, least recently heard first, so
/// a run's calls to GitHub stay bounded and none is passed over for long.
const ATTEMPTS_PER_RUN: f64 = 5.0;

/// Asks GitHub, as the app, where each attempt of a proof workflow stands that the host has not
/// heard end for ten minutes, of the head of a work still open. GitHub does not resend a
/// `workflow_run` delivery the host missed, and an attempt it never heard end keeps its head's
/// review waiting. One waiting for a person to approve it is not asked about, since a person
/// moves it, nor is one a newer attempt of its workflow run replaced, since that ended it. What
/// GitHub says is kept as the webhook keeps it (`github::stands`), and when that ends the
/// attempt the review is derived again. A failure is logged, and the attempt counts as heard
/// all the same, so one GitHub keeps refusing never holds the others.
pub(crate) async fn ask_attempts(env: &Env) -> worker::Result<()> {
    #[derive(Deserialize)]
    struct Unheard {
        work: String,
        repo: String,
        repository: String,
        workflow_run: f64,
        run_attempt: f64,
        status: String,
    }
    let db = env.d1("DB")?;
    let now = now();
    let unheard = db
        .prepare(
            "SELECT w.id AS work, a.repo, w.repository, a.workflow_run, a.run_attempt, a.status \
             FROM attempts a JOIN works w ON w.repo = a.repo AND w.head = a.head \
             WHERE a.status NOT IN ('completed', 'action_required') \
             AND (a.heard IS NULL OR a.heard < ?1) AND w.gone IS NULL \
             AND NOT EXISTS (SELECT 1 FROM attempts n WHERE n.repo = a.repo \
               AND n.workflow_run = a.workflow_run AND n.run_attempt > a.run_attempt) \
             AND NOT EXISTS (SELECT 1 FROM pulls p \
               WHERE p.repo = w.repo AND p.number = w.pull AND p.closed = 1) \
             ORDER BY a.heard LIMIT ?2",
        )
        .bind(&[
            ((now - UNHEARD_SECONDS) as f64).into(),
            ATTEMPTS_PER_RUN.into(),
        ])?
        .all()
        .await?
        .results::<Unheard>()?;
    if unheard.is_empty() {
        return Ok(());
    }
    let config = Config::from(env)?;
    // One installation token per repository for the whole run.
    let mut tokens: Vec<(String, Option<String>)> = Vec::new();
    for attempt in unheard {
        let (run, number) = (attempt.workflow_run as u64, attempt.run_attempt as u32);
        let asked = async {
            let token = match tokens.iter().find(|(r, _)| *r == attempt.repository) {
                Some((_, token)) => token.clone(),
                None => {
                    let token = github::installation_token(&config, &attempt.repository).await?;
                    tokens.push((attempt.repository.clone(), token.clone()));
                    token
                }
            };
            // Without the app GitHub tells nothing: it is asked again once quiet again.
            match token {
                Some(token) => {
                    github::attempt(&token, &config, &attempt.repository, run, number).await
                }
                None => Ok(attempt.status.clone()),
            }
        };
        let status = match asked.await {
            Ok(status) => status,
            Err(error) => {
                worker::console_error!(
                    "attempt {number} of workflow run {run} of {} was not asked: {error}",
                    attempt.repository
                );
                attempt.status.clone()
            }
        };
        let kept = async {
            let write = Write {
                derive: if status == "completed" {
                    Derive::Review
                } else {
                    Derive::No
                },
                statements: vec![Statement::new(
                    "UPDATE attempts SET status = ?4, heard = ?5 \
                     WHERE repo = ?1 AND workflow_run = ?2 AND run_attempt = ?3 \
                     AND status != 'completed'",
                    [
                        attempt.repo.as_str().into(),
                        attempt.workflow_run.into(),
                        attempt.run_attempt.into(),
                        status.into(),
                        (now as f64).into(),
                    ],
                )],
                event: None,
            };
            room::write(env, &attempt.work, &write).await
        };
        if let Err(error) = kept.await {
            worker::console_error!(
                "what GitHub said of attempt {number} of workflow run {run} of {} was not kept: \
                 {error}",
                attempt.repository
            );
        }
    }
    Ok(())
}
