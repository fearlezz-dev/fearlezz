//! Merging a pull request from its work's page: a person with write access presses merge on a
//! head that is proven, looked at, no draft and, as GitHub says, merges. The host keeps the merge
//! as owed GitHub (`outbox::merge`) and its room usually asks GitHub where the work stands before
//! it sends it. GitHub, with its own rules for the branch, has the last word: it refuses a draft the
//! host did not hear of. The review says how far it is (`Review::merging`).

use fearlezz_proof::review::{Merging, Review};
use serde::Deserialize;
use serde_json::json;
use worker::{D1Database, Env, Request, Response};

use crate::access::{self, Action, Viewer};
use crate::work::{self, Derive, Statement, Write, read};
use crate::{Answer, Config, Refusal, not_found, now, outbox, room, say};

/// A work as merging it reads it.
#[derive(Deserialize)]
struct Row {
    repo: String,
    repository: String,
    branch: String,
    pull: Option<f64>,
    pull_title: Option<String>,
    head: Option<String>,
    review: Option<String>,
    closed: f64,
}

/// `POST /api/v2/runs/<run>/merge`: a person with write access merges the pull request at the
/// head CI run `run` proved. `202` once the merge is owed GitHub, also when it already was; `409`
/// saying why when that head may not be merged now.
pub(crate) async fn merge(req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let person = access::speaker(&req, env, config, "merge a pull request").await?;
    let db = env.d1("DB")?;
    let viewer = Viewer::Person(&person);
    let run = say::run(env, config, &db, viewer, id).await?;
    say::reviewed(&run, "a pull request is merged")?;
    access::can(env, config, viewer, Action::Merge, &run.repository).await?;
    let row = row(&db, &run.work).await?.ok_or_else(not_found)?;
    let Some(pull) = row.pull else {
        return Err(Refusal::new(409, "this work has no pull request to merge"));
    };
    if row.closed != 0.0 {
        return Err(Refusal::new(409, "its pull request is already closed"));
    }
    let head = row.head.as_deref().unwrap_or_default();
    if head != run.head {
        return Err(Refusal::new(
            409,
            "the branch moved since this proof: its newest commit waits for its own",
        ));
    }
    let review = row.review.as_deref().map(read::<Review>).transpose()?;
    let review = review.filter(|r| r.head == head);
    let draft = review.as_ref().is_some_and(|r| r.draft);
    match review.and_then(|r| r.merging) {
        Some(Merging::Asked {}) => {}
        Some(Merging::Ready {} | Merging::Refused { .. }) => {
            let of = outbox::Of {
                work: &run.work,
                repo: &row.repo,
                repository: &row.repository,
                branch: &row.branch,
                pull: pull as u64,
            };
            let title = row.pull_title.as_deref().unwrap_or_default();
            let write = Write {
                statements: vec![
                    outbox::merge(&of, head, title).await?,
                    // What became of the one before is no news any more.
                    Statement::new(
                        "UPDATE works SET merge_withdrawn = NULL WHERE id = ?1",
                        [run.work.as_str().into()],
                    ),
                ],
                event: None,
                // The review says the merge is asked, and the room sends it right after.
                derive: Derive::Review,
                // Due at once, so its room usually observes it before it sends: one that became a
                // draft unheard is then withdrawn, and GitHub refuses it otherwise.
                wake: Some(now() as f64),
            };
            room::write(env, &run.work, &write).await?;
            // GitHub names the app as who merged, so who asked is said here.
            worker::console_log!(
                "{} asked to merge pull request {pull} of {} at {head}",
                person.login,
                run.repository
            );
        }
        Some(Merging::Merged {}) => {
            return Err(Refusal::new(409, "it is already merged"));
        }
        None if draft => {
            return Err(Refusal::new(
                409,
                "it is still a draft: mark it ready for review on GitHub first",
            ));
        }
        None => {
            return Err(Refusal::new(
                409,
                "it is not ready to merge: its proof has to pass, its pictures have to look right, \
                 and GitHub has to say it merges",
            ));
        }
    }
    Ok(Response::from_json(&json!({}))?.with_status(202))
}

async fn row(db: &D1Database, work: &str) -> worker::Result<Option<Row>> {
    db.prepare(format!(
        "SELECT repo, repository, branch, pull, pull_title, head, review, {} FROM works WHERE id = ?1",
        work::closed_column("works")
    ))
    .bind(&[work.into()])?
    .first(None)
    .await
}
