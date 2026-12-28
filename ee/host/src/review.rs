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

use fearlezz_proof::events::WorkChange;
use fearlezz_proof::review::{self, Merging, Review, State};
use serde::Deserialize;
use worker::{D1Database, Env};

use crate::room::Pages;
use crate::work::{self, Event, Statement};
use crate::{Config, outbox, reconcile};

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
    /// Why the merge last asked for was withdrawn, until a person asks again.
    merge_withdrawn: Option<String>,
    /// Whether evidence could not be read when the review was last derived.
    unread: f64,
    closed: f64,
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
    let merge = match row.pull {
        Some(pull) => outbox::merge_of(&db, &row.repo, pull).await?,
        None => None,
    };
    let taken_back = take_back(work, &row, &review, merge.as_ref());
    review.merging = merging(&row, &review, merge.as_ref());
    review.merge_withdrawn = taken_back
        .why
        .or(row.merge_withdrawn)
        .filter(|_| row.closed == 0.0);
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
    statements.extend(taken_back.statements);
    if of.unread != (row.unread != 0.0) {
        statements.push(Statement::new(
            "UPDATE works SET unread = ?2 WHERE id = ?1",
            [work.into(), f64::from(u8::from(of.unread)).into()],
        ));
    }
    if of.unread {
        // A person is asked about a film that may need none, also where the review passed: what
        // passed before may not be what is there now. No yes on it is taken while its evidence
        // cannot be read, nor needed once it can, so the work is looked at again soon.
        statements.push(reconcile::again(work));
    }
    let changed = row.review.as_deref() != Some(text.as_str());
    if changed {
        statements.push(Statement::new(
            "UPDATE works SET review = ?2 WHERE id = ?1",
            [work.into(), text.into()],
        ));
    }
    let event = changed.then(|| {
        Event::work(WorkChange::Review {
            review: Some(review),
        })
    });
    work::commit(env, &db, pages, work, statements, event).await
}

/// Where merging the head `review` is of stands: nothing to say until it is approved and GitHub
/// says it merges, unless a merge was asked for that GitHub made or is still owed. Of a draft only
/// that it merged: GitHub merges none, so what was asked of it is withdrawn (`take_back`).
fn merging(row: &Row, review: &Review, merge: Option<&outbox::Merge>) -> Option<Merging> {
    if review.state != State::Approved || row.pull.is_none() {
        return None;
    }
    let merges = row.mergeable == Some(1.0);
    match merge.filter(|m| m.head == review.head) {
        Some(outbox::Merge { merged: true, .. }) => Some(Merging::Merged {}),
        _ if review.draft => None,
        Some(outbox::Merge {
            refused: Some(why), ..
        }) => merges.then(|| Merging::Refused { why: why.clone() }),
        Some(_) => Some(Merging::Asked {}),
        None => merges.then_some(Merging::Ready {}),
    }
}

/// What taking back a merge writes, and why it was, when one still owed was.
#[derive(Default)]
struct TakenBack {
    statements: Vec<Statement>,
    why: Option<String>,
}

/// Takes back the merge asked of the pull request of `row` when the yes it was given no longer
/// stands: `review` is of another head, does not pass, or is of a draft. It says why, since whoever
/// asked waits for it, and a person asks again once it is ready. A draft lets go of an old refusal
/// too, with nothing to say: nobody waits for that. One GitHub made stays.
fn take_back(work: &str, row: &Row, review: &Review, merge: Option<&outbox::Merge>) -> TakenBack {
    let (Some(pull), Some(merge)) = (row.pull, merge.filter(|m| !m.merged)) else {
        return TakenBack::default();
    };
    let moved = merge.head != review.head;
    if !moved && review.state == State::Approved && !review.draft {
        return TakenBack::default();
    }
    let owed = merge.refused.is_none();
    if !owed && !review.draft {
        return TakenBack::default();
    }
    let mut taken = TakenBack {
        statements: vec![outbox::withdraw_merge(&row.repo, pull)],
        why: None,
    };
    if owed {
        let since = if review.draft {
            "it is a draft".to_owned()
        } else if moved {
            format!("a newer push replaced it. {}", review.title())
        } else {
            review.title()
        };
        let why = format!(
            "The merge asked for at {} was withdrawn: {since}. Once it is ready to merge, ask again.",
            fearlezz_proof::short(&merge.head)
        );
        taken.statements.push(Statement::new(
            "UPDATE works SET merge_withdrawn = ?2 WHERE id = ?1",
            [work.into(), why.as_str().into()],
        ));
        taken.why = Some(why);
    }
    taken
}

async fn row(db: &D1Database, work: &str) -> worker::Result<Option<Row>> {
    db.prepare(format!(
        "SELECT repo, repository, branch, pull, head, review, mergeable, merge_withdrawn, unread, {} \
         FROM works WHERE id = ?1",
        work::closed_column("works")
    ))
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
