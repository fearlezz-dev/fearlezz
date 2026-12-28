//! What the host tells GitHub, kept as a desired state beside what GitHub confirmed: the review
//! of a work's head as its pull request's check run, `Fearlezz review`, and as its one comment;
//! and the merge of its pull request a person asked for (`merge`).
//!
//! Deriving a review (`review::refresh`) stores what it asks GitHub to show (`desire`), each
//! record with the hash of its body; nothing waits for GitHub there. A record is owed while its
//! desired hash differs from the hash GitHub last confirmed, and only GitHub's answer moves the
//! confirmed hash, so a write that failed stays owed however often it fails. The work's room
//! sends what is owed (`send`) on its alarm, which never runs twice at once: GitHub always ends
//! with the newest body, and nothing unchanged is written again.
//!
//! Before creating a record the host looks for the one it may have made already, whose answer
//! was lost: a check run by its `external_id` (the work, head and generation), the comment by the
//! marker its body carries. A write that failed is tried again five seconds later, doubling to
//! an hour, or when GitHub's `Retry-After` says; one GitHub refused for good (a `422`, the app no
//! longer installed) is blocked with its reason, kept to show, until the review asks for another
//! body. A completed check run that goes back to running is a new one (GitHub keeps a completed
//! one completed): its generation counts up. Once the pull request is closed only its head's
//! check run is still updated, and the review asks for no other comment, but for one that still
//! tells of a withdrawn merge; one it asked for before is still sent.
//!
//! A merge is a squash merge of exactly the head it was asked for (GitHub refuses it once the
//! head moved), whose commit is the pull request's title. It is owed until GitHub says it
//! merged; one GitHub refuses (not mergeable, the head moved, the app may not) is blocked with
//! GitHub's reason in plain words, which the review says (`Review::merging`), until a person asks
//! again: a merge is never sent by itself later, whatever the app may do by then. One whose
//! review no longer passes when it is due, or whose pull request became a draft, is withdrawn,
//! never sent, and the review says why (`Review::merge_withdrawn`) until a person asks again.
//!
//! Every query of the outbox is here, so the store under it can move.

use fearlezz_proof::review::{Review, State};
use serde::Deserialize;
use serde_json::{Value, json};
use worker::{D1Database, Env, Method};

use crate::work::Statement;
use crate::{Config, crypto, github, now, review, work};

/// What a comment's body carries so the host finds it again among a pull request's comments.
const MARKER: &str = "<!-- fearlezz-review -->";

/// The first wait before trying a failed write again, and the longest.
const FIRST_WAIT: f64 = 5.0;
const LONGEST_WAIT: f64 = 3600.0;

/// The longest a merge waits to be sent again, in seconds: past it the merge is given up and its
/// person asked again, so none lands long after they pressed.
const MERGE_PATIENCE: f64 = 120.0;

/// A record the app keeps on a pull request.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    CheckRun,
    Comment,
    Merge,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::CheckRun => "check_run",
            Kind::Comment => "comment",
            Kind::Merge => "merge",
        }
    }
}

/// A row of the outbox, as stored.
#[derive(Deserialize)]
struct Row {
    repo: String,
    pull: u64,
    kind: String,
    head: Option<String>,
    generation: u32,
    desired: String,
    desired_hash: String,
    sent_status: Option<String>,
    external: Option<u64>,
    tries: u32,
    next_at: f64,
}

/// What the work a review is of says, which `desire` reads.
pub(crate) struct Of<'a> {
    pub work: &'a str,
    pub repo: &'a str,
    pub repository: &'a str,
    pub branch: &'a str,
    pub pull: u64,
}

/// The statements that store what `review` asks GitHub to show on the pull request of `of`,
/// changing only the records whose body moved. `untrue` says that the comment tells of a withdrawn
/// merge the review no longer tells of. Run while no other write to the work runs.
pub(crate) async fn desire(
    db: &D1Database,
    config: &Config,
    of: &Of<'_>,
    review: &Review,
    untrue: bool,
) -> worker::Result<Vec<Statement>> {
    #[derive(Deserialize)]
    struct Facts {
        closed: u8,
        ran: u8,
    }
    let pull = of.pull as f64;
    let results = db
        .batch(vec![
            db.prepare(
                "SELECT COALESCE((SELECT closed FROM pulls WHERE repo = ?1 AND number = ?2), 0) AS closed, \
                 EXISTS (SELECT 1 FROM runs WHERE work = ?3 AND json_extract(source, '$.kind') = 'ci') AS ran",
            )
            .bind(&[of.repo.into(), pull.into(), of.work.into()])?,
            db.prepare(
                "SELECT repo, pull, kind, head, generation, desired, desired_hash, sent_status, external, tries, next_at \
                 FROM outbox WHERE repo = ?1 AND pull = ?2",
            )
            .bind(&[of.repo.into(), pull.into()])?,
        ])
        .await?;
    let [facts, rows] = results.as_slice() else {
        return Err(worker::Error::RustError(
            "D1 answered another number of results".into(),
        ));
    };
    let facts = facts
        .results::<Facts>()?
        .into_iter()
        .next()
        .unwrap_or(Facts { closed: 0, ran: 0 });
    let rows = rows.results::<Row>()?;
    let row = |kind: Kind| rows.iter().find(|r| r.kind == kind.word());
    let closed = facts.closed != 0;
    let page = work::page_url(config, of.repository, of.branch, Some(of.pull));
    let mut statements = Vec::new();

    // The check run of the head: a new one for a new head, or once a completed one would run
    // again; none once the pull request is closed but its head's own.
    let (status, conclusion) = review::status(review.state);
    let mut check = json!({
        "name": review::NAME,
        "details_url": page,
        "status": status,
        "output": {"title": review.title(), "summary": review.summary()},
    });
    if let (Some(conclusion), Some(check)) = (conclusion, check.as_object_mut()) {
        check.insert("conclusion".to_owned(), json!(conclusion));
    }
    let last = row(Kind::CheckRun);
    let same_head = last.is_some_and(|r| r.head.as_deref() == Some(review.head.as_str()));
    let (generation, fresh) = match last {
        Some(r) if same_head => {
            let reopened = r.sent_status.as_deref() == Some("completed") && conclusion.is_none();
            if reopened {
                (r.generation + 1, true)
            } else {
                (r.generation, false)
            }
        }
        _ => (0, true),
    };
    if !closed || same_head {
        let body = check.to_string();
        let hash = hash(&[&review.head, &generation.to_string(), &body]).await?;
        if fresh || last.is_some_and(|r| r.desired_hash != hash) {
            statements.push(upsert(
                of,
                Kind::CheckRun,
                &review.head,
                generation,
                fresh,
                &body,
                &hash,
            ));
        }
    }

    // The comment: made once a CI run of the work opened, or by a conflict, which no run
    // follows; left as it is once the pull request is closed, but for a withdrawn merge it still
    // tells people to ask for again.
    let withdrawn = review
        .merge_withdrawn
        .as_ref()
        .map(|why| format!(" {why}"))
        .unwrap_or_default();
    let preview = review
        .preview
        .as_ref()
        .map(|url| format!(" Preview: {url}"))
        .unwrap_or_default();
    let body = format!(
        "**{}**: {}.{withdrawn} See [the work's page]({page}).{preview} {MARKER}",
        review::NAME,
        review.title()
    );
    let last = row(Kind::Comment);
    let wanted = last.is_some() || facts.ran != 0 || review.state == State::Conflict;
    if (!closed || untrue && last.is_some()) && wanted {
        let desired = json!({ "body": body }).to_string();
        let hash = hash(&[&desired]).await?;
        if last.is_none_or(|r| r.desired_hash != hash) {
            statements.push(upsert(of, Kind::Comment, "", 0, false, &desired, &hash));
        }
    }
    Ok(statements)
}

/// The statement that owes GitHub the squash merge of the pull request of `of` at `head`, its
/// commit titled as GitHub titles one: the pull request's `title` and its number. Owed at once,
/// also when an earlier merge was refused.
pub(crate) async fn merge(of: &Of<'_>, head: &str, title: &str) -> worker::Result<Statement> {
    let desired = json!({
        "merge_method": "squash",
        "sha": head,
        "commit_title": format!("{title} (#{})", of.pull),
    })
    .to_string();
    let hash = hash(&[head, &desired]).await?;
    Ok(upsert(of, Kind::Merge, head, 0, true, &desired, &hash))
}

/// The statements that take back the merge asked of pull request `number` of `repo`, owed or
/// refused, and, for one still owed, tell people that it was and `why` (`Review::merge_withdrawn`):
/// whoever asked waits for it, and nobody waits for a refused one. With `hash`, only the merge of
/// that body. One GitHub made stays. Only the work's alarm withdraws one, so never while it is sent.
pub(crate) fn withdraw_merge(
    repo: &str,
    number: u64,
    hash: Option<&str>,
    why: &str,
) -> [Statement; 2] {
    const OF: &str = "FROM outbox WHERE repo = ?1 AND pull = ?2 AND kind = 'merge' \
                      AND (sent_hash IS NULL OR sent_hash != desired_hash) \
                      AND (?3 IS NULL OR desired_hash = ?3)";
    let of = [
        Value::from(repo),
        (number as f64).into(),
        hash.map_or(Value::Null, Into::into),
    ];
    let told = of.iter().cloned().chain([why.into()]);
    [
        Statement::new(
            format!(
                "INSERT INTO pulls (repo, number, merge_withdrawn) \
                 SELECT repo, pull, 'The merge asked for at ' || substr(head, 1, 7) || ' was withdrawn: ' || ?4 \
                 || '. Once it is ready to merge, ask again.' {OF} AND blocked IS NULL \
                 ON CONFLICT (repo, number) DO UPDATE SET merge_withdrawn = excluded.merge_withdrawn \
                 WHERE pulls.closed = 0"
            ),
            told,
        ),
        Statement::new(format!("DELETE {OF}"), of),
    ]
}

/// The statement that says no more that a merge of pull request `number` of `repo` was withdrawn.
pub(crate) fn asked_again(repo: &str, number: u64) -> Statement {
    Statement::new(
        "UPDATE pulls SET merge_withdrawn = NULL WHERE repo = ?1 AND number = ?2",
        [repo.into(), (number as f64).into()],
    )
}

/// A merge the pull request of work `work` owes or owed GitHub at its head, as it stands.
pub(crate) struct Merge {
    pub head: String,
    /// GitHub merged it.
    pub merged: bool,
    /// Why GitHub would not merge it, in plain words.
    pub refused: Option<String>,
}

/// The merge the pull request `pull` of `repo` owes or owed GitHub, if one was asked for.
pub(crate) async fn merge_of(
    db: &D1Database,
    repo: &str,
    pull: u64,
) -> worker::Result<Option<Merge>> {
    #[derive(Deserialize)]
    struct Found {
        head: Option<String>,
        merged: f64,
        blocked: Option<String>,
    }
    let found: Option<Found> = db
        .prepare(
            "SELECT head, COALESCE(sent_hash = desired_hash, 0) AS merged, blocked FROM outbox \
             WHERE repo = ?1 AND pull = ?2 AND kind = 'merge'",
        )
        .bind(&[repo.into(), (pull as f64).into()])?
        .first(None)
        .await?;
    Ok(found.map(|f| Merge {
        head: f.head.unwrap_or_default(),
        merged: f.merged != 0.0,
        refused: f.blocked,
    }))
}

/// The SHA-256 of `parts`, each on a line of its own.
async fn hash(parts: &[&str]) -> worker::Result<String> {
    crypto::sha256_hex(parts.join("\n").as_bytes()).await
}

/// Stores `desired` as the body of the record `kind` of the pull request of `of`, owed at once
/// and unblocked. A `fresh` check run (of a new head or generation) is a record GitHub does not
/// hold yet, so what was confirmed of the one before is dropped.
fn upsert(
    of: &Of<'_>,
    kind: Kind,
    head: &str,
    generation: u32,
    fresh: bool,
    desired: &str,
    hash: &str,
) -> Statement {
    let reset = if fresh {
        ", sent_hash = NULL, sent_status = NULL, external = NULL"
    } else {
        ""
    };
    Statement::new(
        format!(
            "INSERT INTO outbox (repo, pull, kind, work, head, generation, desired, desired_hash) \
             VALUES (?1, ?2, ?3, ?4, NULLIF(?5, ''), ?6, ?7, ?8) \
             ON CONFLICT (repo, pull, kind) DO UPDATE SET work = excluded.work, head = excluded.head, \
             generation = excluded.generation, desired = excluded.desired, desired_hash = excluded.desired_hash, \
             tries = 0, next_at = 0, blocked = NULL, blocked_by_access = 0{reset}"
        ),
        [
            of.repo.into(),
            (of.pull as f64).into(),
            kind.word().into(),
            of.work.into(),
            head.into(),
            f64::from(generation).into(),
            desired.into(),
            hash.into(),
        ],
    )
}

/// What sending did.
#[derive(Default)]
pub(crate) struct Sent {
    /// When the next owed record is due (seconds since the epoch), None when nothing is owed.
    pub next: Option<f64>,
    /// Whether a merge that was owed no longer is: GitHub merged or refused it, or it was
    /// withdrawn.
    pub merge_ended: bool,
}

/// Sends what work `work` owes GitHub and is due. Only the work's room calls it, on its
/// alarm, which never runs twice at once. A failure is the record's: it stays owed or becomes
/// blocked, and the others are still sent.
pub(crate) async fn send(env: &Env, work: &str) -> worker::Result<Sent> {
    #[derive(Deserialize)]
    struct Owed {
        repository: String,
    }
    let db = env.d1("DB")?;
    let results = db
        .batch(vec![
            db.prepare(
                "SELECT repo, pull, kind, head, generation, desired, desired_hash, sent_status, external, tries, next_at \
                 FROM outbox WHERE work = ?1 AND blocked IS NULL AND desired != '' \
                 AND (sent_hash IS NULL OR sent_hash != desired_hash)",
            )
            .bind(&[work.into()])?,
            db.prepare("SELECT repository FROM works WHERE id = ?1")
                .bind(&[work.into()])?,
        ])
        .await?;
    let [owed, repository] = results.as_slice() else {
        return Err(worker::Error::RustError(
            "D1 answered another number of results".into(),
        ));
    };
    let owed = owed.results::<Row>()?;
    let Some(repository) = repository
        .results::<Owed>()?
        .into_iter()
        .next()
        .map(|o| o.repository)
    else {
        return Ok(Sent::default());
    };
    let now = now() as f64;
    let (due, later): (Vec<Row>, Vec<Row>) = owed.into_iter().partition(|r| r.next_at <= now);
    let mut next = later.iter().map(|r| r.next_at).reduce(f64::min);
    if due.is_empty() {
        return Ok(Sent {
            next,
            merge_ended: false,
        });
    }
    let owed = due.len();
    let due = withdrawn(&db, work, due).await?;
    let mut merge_ended = due.len() < owed;
    let config = Config::from(env)?;
    let token = match github::installation_token(&config, &repository).await {
        Ok(Some(token)) => Some(token),
        Ok(None) => None,
        Err(error) => {
            worker::console_error!(
                "no installation token for {repository}, so what work {work} owes GitHub waits: \
                 {error}; it is tried again"
            );
            for row in &due {
                let failed = github::Unwritten::from(worker::Error::RustError(error.to_string()));
                match failed_write(&db, row, &failed).await? {
                    Some(at) => next = min(next, Some(at)),
                    None => merge_ended = true,
                }
            }
            return Ok(Sent { next, merge_ended });
        }
    };
    for row in &due {
        let Some(token) = &token else {
            block(
                &db,
                row,
                Access::Refused,
                "the Fearlezz app is not installed on the repository, or its installation is suspended",
            )
            .await?;
            merge_ended |= kind(row) == Some(Kind::Merge);
            continue;
        };
        let sent = match kind(row) {
            Some(Kind::CheckRun) => send_check_run(&config, token, &repository, work, row).await,
            Some(Kind::Comment) => send_comment(&config, token, &repository, row).await,
            Some(Kind::Merge) => send_merge(&config, token, &repository, row).await,
            None => continue,
        };
        match sent {
            Ok(id) => {
                confirm(&db, row, id).await?;
                merge_ended |= kind(row) == Some(Kind::Merge);
            }
            Err(Unsent::Gone) => {
                // The record GitHub held is gone (a person deleted the comment): made again.
                forget(&db, row).await?;
                next = min(next, Some(now));
            }
            Err(Unsent::Failed(failed)) if failed.passing() => {
                worker::console_error!(
                    "the {} of pull request {} of {repository} did not reach GitHub: {}; it is \
                     tried again",
                    row.kind,
                    row.pull,
                    failed.error
                );
                match failed_write(&db, row, &failed).await? {
                    Some(at) => next = min(next, Some(at)),
                    None => merge_ended = true,
                }
            }
            Err(Unsent::Failed(refused)) => {
                worker::console_error!(
                    "GitHub refused the {} of pull request {} of {repository}: {}",
                    row.kind,
                    row.pull,
                    refused.error
                );
                // GitHub answers `404` for a private repository the token no longer reaches, so
                // a `404` here (a write, or the search for a record) counts as access too. A
                // `401` never comes here: it is retried.
                let by = if matches!(refused.status, Some(403 | 404)) {
                    Access::Refused
                } else {
                    Access::Given
                };
                let why = match kind(row) {
                    Some(Kind::Merge) => merge_refused(&refused),
                    Some(Kind::CheckRun | Kind::Comment) | None => refused.error.to_string(),
                };
                block(&db, row, by, &why).await?;
                merge_ended |= kind(row) == Some(Kind::Merge);
            }
        }
    }
    Ok(Sent { next, merge_ended })
}

fn min(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

fn kind(row: &Row) -> Option<Kind> {
    match row.kind.as_str() {
        "check_run" => Some(Kind::CheckRun),
        "comment" => Some(Kind::Comment),
        "merge" => Some(Kind::Merge),
        _ => None,
    }
}

/// Why GitHub would not merge a pull request, in plain words: what the app lacks when it may
/// not, since GitHub's own message then names nothing a person can do; else GitHub's message
/// when it gave one, or what its answer means.
fn merge_refused(refused: &github::Unwritten) -> String {
    let why = match refused.status {
        Some(403 | 404) => {
            "the Fearlezz app may not merge in this repository. It needs the permissions Contents \
             write and Pull requests write"
        }
        status => refused.said().unwrap_or(match status {
            Some(405) => "the pull request cannot be merged now",
            Some(409) => "its head moved since it was proven",
            _ => "it gave no reason",
        }),
    };
    format!("GitHub would not merge it: {}.", why.trim_end_matches('.'))
}

/// Why the merge `row` owes is no longer wanted, in words that stay true, and none while it is: the
/// review of the work's head, the head it is of, still passes and is no draft. GitHub alone
/// judges whether it merges.
async fn unwanted(db: &D1Database, work: &str, row: &Row) -> worker::Result<Option<String>> {
    #[derive(Deserialize)]
    struct Found {
        head: Option<String>,
        review: Option<String>,
        unread: f64,
    }
    let found: Option<Found> = db
        .prepare("SELECT head, review, unread FROM works WHERE id = ?1")
        .bind(&[work.into()])?
        .first(None)
        .await?;
    let Some(Found {
        head: Some(head),
        review: Some(review),
        unread,
    }) = found
    else {
        return Ok(Some("nothing was proven of its branch".to_owned()));
    };
    if row.head.as_deref() != Some(head.as_str()) {
        return Ok(Some("a newer push replaced it".to_owned()));
    }
    let review: Review = serde_json::from_str(&review)?;
    Ok(if review.head != head {
        Some("its review was of another commit".to_owned())
    } else if review.draft {
        Some(DRAFTED.to_owned())
    } else if review.state == State::Approved {
        None
    } else if unread != 0.0 && review.state == State::Waits {
        Some("its films could not be checked at that moment".to_owned())
    } else {
        Some(format!("its review then said \"{}\"", review.title()))
    })
}

/// Why a draft's merge is withdrawn.
pub(crate) const DRAFTED: &str = "its pull request had become a draft";

/// The records of `due` still to send: a merge no longer wanted (`unwanted`) is taken back, since
/// the yes it was given no longer stands, people are told, and a person asks again once it passes.
async fn withdrawn(db: &D1Database, work: &str, due: Vec<Row>) -> worker::Result<Vec<Row>> {
    let mut kept = Vec::with_capacity(due.len());
    for row in due {
        let why = match kind(&row) {
            Some(Kind::Merge) => unwanted(db, work, &row).await?,
            _ => None,
        };
        let Some(why) = why else {
            kept.push(row);
            continue;
        };
        let taken = withdraw_merge(&row.repo, row.pull, Some(&row.desired_hash), &why);
        let taken = taken.iter().map(|s| s.prepare(db));
        db.batch(taken.collect::<worker::Result<_>>()?).await?;
    }
    Ok(kept)
}

/// Merges the pull request as `row` desires. GitHub holds no record of a merge, so its id is
/// none.
async fn send_merge(
    config: &Config,
    token: &str,
    repository: &str,
    row: &Row,
) -> Result<u64, Unsent> {
    let body: Value = serde_json::from_str(&row.desired)
        .map_err(|e| Unsent::Failed(worker::Error::from(e).into()))?;
    github::merge(token, config, repository, row.pull, &body).await?;
    Ok(0)
}

/// Why a record did not reach GitHub.
enum Unsent {
    /// GitHub no longer holds the record the host wrote to.
    Gone,
    Failed(github::Unwritten),
}

impl From<github::Unwritten> for Unsent {
    fn from(unwritten: github::Unwritten) -> Unsent {
        Unsent::Failed(unwritten)
    }
}

/// Writes the check run `row` desires: to the one it knows, else to the one a lost answer made,
/// else a new one. Answers GitHub's id of it.
async fn send_check_run(
    config: &Config,
    token: &str,
    repository: &str,
    work: &str,
    row: &Row,
) -> Result<u64, Unsent> {
    let head = row.head.as_deref().unwrap_or_default();
    let external_id = format!("{work}:{head}:{}", row.generation);
    let mut body: serde_json::Map<String, Value> = serde_json::from_str(&row.desired)
        .map_err(|e| Unsent::Failed(worker::Error::from(e).into()))?;
    body.insert("external_id".to_owned(), json!(external_id));
    let known = if let Some(id) = row.external {
        Some(id)
    } else {
        github::find_check_run(token, config, repository, head, review::NAME, &external_id).await?
    };
    if let Some(id) = known {
        let path = format!("/repos/{repository}/check-runs/{id}");
        patched(github::write(token, config, Method::Patch, &path, &Value::Object(body)).await)
    } else {
        body.insert("head_sha".to_owned(), json!(head));
        let path = format!("/repos/{repository}/check-runs");
        Ok(github::write(token, config, Method::Post, &path, &Value::Object(body)).await?)
    }
}

/// Writes the comment `row` desires: to the one it knows, else to the one a lost answer made,
/// else a new one. Answers GitHub's id of it.
async fn send_comment(
    config: &Config,
    token: &str,
    repository: &str,
    row: &Row,
) -> Result<u64, Unsent> {
    let body: Value = serde_json::from_str(&row.desired)
        .map_err(|e| Unsent::Failed(worker::Error::from(e).into()))?;
    let pull = row.pull;
    let known = if let Some(id) = row.external {
        Some(id)
    } else {
        github::find_comment(token, config, repository, pull, MARKER).await?
    };
    if let Some(id) = known {
        let path = format!("/repos/{repository}/issues/comments/{id}");
        patched(github::write(token, config, Method::Patch, &path, &body).await)
    } else {
        let path = format!("/repos/{repository}/issues/{pull}/comments");
        Ok(github::write(token, config, Method::Post, &path, &body).await?)
    }
}

/// An update's answer: a record GitHub no longer holds is gone, to be made again.
fn patched(answer: Result<u64, github::Unwritten>) -> Result<u64, Unsent> {
    match answer {
        Ok(id) => Ok(id),
        Err(unwritten) if unwritten.status == Some(404) => Err(Unsent::Gone),
        Err(unwritten) => Err(Unsent::Failed(unwritten)),
    }
}

/// The statement's key binds: the record, at the head and generation it was sent for, so an
/// answer for a record a newer review replaced lands nowhere.
fn key(row: &Row) -> [wasm_bindgen::JsValue; 5] {
    [
        row.repo.as_str().into(),
        (row.pull as f64).into(),
        row.kind.as_str().into(),
        row.head.as_deref().unwrap_or_default().into(),
        f64::from(row.generation).into(),
    ]
}

const WHERE_KEY: &str =
    "WHERE repo = ?1 AND pull = ?2 AND kind = ?3 AND COALESCE(head, '') = ?4 AND generation = ?5";

/// GitHub confirmed the body `row` desired, as record `id`.
async fn confirm(db: &D1Database, row: &Row, id: u64) -> worker::Result<()> {
    let status = serde_json::from_str::<Value>(&row.desired)
        .ok()
        .and_then(|v| v.get("status")?.as_str().map(str::to_owned));
    let mut binds = key(row).to_vec();
    binds.extend([
        row.desired_hash.as_str().into(),
        status
            .as_deref()
            .map_or(wasm_bindgen::JsValue::NULL, Into::into),
        (id as f64).into(),
        (now() as f64).into(),
    ]);
    db.prepare(format!(
        "UPDATE outbox SET sent_hash = ?6, sent_status = COALESCE(?7, sent_status), external = ?8, \
         tries = 0, next_at = 0, tried_at = ?9, last_error = NULL {WHERE_KEY}"
    ))
    .bind(&binds)?
    .run()
    .await?;
    Ok(())
}

/// A write failed in a way that may pass: tried again after the wait GitHub asked for, else five
/// seconds doubling with each failure, never sooner than five seconds nor later than an hour.
/// Answers when. A body the review asked for meanwhile is owed at once, so it keeps its own time.
/// None for a merge that would wait longer than `MERGE_PATIENCE`: it is blocked instead.
async fn failed_write(
    db: &D1Database,
    row: &Row,
    failed: &github::Unwritten,
) -> worker::Result<Option<f64>> {
    let backoff = FIRST_WAIT * 2f64.powf(f64::from(row.tries.min(20)));
    let wait = failed
        .retry_after
        .map_or(backoff, |seconds| seconds as f64)
        .clamp(FIRST_WAIT, LONGEST_WAIT);
    if kind(row) == Some(Kind::Merge) && wait > MERGE_PATIENCE {
        let why = format!(
            "GitHub did not take the merge ({}). Try again.",
            answered(failed)
        );
        block(db, row, Access::Given, &why).await?;
        return Ok(None);
    }
    let tried = now() as f64;
    let at = tried + wait;
    let mut binds = key(row).to_vec();
    binds.extend([
        row.desired_hash.as_str().into(),
        at.into(),
        tried.into(),
        answered(failed).into(),
    ]);
    db.prepare(format!(
        "UPDATE outbox SET tries = tries + 1, next_at = ?7, tried_at = ?8, last_error = ?9 \
         {WHERE_KEY} AND desired_hash = ?6"
    ))
    .bind(&binds)?
    .run()
    .await?;
    Ok(Some(at))
}

/// What GitHub answered a write that failed, in a few words a page shows: its status, never
/// the path or the message, which name more than the page needs.
pub(crate) fn answered(failed: &github::Unwritten) -> String {
    match failed.status {
        Some(status) => format!("GitHub answered {status}"),
        None => "GitHub could not be reached".to_owned(),
    }
}

/// Whether GitHub refused a write over the app's access to the repository, which the
/// installation coming back or gaining permissions changes, or over the write itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Refused,
    Given,
}

/// GitHub refused the write for good: blocked with `why` until the review asks for another body,
/// or, refused over the app's access (`by`), until its installation changes (`unblock`).
async fn block(db: &D1Database, row: &Row, by: Access, why: &str) -> worker::Result<()> {
    let mut binds = key(row).to_vec();
    binds.extend([
        row.desired_hash.as_str().into(),
        why.into(),
        f64::from(u8::from(by == Access::Refused)).into(),
    ]);
    db.prepare(format!(
        "UPDATE outbox SET blocked = ?7, blocked_by_access = ?8 {WHERE_KEY} AND desired_hash = ?6"
    ))
    .bind(&binds)?
    .run()
    .await?;
    Ok(())
}

/// Every record the app's access got refused on the repositories `repos` names (a `LIKE`
/// pattern of lowercase `owner/name`) is owed again, as the app's installation there changed:
/// answers the works they are for. A body GitHub found wrong stays refused, and a merge waits for
/// its person: one asked for long ago never lands on its own.
pub(crate) async fn unblock(db: &D1Database, repos: &str) -> worker::Result<Vec<String>> {
    #[derive(Deserialize)]
    struct Unblocked {
        work: String,
    }
    let works = db
        .prepare(
            "UPDATE outbox SET blocked = NULL, tries = 0, next_at = 0 \
             WHERE repo LIKE ?1 ESCAPE '\\' AND blocked IS NOT NULL AND blocked_by_access = 1 \
             AND kind != 'merge' \
             RETURNING work",
        )
        .bind(&[repos.into()])?
        .all()
        .await?
        .results::<Unblocked>()?;
    let mut works: Vec<String> = works.into_iter().map(|u| u.work).collect();
    works.sort();
    works.dedup();
    Ok(works)
}

/// GitHub no longer holds the record the host wrote: the next send makes it again.
async fn forget(db: &D1Database, row: &Row) -> worker::Result<()> {
    db.prepare(format!(
        "UPDATE outbox SET external = NULL, sent_hash = NULL, sent_status = NULL {WHERE_KEY}"
    ))
    .bind(&key(row))?
    .run()
    .await?;
    Ok(())
}
