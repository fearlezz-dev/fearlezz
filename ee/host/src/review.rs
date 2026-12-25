//! A work's review, where the host is the authority: derived again on every event that can
//! change it (a run opening, a look arriving, done, a cancelled job, a verdict, an accept, a new
//! head, what GitHub said when the work was observed or a merge was asked of it), sent to the work's open pages when it
//! changed, and stored as what GitHub should show (`outbox.rs`), which the work room's alarm
//! sends right after: one check run per pull request head, `Fearlezz review`, and one comment on
//! the pull request.
//!
//! The check run says `queued` until a CI run of the head opens, `in_progress` while one runs,
//! `failure` when the proof failed (what it weakens fails it until an admin accepts it, and the
//! accept runs the proof job again, see `say.rs`), `cancelled` when a job of the head has no run
//! that said done, a planned leg never reached the host or the proof workflow ended with no run
//! of the head (the review names what a person or an agent runs again), `failure` too while an
//! open note says a picture needs change (its summary lists the notes), `action_required` while
//! a picture waits for a look, `failure` when no CI came because the pull request conflicts with
//! its base (as GitHub said when the work was observed, `reconcile.rs`), and `success` once
//! nothing waits. `action_required` needs no requested actions: it completes the check run (so a
//! required check blocks the merge), and GitHub sends people to its `details_url`, the work's
//! page, which is where they act.

use fearlezz_proof::asked::{Asked, Seen, Shown};
use fearlezz_proof::events::{RunCheck, WorkChange};
use fearlezz_proof::review::{self, Merging, Review, State};
use serde::Deserialize;
use worker::{D1Database, Env};

use crate::room::Pages;
use crate::work::{self, Event, Statement};
use crate::{Config, outbox};

/// The check run's name on GitHub.
pub const NAME: &str = "Fearlezz review";

#[derive(Deserialize)]
struct Row {
    repo: String,
    repository: String,
    branch: String,
    pull: Option<u64>,
    head: Option<String>,
    review: Option<String>,
    mergeable: Option<f64>,
    /// What its pull request's description says was asked, as `reconcile.rs` keeps it.
    asked: Option<String>,
    /// What was asked with where its parts stand, as pages last got it.
    asked_shown: Option<String>,
}

/// Derives the review of work `work` again, stores it and sends it to the work's pages when it
/// changed. Only the work's room calls it, while no other write to the work runs
/// (`work::apply`), so it reads the newest state; it never asks GitHub, which hears of the
/// review from what it owes there (`outbox::desire`), sent after on the room's alarm.
pub async fn refresh(env: &Env, pages: &Pages, work: &str) -> worker::Result<()> {
    let db = env.d1("DB")?;
    let Some(row) = row(&db, work).await? else {
        return Ok(());
    };
    let Some(head) = &row.head else { return Ok(()) };
    let of = work::of_head(&db, work, head).await?;
    let accept = accept(&db, work, head).await?;
    let mut review = review::review(
        head,
        &of.runs,
        &of.actions,
        &of.verdicts,
        &of.early,
        &of.notes,
        accept.as_ref(),
    );
    review.merging = merging(&db, &row, &review).await?;
    let text = serde_json::to_string(&review)?;
    // What the review asks GitHub to show, owed until GitHub confirms it.
    let mut statements = match row.pull {
        Some(pull) => {
            let of = outbox::Of {
                work,
                repo: &row.repo,
                repository: &row.repository,
                branch: &row.branch,
                pull,
            };
            outbox::desire(&db, &Config::from(env)?, &of, &review).await?
        }
        None => Vec::new(),
    };
    let asked = asked(&row, &of, &review)?;
    let shown = asked.as_ref().map(serde_json::to_string).transpose()?;
    let changed = row.review.as_deref() != Some(text.as_str()) || row.asked_shown != shown;
    if changed {
        statements.push(Statement::new(
            "UPDATE works SET review = ?2, asked_shown = ?3 WHERE id = ?1",
            [
                work.into(),
                text.into(),
                shown.map_or(serde_json::Value::Null, Into::into),
            ],
        ));
    }
    let event = changed.then(|| {
        Event::work(WorkChange::Review {
            review: Some(review),
            asked,
        })
    });
    work::commit(env, &db, pages, work, statements, event).await
}

/// What was asked of the work, with where each part stands on what the runs of the head `review`
/// is of showed, by the runs that count for it and the verdicts `review` holds. None without a
/// pull request whose description says it.
fn asked(row: &Row, of: &work::OfHead, review: &Review) -> worker::Result<Option<Shown>> {
    let Some(asked) = row.asked.as_deref() else {
        return Ok(None);
    };
    let runs = review::evidence(&review.head, &of.runs, &of.actions);
    let checks: Vec<&RunCheck> = runs.iter().flat_map(|r| &r.checks).collect();
    let seen = Seen {
        checks: &checks
            .iter()
            .filter_map(|c| c.entry.as_ref())
            .collect::<Vec<_>>(),
        looks: &checks
            .iter()
            .filter_map(|c| c.look.as_ref())
            .collect::<Vec<_>>(),
        pictures: &review.pictures,
        going: matches!(review.state, State::Ci | State::Running),
    };
    let asked = work::read::<Asked>(asked)?;
    Ok(Some(Shown::of(&asked, &review.head, &seen)))
}

/// Where merging the head `review` is of stands: nothing to say until it is approved and GitHub
/// says it merges, unless a merge was asked for that GitHub made or is still owed.
async fn merging(db: &D1Database, row: &Row, review: &Review) -> worker::Result<Option<Merging>> {
    let (State::Approved, Some(pull)) = (review.state, row.pull) else {
        return Ok(None);
    };
    let merge = outbox::merge_of(db, &row.repo, pull)
        .await?
        .filter(|m| m.head == review.head);
    let merges = row.mergeable == Some(1.0);
    Ok(match merge {
        Some(outbox::Merge { merged: true, .. }) => Some(Merging::Merged {}),
        Some(outbox::Merge {
            refused: Some(why), ..
        }) => merges.then_some(Merging::Refused { why }),
        Some(_) => Some(Merging::Asked {}),
        None => merges.then_some(Merging::Ready {}),
    })
}

async fn row(db: &D1Database, work: &str) -> worker::Result<Option<Row>> {
    db.prepare(
        "SELECT repo, repository, branch, pull, head, review, mergeable, asked_shown, \
         (SELECT asked FROM pulls WHERE pulls.repo = works.repo AND pulls.number = works.pull) AS asked \
         FROM works WHERE id = ?1",
    )
    .bind(&[work.into()])?
    .first(None)
    .await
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

/// The check run's status and conclusion for a review.
pub(crate) fn status(state: State) -> (&'static str, Option<&'static str>) {
    match state {
        State::Ci => ("queued", None),
        State::Running => ("in_progress", None),
        State::Failed | State::NeedsChange | State::Conflict => ("completed", Some("failure")),
        State::Cancelled => ("completed", Some("cancelled")),
        State::Waits => ("completed", Some("action_required")),
        State::Approved => ("completed", Some("success")),
    }
}
