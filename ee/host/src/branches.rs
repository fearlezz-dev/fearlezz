//! Whether each work's branch is still on GitHub, and its pull request still open. A deleted
//! branch closes its work as a closed pull request does: a work without a pull request (a spike)
//! has nothing else to close it, and nothing waits on it any more. The `delete` webhook has the
//! host ask GitHub at once; the schedule asks about each open work about once a day, for what
//! no webhook said (a delete before the app heard deletes, a delivery lost): a work with a pull
//! request is asked whether it is still open (GitHub closes one whose branch is deleted), any
//! other whether its branch is there. The branch needs the app's Contents read permission, the
//! pull request its Pull requests read. A run of the branch opens a deleted branch's work again
//! (`api::open`), and a pull request opened again its own (`webhook.rs`); a local run on a
//! branch still deleted is closed again by the next day's look.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use serde::Deserialize;
use worker::{Env, Result};

use crate::work::{Derive, Event, Statement, Write};
use crate::{Config, github, now, room};

/// How many works one schedule asks GitHub about, each a call to GitHub.
const SWEPT: u32 = 20;
/// How long GitHub's word on a branch or pull request, or its webhook's, holds before the
/// schedule asks again.
const AGAIN: f64 = 86_400.0;

/// A work whose branch or pull request is asked about.
#[derive(Deserialize)]
struct Asked {
    id: String,
    repo: String,
    branch: String,
    pull: Option<f64>,
}

/// The installation token of each repository, asked once per schedule or webhook.
type Tokens = HashMap<String, Option<String>>;

/// The `delete` webhook named the branch `branch` of `repo` (lowercased): GitHub is asked
/// whether it is gone, as webhooks come late and out of order, so a branch pushed again since
/// keeps its work open.
pub(crate) async fn deleted(env: &Env, config: &Config, repo: &str, branch: &str) -> Result<()> {
    let work: Option<Asked> = env
        .d1("DB")?
        .prepare(
            "SELECT id, repo, branch, pull FROM works WHERE repo = ?1 AND branch = ?2 AND gone IS NULL",
        )
        .bind(&[repo.into(), branch.into()])?
        .first(None)
        .await?;
    match work {
        Some(work) => look(env, config, &mut Tokens::new(), &work).await,
        None => Ok(()),
    }
}

/// The schedule's look: asks GitHub about the open works it has not asked about for a day,
/// those it never asked about first, and closes each whose pull request closed or, without one,
/// whose branch is gone. A head the `pull_request` webhook brought counts as asked then. Only a
/// work CI or a pull request made is asked about: a local run's branch may never have been
/// pushed. One whose pull request closed is closed already.
pub(crate) async fn sweep(env: &Env, config: &Config) -> Result<()> {
    let rows = env
        .d1("DB")?
        .prepare(
            "SELECT id, repo, branch, pull FROM works WHERE gone IS NULL AND head IS NOT NULL \
             AND NOT COALESCE((SELECT closed FROM pulls WHERE pulls.repo = works.repo AND pulls.number = works.pull), 0) \
             AND COALESCE(seen, head_at, 0) < ?1 \
             ORDER BY COALESCE(seen, 0), COALESCE(active, 0) DESC LIMIT ?2",
        )
        .bind(&[(now() as f64 - AGAIN).into(), SWEPT.into()])?
        .all()
        .await?
        .results::<Asked>()?;
    let mut tokens = Tokens::new();
    for work in rows {
        match work.pull {
            Some(pull) => look_pull(env, config, &mut tokens, &work, pull as u64).await?,
            None => look(env, config, &mut tokens, &work).await?,
        }
    }
    Ok(())
}

/// The installation token of `repo`, asked once per schedule or webhook; None when GitHub gives
/// none.
async fn token(config: &Config, tokens: &mut Tokens, repo: &str) -> Option<String> {
    match tokens.entry(repo.to_owned()) {
        Entry::Occupied(token) => token.get().clone(),
        Entry::Vacant(slot) => match github::installation_token(config, repo).await {
            Ok(token) => slot.insert(token).clone(),
            Err(error) => {
                worker::console_error!("no installation token for {repo}: {error}");
                slot.insert(None).clone()
            }
        },
    }
}

/// Marks `work` asked about at `asked`, so the schedule asks about the others first.
async fn seen(env: &Env, work: &Asked, asked: f64) -> Result<()> {
    env.d1("DB")?
        .prepare("UPDATE works SET seen = ?1 WHERE id = ?2")
        .bind(&[asked.into(), work.id.as_str().into()])?
        .run()
        .await?;
    Ok(())
}

/// Asks GitHub whether pull request `pull` of `work` is still open, and closes it as its
/// `closed` webhook would when it is not: that webhook may never have come. A work GitHub says
/// nothing of is asked again in a day, as one still open is.
async fn look_pull(
    env: &Env,
    config: &Config,
    tokens: &mut Tokens,
    work: &Asked,
    pull: u64,
) -> Result<()> {
    let asked = now() as f64;
    let open = match token(config, tokens, &work.repo).await {
        Some(token) => match github::pull(&token, config, &work.repo, pull).await {
            Ok(said) => said.map(|p| p.open),
            Err(error) => {
                worker::console_error!("GitHub said nothing of {}: {error}", work.repo);
                None
            }
        },
        None => None,
    };
    if open != Some(false) {
        return seen(env, work, asked).await;
    }
    let write = Write {
        statements: vec![
            // A webhook that brought a head after GitHub was asked (the pull request opened
            // again) said more than this answer, so it keeps the pull request open.
            Statement::new(
                "INSERT INTO pulls (repo, number, closed) SELECT ?1, ?2, 1 \
                 WHERE NOT EXISTS (SELECT 1 FROM works WHERE id = ?3 AND head_at >= ?4) \
                 ON CONFLICT (repo, number) DO UPDATE SET closed = 1",
                [
                    work.repo.as_str().into(),
                    (pull as f64).into(),
                    work.id.as_str().into(),
                    asked.into(),
                ],
            ),
            Statement::new(
                "UPDATE works SET seen = ?1 WHERE id = ?2",
                [asked.into(), work.id.as_str().into()],
            ),
        ],
        event: Some(Event::Closed),
        derive: Derive::No,
    };
    room::write(env, &work.id, &write).await
}

/// Asks GitHub whether the branch of `work` is there, and closes the work when it is gone. A
/// run of the branch that opened after GitHub was asked keeps it open. A work GitHub says
/// nothing of (not installed, the Contents permission not approved yet, a failure) is asked
/// again in a day, as one whose branch is there is, so the others get their turn.
async fn look(env: &Env, config: &Config, tokens: &mut Tokens, work: &Asked) -> Result<()> {
    let token = token(config, tokens, &work.repo).await;
    let asked = now() as f64;
    let there = match &token {
        Some(token) => github::branch_exists(config, &work.repo, &work.branch, token)
            .await
            .unwrap_or_else(|error| {
                worker::console_error!("GitHub said nothing of {}: {error}", work.repo);
                None
            }),
        None => None,
    };
    if there != Some(false) {
        return seen(env, work, asked).await;
    }
    // The closed event settles from D1, so pages hear the state the update left.
    let write = Write {
        statements: vec![Statement::new(
            "UPDATE works SET gone = ?1, seen = ?1 WHERE id = ?2 AND gone IS NULL \
             AND NOT EXISTS (SELECT 1 FROM runs WHERE work = ?2 AND opened > ?1)",
            [asked.into(), work.id.as_str().into()],
        )],
        event: Some(Event::Closed),
        derive: Derive::No,
    };
    room::write(env, &work.id, &write).await
}
