//! The repository page: `/<owner>/<repo>` lists the works of the repository, newest activity
//! first and at most `LISTED`, with where each stands and what waits on it (pictures without a
//! verdict, open notes, a weakening to accept), live. Where a work stands is where the stored
//! review of its head says (`Listed::worded`), so the home page, this page and the work's own
//! page never disagree. Who sees it is the work page's rule.
//!
//! The listing is derived from D1 when a page connects, and again for one work each time that
//! work changes (`work::commit`), which the repository's room sends to its open pages. Nothing
//! in it waits for GitHub: the default branch, whose work the page shows apart, is what the
//! schedule last stored of the app's installations (`refresh`).

use std::collections::{BTreeMap, HashMap, HashSet};

use fearlezz_proof::events::{Latest, Listed, Listing, Source, Standing};
use fearlezz_proof::review::{Ask, AskKind, Merges, Review};
use serde::Deserialize;
use worker::{D1Database, Env, Headers, Request, Response};

use crate::access::{self, Action, Viewer};
use crate::room::Held;
use crate::session;
use crate::work::{self, WorkRow};
use crate::{Answer, Config, Refusal, github, not_found, now, pages, repo_key, room};

/// How many works the repository page lists at most, open ones before closed ones.
const LISTED: u32 = 200;

/// Every column a listed work is read from; a `WHERE` on `w` follows.
fn listed() -> String {
    format!(
        "SELECT w.id, {}, w.author, w.repo, w.repository, w.branch, w.pull, w.pull_title, w.pull_url, w.seq, w.review, \
     w.head, w.mergeable, w.base, \
     COALESCE(w.active, 0) AS active, r.head AS run_head, r.source AS run_source, r.state AS run_state, \
     (SELECT COUNT(*) FROM checks c WHERE c.run = r.id AND json_extract(c.entry, '$.outcome') = 'failed') AS failed, \
     (SELECT COUNT(*) FROM notes n WHERE n.work = w.id AND n.state = 'open') AS notes, \
     (SELECT json_group_object(kind, since) FROM asks a WHERE a.work = w.id) AS asked \
     FROM works w \
     LEFT JOIN runs r ON r.id = (SELECT id FROM runs WHERE work = w.id ORDER BY opened DESC, rowid DESC LIMIT 1)",
        work::closed_column("w")
    )
}

#[derive(Deserialize)]
struct Row {
    #[serde(flatten)]
    work: WorkRow,
    repo: String,
    seq: f64,
    review: Option<String>,
    active: f64,
    run_head: Option<String>,
    run_source: Option<String>,
    run_state: Option<String>,
    failed: f64,
    notes: f64,
    author: Option<String>,
    head: Option<String>,
    mergeable: Option<f64>,
    base: Option<String>,
    /// Since when it asks each thing, by kind, as its room noted it.
    asked: Option<String>,
}

/// A listed work with who it is of: its pull request's author, or for a local run newest, the
/// person who ran it; and what it asks of people (`Row::asks`).
pub(crate) struct Owned {
    pub(crate) listed: Listed,
    pub(crate) author: Option<String>,
    pub(crate) asks: Vec<Ask>,
    /// Since when it asks each kind, in seconds since the epoch, as its room noted it
    /// (`notify::tell`); one its room did not note yet is not in it.
    pub(crate) asked: BTreeMap<AskKind, f64>,
}

impl Row {
    fn owned(self) -> worker::Result<Owned> {
        let author = self.author.clone();
        let asked = match &self.asked {
            Some(asked) => serde_json::from_str(asked)?,
            None => BTreeMap::new(),
        };
        let review = self.review()?;
        let asks = self.asks(review.as_ref());
        let listed = self.listed(review.as_ref())?;
        let local = match &listed.latest {
            Some(Latest {
                source: Source::Local { login },
                ..
            }) => Some(login.clone()),
            _ => None,
        };
        Ok(Owned {
            author: author.or(local),
            listed,
            asks,
            asked,
        })
    }

    /// The stored review of its head.
    fn review(&self) -> worker::Result<Option<Review>> {
        self.review.as_deref().map(work::read).transpose()
    }

    /// What it asks of people now: only an open pull request does, since a branch without one
    /// has no merge to hold, and only by the review of its newest head.
    fn asks(&self, review: Option<&Review>) -> Vec<Ask> {
        let Some(review) = review.filter(|r| self.head.as_deref() == Some(r.head.as_str())) else {
            return Vec::new();
        };
        if self.work.pull.is_none() || self.work.closed != 0.0 {
            return Vec::new();
        }
        review.asks(self.merges(), now() as f64)
    }

    /// What GitHub last said of merging its head.
    fn merges(&self) -> Merges<'_> {
        match self.mergeable {
            Some(0.0) => Merges::Conflicts(self.base.as_deref().unwrap_or("its base")),
            Some(_) => Merges::Cleanly,
            None => Merges::Unknown,
        }
    }

    fn listed(self, review: Option<&Review>) -> worker::Result<Listed> {
        // Whatever its proof says: a head approved before its base moved on conflicts too. A
        // closed work merges no more.
        let conflict = match self.merges() {
            Merges::Conflicts(base) if self.work.closed == 0.0 => Some(base.to_owned()),
            Merges::Conflicts(_) | Merges::Cleanly | Merges::Unknown => None,
        };
        let latest = match (self.run_head, self.run_source, self.run_state) {
            (Some(head), Some(source), Some(state)) => Some(Latest {
                head,
                source: work::read::<Source>(&source)?,
                state: work::state(&state),
                failed: self.failed as u32,
            }),
            _ => None,
        };
        let work = self.work.work();
        let listed = Listed {
            path: work::page_path(
                &work.repository,
                &work.branch,
                work.pull.as_ref().map(|p| p.number),
            ),
            work,
            seq: self.seq as u64,
            active: self.active,
            latest,
            pictures: review.map_or(0, |r| r.waiting().count() as u32),
            notes: self.notes as u32,
            weakened: review.is_some_and(Review::weakenings_wait),
            conflict,
            ci_failed: false,
            standing: Standing::None,
            word: String::new(),
            waits: Vec::new(),
        };
        Ok(Listed {
            ci_failed: listed.hides_failed_ci(self.head.as_deref(), review),
            ..listed.worded(review)
        })
    }
}

/// The works of the repository `repo` (lowercased), newest activity first, with its default
/// branch as the schedule stored it: the open ones, and closed ones while there is room; none
/// when the host holds no work of it. It needs no config: the parameter stays only while the
/// repository's room (`room.rs`) passes one.
pub(crate) async fn listing(
    env: &Env,
    _config: &Config,
    repo: &str,
) -> worker::Result<Option<Listing>> {
    let db = env.d1("DB")?;
    let room = LISTED as usize;
    let read = async |which| -> worker::Result<Vec<Listed>> {
        let owned = owned(&db, repo, which).await?;
        Ok(owned.into_iter().map(|h| h.listed).collect())
    };
    let mut works = read(Works::Open).await?;
    let cut = works.len() >= room;
    if !cut {
        let open: HashSet<String> = works.iter().map(|w| w.path.clone()).collect();
        let others = read(Works::All).await?;
        works.extend(others.into_iter().filter(|w| !open.contains(&w.path)));
        works.truncate(room);
        works.sort_by(|a, b| b.active.total_cmp(&a.active));
    }
    let Some(repository) = works.first().map(|w| w.work.repository.clone()) else {
        return Ok(None);
    };
    // Without the app nothing is stored, and the page lists the default branch's work with the
    // others.
    let main = mains(&db, &[repo.to_owned()]).await?.remove(repo);
    Ok(Some(Listing::Snapshot {
        repository,
        main,
        works,
        cut,
    }))
}

/// Which works of a repository to read.
#[derive(Clone, Copy)]
pub(crate) enum Works {
    /// Every one, closed too: what the repository page lists beside the open ones.
    All,
    /// Only those still open: the home page, where nothing waits on a closed one, and what the
    /// repository page lists first.
    Open,
}

/// The query of `owned`: `works_by_activity` serves its order and its limit.
fn owned_query(which: Works) -> String {
    let open = match which {
        Works::All => "",
        Works::Open => {
            " AND w.gone IS NULL AND NOT COALESCE((SELECT closed FROM pulls p WHERE p.repo = w.repo AND p.number = w.pull), 0)"
        }
    };
    format!(
        "{} WHERE w.repo = ?1{open} ORDER BY w.active DESC, w.rowid DESC LIMIT ?2",
        listed()
    )
}

/// The works of the repository `repo` (lowercased) with who each is of, newest activity first,
/// at most `LISTED`.
pub(crate) async fn owned(db: &D1Database, repo: &str, which: Works) -> worker::Result<Vec<Owned>> {
    db.prepare(owned_query(which))
        .bind(&[repo.into(), LISTED.into()])?
        .all()
        .await?
        .results::<Row>()?
        .into_iter()
        .map(Row::owned)
        .collect()
}

/// The query of `mains`, by primary key, as many rows as it names, none older than `?2`.
const MAINS: &str = "SELECT repo, default_branch FROM repositories \
     WHERE repo IN (SELECT value FROM json_each(?1)) AND default_branch != '' AND seen > ?2";

/// How old a stored repository may be before pages take it as not installed: a refresh that
/// keeps failing (a GitHub outage) then fails closed, and a showcase of a repository the app
/// left stops within this long whatever the schedule does.
const TRUSTED_SECONDS: i64 = 1_800;

/// Every query a listing reads, for the plans the tests check (`test_hooks::plans`).
#[cfg(feature = "test-hooks")]
pub(crate) fn queries() -> Vec<String> {
    vec![
        owned_query(Works::All),
        owned_query(Works::Open),
        MAINS.to_owned(),
        format!("{} WHERE w.id = ?1", listed()),
    ]
}

/// The default branch of each repository of `repos` (lowercased) the app is installed on, as
/// the schedule last stored it (`refresh`) within `TRUSTED_SECONDS`; one GitHub names none of
/// is left out. Never asks GitHub, so a page never waits for it.
pub(crate) async fn mains(
    db: &D1Database,
    repos: &[String],
) -> worker::Result<HashMap<String, String>> {
    #[derive(Deserialize)]
    struct Main {
        repo: String,
        default_branch: String,
    }
    Ok(db
        .prepare(MAINS)
        .bind(&[
            serde_json::to_string(repos)?.into(),
            ((now() - TRUSTED_SECONDS) as f64).into(),
        ])?
        .all()
        .await?
        .results::<Main>()?
        .into_iter()
        .map(|m| (m.repo, m.default_branch))
        .collect())
}

/// How old the stored repositories may be before the schedule lists them again: a little less
/// than the schedule's ten minutes, so each run lists them and a run soon after one skips it.
const STORED_SECONDS: i64 = 540;

/// Stores every repository the app is installed on with its default branch, as GitHub lists
/// them now, and drops each one GitHub no longer lists: the schedule runs it, so pages read the
/// default branch without asking GitHub. A listing GitHub fails changes nothing, and the next
/// run lists again; one younger than `STORED_SECONDS` is not listed again.
pub(crate) async fn refresh(env: &Env, config: &Config) -> worker::Result<()> {
    let newest: Option<f64> = env
        .d1("DB")?
        .prepare("SELECT MAX(seen) AS newest FROM repositories")
        .first(Some("newest"))
        .await?;
    if newest.is_some_and(|at| at > (now() - STORED_SECONDS) as f64) {
        return Ok(());
    }
    store(env, config).await
}

/// Lists the app's installations now and stores what they say, however fresh the stored list
/// is: an installation webhook runs it, so an install or a removal shows at once.
pub(crate) async fn store(env: &Env, config: &Config) -> worker::Result<()> {
    let db = env.d1("DB")?;
    let installed = github::installed(config).await?;
    let seen = now() as f64;
    // One batch is one transaction: the list is replaced whole, so a repository GitHub no
    // longer lists goes even when it was stored within the same second.
    let mut statements = vec![db.prepare("DELETE FROM repositories")];
    for i in &installed {
        statements.push(
            db.prepare(
                "INSERT INTO repositories (repo, installation, default_branch, seen) \
                 VALUES (?1, ?2, ?3, ?4)",
            )
            .bind(&[
                i.repo.as_str().into(),
                (i.installation as f64).into(),
                i.default_branch.as_str().into(),
                seen.into(),
            ])?,
        );
    }
    db.batch(statements).await?;
    Ok(())
}

/// Work `work` with who it is of and what it asks, if the host holds it.
pub(crate) async fn one(db: &D1Database, work: &str) -> worker::Result<Option<Owned>> {
    row(db, work).await?.map(Row::owned).transpose()
}

async fn row(db: &D1Database, work: &str) -> worker::Result<Option<Row>> {
    db.prepare(format!("{} WHERE w.id = ?1", listed()))
        .bind(&[work.into()])?
        .first(None)
        .await
}

/// Sends the work `work` as it now stands to the open pages of its repository. Like every
/// event, a failure is logged: a page that reconnects reads it from D1.
pub async fn changed(env: &Env, work: &str) {
    let sent = async {
        let Some(row) = row(&env.d1("DB")?, work).await? else {
            return Ok(());
        };
        let repo = row.repo.clone();
        let review = row.review()?;
        let listed = row.listed(review.as_ref())?;
        let text = serde_json::to_string(&Listing::Work(Box::new(listed)))?;
        room::send(env, &room::of_repository(&repo), &text).await
    };
    if let Err(error) = sent.await {
        worker::console_error!("the repository page missed a change of work {work}: {error}");
    }
}

/// The repository page: the app with the listing inline, which then follows its live
/// connection. Someone who may not see the repository yet is sent to sign in first; a
/// repository the host holds no work of is `404`.
pub async fn page(req: &Request, env: &Env, config: &Config, owner: &str, name: &str) -> Answer {
    let repo = repo_key(owner, name);
    if let Some(answer) = pages::barred(req, env, config, &repo).await? {
        return answer;
    }
    // Its listing inline, so the page draws before its live connection opens.
    let listing = listing(env, config, &repo).await?.ok_or_else(not_found)?;
    pages::app_with(env, config, &listing).await
}

/// The repository page's live connection, at `/live/<owner>/<repo>`: a WebSocket that gets the
/// listing and then each work as it changes, or, asked without upgrading, the listing as JSON.
/// Without a session a private repository answers `401`.
pub async fn live(req: &Request, env: &Env, config: &Config, owner: &str, name: &str) -> Answer {
    let repo = repo_key(owner, name);
    let person = session::read(req, env).await?;
    let viewer = Viewer::of(person.as_ref());
    let read = Action::Read { work: None };
    access::can(env, config, viewer, read, &repo)
        .await
        .map_err(|refusal| match refusal.asks_sign_in() {
            true => Refusal::new(401, "sign in to see this repository"),
            false => refusal,
        })?;
    let db = env.d1("DB")?;
    if !pages::upgrades(req)? {
        let listing = listing(env, config, &repo).await?.ok_or_else(not_found)?;
        let headers = Headers::new();
        headers.set("Cache-Control", "no-store")?;
        return Ok(Response::from_json(&listing)?.with_headers(headers));
    }
    if !holds(&db, &repo).await? {
        return Err(not_found());
    }
    let room = room::of_repository(&repo);
    let held = Held::of(viewer, &repo);
    Ok(room::connect(env, req, &room, ("repo", &repo), &held).await?)
}

/// Whether the host holds any work of the repository `repo`.
async fn holds(db: &D1Database, repo: &str) -> worker::Result<bool> {
    let any: Option<f64> = db
        .prepare("SELECT 1 AS any FROM works WHERE repo = ?1 LIMIT 1")
        .bind(&[repo.into()])?
        .first(Some("any"))
        .await?;
    Ok(any.is_some())
}
