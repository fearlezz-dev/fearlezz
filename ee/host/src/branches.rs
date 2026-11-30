//! Whether each work's branch is still on GitHub. A deleted branch closes its work as a closed
//! pull request does: a work without a pull request (a spike) has nothing else to close it, and
//! nothing waits on it any more. The `delete` webhook says so as it happens; the schedule asks
//! GitHub about each open work's branch about once a day, for a branch deleted while no webhook
//! said so (before the app heard deletes, or a delivery lost). Both need the app's Contents
//! read permission. A run of the branch opens its work again (`api::open`).

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use serde::Deserialize;
use worker::{Env, Result};

use crate::work::{Derive, Event, Statement, Write};
use crate::{Config, github, now, room};

/// How many works one schedule asks GitHub about, each a call to GitHub.
const SWEPT: u32 = 20;
/// How long GitHub's word that a branch is there holds before the schedule asks again.
const AGAIN: f64 = 86_400.0;

/// Closes the work of the branch `branch` of `repo` (lowercased), which GitHub said is deleted.
pub(crate) async fn gone(env: &Env, repo: &str, branch: &str) -> Result<()> {
    let id: Option<String> = env
        .d1("DB")?
        .prepare("SELECT id FROM works WHERE repo = ?1 AND branch = ?2 AND gone IS NULL")
        .bind(&[repo.into(), branch.into()])?
        .first(Some("id"))
        .await?;
    let Some(id) = id else {
        return Ok(());
    };
    let write = Write {
        statements: vec![Statement::new(
            "UPDATE works SET gone = ?1 WHERE id = ?2",
            [(now() as f64).into(), id.as_str().into()],
        )],
        event: Some(Event::Closed),
        derive: Derive::No,
    };
    room::write(env, &id, &write).await
}

/// The schedule's look: asks GitHub about the branches of the open works it has not seen there
/// for a day, those it never asked about first, and closes each work whose branch is gone.
pub(crate) async fn sweep(env: &Env, config: &Config) -> Result<()> {
    #[derive(Deserialize)]
    struct Row {
        id: String,
        repo: String,
        branch: String,
    }
    let db = env.d1("DB")?;
    let rows = db
        .prepare(
            "SELECT id, repo, branch FROM works WHERE gone IS NULL AND COALESCE(seen, 0) < ?1 \
             ORDER BY COALESCE(seen, 0), COALESCE(active, 0) DESC LIMIT ?2",
        )
        .bind(&[(now() as f64 - AGAIN).into(), SWEPT.into()])?
        .all()
        .await?
        .results::<Row>()?;
    let mut tokens: HashMap<String, Option<String>> = HashMap::new();
    for row in rows {
        let token = match tokens.entry(row.repo.clone()) {
            Entry::Occupied(token) => token.get().clone(),
            Entry::Vacant(slot) => match github::installation_token(config, &row.repo).await {
                Ok(token) => slot.insert(token).clone(),
                Err(error) => {
                    worker::console_error!("no installation token for {}: {error}", row.repo);
                    slot.insert(None).clone()
                }
            },
        };
        let there = match &token {
            Some(token) => github::branch_exists(config, &row.repo, &row.branch, token)
                .await
                .unwrap_or_else(|error| {
                    worker::console_error!("GitHub said nothing of {}: {error}", row.repo);
                    None
                }),
            None => None,
        };
        if there == Some(false) {
            gone(env, &row.repo, &row.branch).await?;
        } else {
            // There, or GitHub does not say (not installed, the permission not approved yet):
            // asked again in a day, so the others get their turn.
            db.prepare("UPDATE works SET seen = ?1 WHERE id = ?2")
                .bind(&[(now() as f64).into(), row.id.as_str().into()])?
                .run()
                .await?;
        }
    }
    Ok(())
}
