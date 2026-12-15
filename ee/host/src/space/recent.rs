//! Recent (`GET /api/track/v1/recent`): the person's efforts of the last 7 or 30 days as lines
//! with stations (`fearlezz_track::Recent`). The space answers what it keeps of the window; the
//! works its sessions are on are read beside it from the host's database, as `worked.rs` reads
//! them, and only those the person may read give stations.

use std::collections::{BTreeMap, BTreeSet};

use fearlezz_track::{Attachment, DAY_MS, Effort, RecentFacts, Session, Wait, WorkFacts};
use serde::{Deserialize, Serialize};
use worker::{Env, Method};

use crate::access::{self, Action, Person, Viewer};
use crate::{Answer, Config, Refusal};

/// The windows Recent shows, in days.
pub(crate) const WINDOWS: [u32; 2] = [7, 30];

/// What the space answers the worker for Recent: what it keeps of the window.
#[derive(Serialize, Deserialize)]
pub(crate) struct Kept {
    pub now: i64,
    pub efforts: Vec<Effort>,
    pub attachments: Vec<Attachment>,
    /// The attached sessions heard in the window, where they stand now.
    pub sessions: Vec<Session>,
    /// The waits that opened in the window, open or closed.
    pub waits: Vec<Wait>,
    /// The merges the space saw in the window: repository, branch and when.
    pub merged: Vec<(String, String, i64)>,
}

/// `GET /api/track/v1/recent?days=7|30`: Recent of the person whose browser session the request
/// holds; `400` for another window, `401` without a session.
pub(crate) async fn recent(req: &worker::Request, env: &Env, config: &Config) -> Answer {
    let days = super::number(req, "days")
        .and_then(|d| u32::try_from(d).ok())
        .filter(|d| WINDOWS.contains(d))
        .ok_or_else(|| Refusal::new(400, "Recent shows days=7 or days=30"))?;
    let person = super::signed_in(req, env).await?;
    let path = format!("/recent?days={days}");
    let (status, text) = super::asked(env, config, &person, Method::Get, &path, None).await?;
    if status != 200 {
        return super::answered(status, text);
    }
    let kept: Kept = serde_json::from_str(&text)
        .map_err(|e| worker::Error::RustError(format!("the space's recent: {e}")))?;
    let after = kept.now - i64::from(days) * DAY_MS;
    let works = works(env, config, &person, &kept, after).await?;
    let recent = RecentFacts {
        efforts: &kept.efforts,
        attachments: &kept.attachments,
        sessions: &kept.sessions,
        waits: &kept.waits,
        works: &works,
    }
    .recent(kept.now, days);
    super::answered(
        200,
        serde_json::to_string(&recent).map_err(|e| worker::Error::RustError(e.to_string()))?,
    )
}

/// The works `kept`'s sessions are on that `person` may read, each with its pull request, its
/// passes after `after` and its merge as the space saw it.
async fn works(
    env: &Env,
    config: &Config,
    person: &Person,
    kept: &Kept,
    after: i64,
) -> Result<Vec<WorkFacts>, Refusal> {
    #[derive(Deserialize)]
    struct Found {
        repository: String,
        branch: String,
        pull: Option<f64>,
        opened: Option<f64>,
        passed: Option<String>,
    }
    let places: BTreeSet<(String, String)> =
        kept.sessions.iter().filter_map(super::place).collect();
    let merged: BTreeMap<(String, String), i64> = kept
        .merged
        .iter()
        .map(|(repository, branch, at)| ((repository.to_lowercase(), branch.clone()), *at))
        .collect();
    let db = env.d1("DB")?;
    let mut reads: BTreeMap<String, bool> = BTreeMap::new();
    let mut works = Vec::new();
    // Seconds, as the database keeps a run's times.
    let since = after as f64 / 1000.0;
    for (repo, branch) in places {
        let found: Option<Found> = db
            .prepare(
                "SELECT w.repository, w.branch, w.pull, \
                 (SELECT MIN(opened) FROM runs WHERE work = w.id AND event = 'pull_request') AS opened, \
                 (SELECT json_group_array(r.touched) FROM runs r WHERE r.work = w.id AND r.state = 'done' \
                    AND r.touched > ?3 \
                    AND NOT EXISTS (SELECT 1 FROM checks c WHERE c.run = r.id \
                                      AND json_extract(c.entry, '$.outcome') = 'failed')) AS passed \
                 FROM works w WHERE w.repo = ?1 AND w.branch = ?2",
            )
            .bind(&[repo.as_str().into(), branch.as_str().into(), since.into()])?
            .first(None)
            .await?;
        let Some(found) = found else {
            continue;
        };
        if !reads.contains_key(&repo) {
            let read = Action::Read { work: None };
            let may = access::can(env, config, Viewer::Person(person), read, &repo)
                .await
                .is_ok();
            reads.insert(repo.clone(), may);
        }
        if reads.get(&repo) != Some(&true) {
            continue;
        }
        let passed: Vec<f64> = found
            .passed
            .as_deref()
            .and_then(|p| serde_json::from_str(p).ok())
            .unwrap_or_default();
        works.push(WorkFacts {
            merged: merged.get(&(repo.clone(), found.branch.clone())).copied(),
            repository: found.repository,
            branch: found.branch,
            pull: found.pull.map(|p| p as u64),
            opened: found.opened.map(|s| (s * 1000.0) as i64),
            passed: passed.into_iter().map(|s| (s * 1000.0) as i64).collect(),
        });
    }
    Ok(works)
}
