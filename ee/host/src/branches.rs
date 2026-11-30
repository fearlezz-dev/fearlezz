//! Whether each work's branch is still on GitHub. A deleted branch closes its work as a closed
//! pull request does: a work without a pull request (a spike) has nothing else to close it, and
//! nothing waits on it any more. The `delete` webhook has the host ask GitHub at once; the
//! schedule asks about each open work's branch about once a day, for a branch deleted while no
//! webhook said so (before the app heard deletes, or a delivery lost). Both need the app's
//! Contents read permission. A run of the branch opens its work again (`api::open`); a local
//! run on a branch still deleted is closed again by the next day's look.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use serde::Deserialize;
use worker::{Env, Result};

use crate::work::{Derive, Event, Statement, Write};
use crate::{Config, github, now, room};

/// How many works one schedule asks GitHub about, each a call to GitHub.
const SWEPT: u32 = 20;
/// How long GitHub's word on a branch holds before the schedule asks again.
const AGAIN: f64 = 86_400.0;

/// A work whose branch is asked about.
#[derive(Deserialize)]
struct Asked {
    id: String,
    repo: String,
    branch: String,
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
            "SELECT id, repo, branch FROM works WHERE repo = ?1 AND branch = ?2 AND gone IS NULL",
        )
        .bind(&[repo.into(), branch.into()])?
        .first(None)
        .await?;
    match work {
        Some(work) => look(env, config, &mut Tokens::new(), &work).await,
        None => Ok(()),
    }
}

/// The schedule's look: asks GitHub about the branches of the open works it has not asked about
/// for a day, those it never asked about first, and closes each work whose branch is gone. Only
/// a work CI or a pull request made is asked about: a local run's branch may never have been
/// pushed. One whose pull request closed is closed already.
pub(crate) async fn sweep(env: &Env, config: &Config) -> Result<()> {
    let rows = env
        .d1("DB")?
        .prepare(
            "SELECT id, repo, branch FROM works WHERE gone IS NULL AND head IS NOT NULL \
             AND NOT COALESCE((SELECT closed FROM pulls WHERE pulls.repo = works.repo AND pulls.number = works.pull), 0) \
             AND COALESCE(seen, 0) < ?1 \
             ORDER BY COALESCE(seen, 0), COALESCE(active, 0) DESC LIMIT ?2",
        )
        .bind(&[(now() as f64 - AGAIN).into(), SWEPT.into()])?
        .all()
        .await?
        .results::<Asked>()?;
    let mut tokens = Tokens::new();
    for work in rows {
        look(env, config, &mut tokens, &work).await?;
    }
    Ok(())
}

/// Asks GitHub whether the branch of `work` is there, and closes the work when it is gone. A
/// run of the branch that opened after GitHub was asked keeps it open. A work GitHub says
/// nothing of (not installed, the Contents permission not approved yet, a failure) is asked
/// again in a day, as one whose branch is there is, so the others get their turn.
async fn look(env: &Env, config: &Config, tokens: &mut Tokens, work: &Asked) -> Result<()> {
    let token = match tokens.entry(work.repo.clone()) {
        Entry::Occupied(token) => token.get().clone(),
        Entry::Vacant(slot) => match github::installation_token(config, &work.repo).await {
            Ok(token) => slot.insert(token).clone(),
            Err(error) => {
                worker::console_error!("no installation token for {}: {error}", work.repo);
                slot.insert(None).clone()
            }
        },
    };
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
        env.d1("DB")?
            .prepare("UPDATE works SET seen = ?1 WHERE id = ?2")
            .bind(&[asked.into(), work.id.as_str().into()])?
            .run()
            .await?;
        return Ok(());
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
