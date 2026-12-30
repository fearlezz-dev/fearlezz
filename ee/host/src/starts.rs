//! Pull requests whose workflows GitHub holds until someone who may write starts them
//! (`fearlezz_proof::starts` says which count), for the home page of the people who may. The host
//! only leads to GitHub: it starts none, and none is an ask, so nothing counts or notifies them.
//!
//! Pages read what is stored and never ask GitHub for it, only what role the person has there,
//! which is kept a few minutes. The schedule asks it, for at most `PER_RUN`
//! repositories the host holds works of: one a webhook said holds a run is due at once, one with
//! some stored every hour, any other once a day, for a webhook that never came. A webhook that
//! says such a pull request moved on (its workflows run, it got a new commit, it closed) drops it
//! at once. What was not read again for `TRUSTED` is not shown.
//!
//! What a webhook said is held and no read confirmed yet, and what was read too long ago, may
//! still wait: such a repository is named as not known (`Known::unread`), without what was read of
//! it, until GitHub answers. A webhook that a held workflow runs says nothing of the others of its
//! commit, so the read after it settles that, and only when it fails is the repository named. One
//! the schedule only looks through by itself is not, also when that read fails: nothing says that
//! it holds any.
//!
//! A repository that holds none costs one call, and two more when no installation token of it is
//! kept (`github::installation_token`). One that holds some costs at most 44: those two, two lists,
//! and for each of `PULLS` pull requests its runs and the jobs of `RUNS` of them. So one run of the
//! schedule makes at most 220.
//!
//! Each list is GitHub's first page: the newest hundred held runs, and the hundred open pull
//! requests updated last, of which the first `PULLS` that may wait are looked at. When more may wait
//! than was looked at, the repository stays named as not known beside what was found. An older pull
//! request on neither page is left out, also one shown before, and nothing says so.

use std::collections::{HashMap, HashSet};

use fearlezz_proof::starts::{self, Start};
use futures_util::future::join_all;
use serde::Deserialize;
use worker::{D1Database, Env};

use crate::{Config, github, now};

/// How many repositories one run of the schedule reads at most.
const PER_RUN: u32 = 5;
/// How many pull requests of a repository are looked at in one read, the most recently updated.
const PULLS: usize = 10;
/// How many held runs of a pull request are looked at until one is found with no job.
const RUNS: usize = 3;
/// How long until a repository is read again: with some stored, with none, after GitHub failed,
/// in seconds.
const STANDING: i64 = 3_600;
const NONE: i64 = 86_400;
const FAILED: i64 = 1_800;
/// How old a read may be for pages to show what it found, in seconds.
const TRUSTED: i64 = 7_200;

/// The repositories due: those a webhook named first (`due` 0), then those with a workflow stored,
/// so what waits is read again before pages stop trusting it, then the rest, never read first.
/// Those a webhook named take turns, the one tried longest ago first, so none waits for good behind
/// others that webhooks name again and again, whatever is stored of them or came of asking.
const DUE: &str = "SELECT r.repo, COALESCE(s.hinted, 0) AS hinted, \
     (SELECT w.repository FROM works w WHERE w.repo = r.repo LIMIT 1) AS repository \
     FROM repositories r LEFT JOIN start_reads s ON s.repo = r.repo \
     WHERE COALESCE(s.due, 1) <= ?1 AND EXISTS (SELECT 1 FROM works w WHERE w.repo = r.repo) \
     ORDER BY COALESCE(s.due, 1) > 0, \
     CASE WHEN s.due <= 0 THEN COALESCE(s.tried, 0) END, \
     NOT EXISTS (SELECT 1 FROM starts f WHERE f.repo = r.repo), \
     COALESCE(s.due, 1), r.repo LIMIT ?2";

/// The repositories `?1` (a JSON list) are tried at `?2`. Written before GitHub is asked, so it
/// counts as their turn whatever comes of it, and a webhook that comes meanwhile finds their row
/// to count in.
const TRY: &str = "INSERT INTO start_reads (repo, due, tried) \
     SELECT value, 1, ?2 FROM json_each(?1) WHERE true \
     ON CONFLICT (repo) DO UPDATE SET tried = excluded.tried";

/// What pages show of the repositories `?1` (a JSON list), read since `?2`.
const SHOWN: &str = "SELECT s.repo, s.repository, s.pull, s.title, s.url, s.since \
     FROM starts s JOIN start_reads r ON r.repo = s.repo \
     WHERE s.repo IN (SELECT value FROM json_each(?1)) AND r.read > ?2";

/// Those of the repositories `?1` (a JSON list) that may hold some the host does not know now: a
/// webhook said so since the last read, that read did not look at all that may wait, the read after
/// one was started failed, or what is stored was read at `?2` at the latest. Only while the schedule
/// still reads them, which it does where the app is installed.
const UNREAD: &str = "SELECT r.repo FROM start_reads r \
     WHERE r.repo IN (SELECT value FROM json_each(?1)) \
     AND EXISTS (SELECT 1 FROM repositories i WHERE i.repo = r.repo) \
     AND (r.held > 0 OR (COALESCE(r.read, 0) <= ?2 \
     AND EXISTS (SELECT 1 FROM starts s WHERE s.repo = r.repo)))";

/// Every query a page reads here, for the plans the tests check (`test_hooks::plans`).
#[cfg(feature = "test-hooks")]
pub(crate) fn queries() -> Vec<String> {
    vec![SHOWN.to_owned(), UNREAD.to_owned()]
}

/// What the host knows of the workflows that wait to be started, by repository (lowercased).
pub(crate) struct Known {
    /// What waits in each that has any.
    pub(crate) starts: HashMap<String, Vec<Start>>,
    /// Those that may hold some, or more, which no read has said since.
    pub(crate) unread: HashSet<String>,
}

/// What is known of `repos` (lowercased).
pub(crate) async fn of(db: &D1Database, repos: &[String]) -> worker::Result<Known> {
    #[derive(Deserialize)]
    struct Row {
        repo: String,
        #[serde(flatten)]
        start: Start,
    }
    #[derive(Deserialize)]
    struct Unread {
        repo: String,
    }
    let bound = [
        serde_json::to_string(repos)?.into(),
        ((now() - TRUSTED) as f64).into(),
    ];
    // Both of one moment, so a read that ends meanwhile leaves neither out.
    let answers = db
        .batch(vec![
            db.prepare(SHOWN).bind(&bound)?,
            db.prepare(UNREAD).bind(&bound)?,
        ])
        .await?;
    let [shown, unread] = answers.as_slice() else {
        return Err(worker::Error::RustError(
            "D1 did not answer both questions on the workflows to start".into(),
        ));
    };
    let mut starts: HashMap<String, Vec<Start>> = HashMap::new();
    for row in shown.results::<Row>()? {
        starts.entry(row.repo).or_default().push(row.start);
    }
    let unread = unread.results::<Unread>()?;
    Ok(Known {
        starts,
        unread: unread.into_iter().map(|row| row.repo).collect(),
    })
}

/// What a webhook says moved on, so it no longer waits.
pub(crate) enum Moved<'a> {
    /// A workflow of the pull request at this commit runs or ended.
    Head(&'a str),
    /// The pull request got a new commit or closed.
    Pull(u64),
}

/// A webhook said GitHub holds a run of the repository `repo` (lowercased): it is read when the
/// schedule next runs, and until a read is kept it is known to be missing (`held`).
pub(crate) async fn hint(env: &Env, repo: &str) -> worker::Result<()> {
    env.d1("DB")?
        .prepare(
            "INSERT INTO start_reads (repo, due, hinted, held) \
             SELECT ?1, 0, 1, 1 WHERE EXISTS (SELECT 1 FROM works WHERE repo = ?1) \
             ON CONFLICT (repo) DO UPDATE SET due = 0, hinted = hinted + 1, held = 1",
        )
        .bind(&[repo.into()])?
        .run()
        .await?;
    Ok(())
}

/// Drops what `moved` on in the repository `repo` (lowercased), which is then read again soon,
/// and what a read under way found: GitHub may have answered it before. One dropped because a
/// workflow of it runs may have others held still, which that read has to say (`recheck`); where
/// it was too old to show already, that is not known until then.
pub(crate) async fn drop_moved(env: &Env, repo: &str, moved: Moved<'_>) -> worker::Result<()> {
    let db = env.d1("DB")?;
    let (column, value) = match moved {
        Moved::Head(head) => ("head", head.into()),
        Moved::Pull(pull) => ("pull", (pull as f64).into()),
    };
    let others = matches!(moved, Moved::Head(_));
    let bound = [repo.into(), value];
    let [repo, value] = bound.clone();
    let dropped = format!("EXISTS (SELECT 1 FROM starts WHERE repo = ?1 AND {column} = ?2)");
    db.batch(vec![
        db.prepare(format!(
            "UPDATE start_reads SET hinted = hinted + 1, \
             due = CASE WHEN {dropped} THEN 0 ELSE due END, \
             recheck = CASE WHEN ?3 AND {dropped} THEN 1 ELSE recheck END, \
             held = CASE WHEN ?3 AND COALESCE(read, 0) <= ?4 AND {dropped} THEN 1 ELSE held END \
             WHERE repo = ?1"
        ))
        .bind(&[
            repo,
            value,
            f64::from(u8::from(others)).into(),
            ((now() - TRUSTED) as f64).into(),
        ])?,
        db.prepare(format!(
            "DELETE FROM starts WHERE repo = ?1 AND {column} = ?2"
        ))
        .bind(&bound)?,
    ])
    .await?;
    Ok(())
}

/// A repository to read.
#[derive(Deserialize)]
struct Due {
    repo: String,
    repository: String,
    hinted: f64,
}

/// Reads the repositories that are due, all at once. One GitHub fails keeps what it had, until
/// that is too old to show, and is tried again later.
pub(crate) async fn refresh(env: &Env, config: &Config) -> worker::Result<()> {
    let db = env.d1("DB")?;
    let due = db
        .prepare(DUE)
        .bind(&[(now() as f64).into(), PER_RUN.into()])?
        .all()
        .await?
        .results::<Due>()?;
    db.prepare(TRY)
        .bind(&[
            serde_json::to_string(&due.iter().map(|d| d.repo.as_str()).collect::<Vec<_>>())?.into(),
            (now() as f64).into(),
        ])?
        .run()
        .await?;
    for kept in join_all(due.iter().map(|due| one(&db, config, due))).await {
        kept?;
    }
    Ok(())
}

async fn one(db: &D1Database, config: &Config, due: &Due) -> worker::Result<()> {
    let at = now();
    let mut next = at + FAILED;
    let found = match read(config, &due.repository).await {
        Ok(Some(found)) => {
            next = at
                + if found.starts.is_empty() && !found.more {
                    NONE
                } else {
                    STANDING
                };
            Some(found)
        }
        // Nobody could ask, which says nothing of what is held.
        Ok(None) => {
            next = at + NONE;
            None
        }
        Err(error) => {
            worker::console_error!(
                "the workflows {} holds were not read: {error}",
                due.repository
            );
            None
        }
    };
    // One batch is one transaction. Each statement holds only while no webhook came meanwhile;
    // else the repository stays due.
    let mut statements = Vec::new();
    const SAME: &str = "EXISTS (SELECT 1 FROM start_reads WHERE repo = ?1 AND hinted = ?2)";
    if found.is_some() {
        statements.push(
            db.prepare(format!("DELETE FROM starts WHERE repo = ?1 AND {SAME}"))
                .bind(&[due.repo.as_str().into(), due.hinted.into()])?,
        );
    }
    for (head, start) in found.iter().flat_map(|f| &f.starts) {
        statements.push(
            db.prepare(format!(
                "INSERT INTO starts (repo, repository, pull, head, title, url, since) \
                 SELECT ?1, ?3, ?4, ?5, ?6, ?7, ?8 WHERE {SAME}"
            ))
            .bind(&[
                due.repo.as_str().into(),
                due.hinted.into(),
                start.repository.as_str().into(),
                (start.pull as f64).into(),
                head.as_str().into(),
                start.title.as_str().into(),
                start.url.as_str().into(),
                start.since.into(),
            ])?,
        );
    }
    statements.push(
        db.prepare(
            "UPDATE start_reads SET due = ?3, read = COALESCE(?4, read), \
             held = CASE WHEN ?4 IS NULL THEN MAX(held, recheck) ELSE ?5 END, recheck = 0 \
             WHERE repo = ?1 AND hinted = ?2",
        )
        .bind(&[
            due.repo.as_str().into(),
            due.hinted.into(),
            (next as f64).into(),
            match found {
                Some(_) => (at as f64).into(),
                None => wasm_bindgen::JsValue::NULL,
            },
            f64::from(u8::from(found.is_some_and(|f| f.more))).into(),
        ])?,
    );
    db.batch(statements).await?;
    Ok(())
}

/// What one read of a repository found.
#[derive(Default)]
struct Found {
    /// What waits, each with the commit it is held at.
    starts: Vec<(String, Start)>,
    /// Whether more may wait than it looked at.
    more: bool,
}

/// What GitHub holds now in `repository`; None where the app is not installed or suspended, since
/// GitHub is then not asked.
async fn read(config: &Config, repository: &str) -> worker::Result<Option<Found>> {
    let Some(token) = github::installation_token(config, repository).await? else {
        return Ok(None);
    };
    let some = github::pull_runs(&token, config, repository, github::Runs::Held).await?;
    if some.is_empty() {
        return Ok(Some(Found::default()));
    }
    let pulls = github::open_pulls(&token, config, repository).await?;
    let may_wait = starts::may_wait(&some, &pulls);
    let mut found = Found {
        starts: Vec::new(),
        more: may_wait.len() > PULLS,
    };
    for pull in may_wait.into_iter().take(PULLS) {
        // Every run at its commit, since a newer one may have replaced the one held.
        let runs =
            github::pull_runs(&token, config, repository, github::Runs::At(&pull.head)).await?;
        let held = starts::held(pull, &runs);
        // One that waits to start has no job yet; anything else that ended so has.
        let mut waits = false;
        for run in held.iter().take(RUNS) {
            if !github::has_jobs(&token, config, repository, run.id).await? {
                waits = true;
                break;
            }
        }
        if waits {
            let since = held.iter().map(|r| r.since).fold(f64::INFINITY, f64::min);
            found.starts.push((
                pull.head.clone(),
                Start {
                    repository: repository.to_owned(),
                    pull: pull.number,
                    title: pull.title.clone(),
                    url: pull.url.clone(),
                    since,
                },
            ));
        } else if held.len() > RUNS {
            found.more = true;
        }
    }
    Ok(Some(found))
}
