//! A piece of work as D1 records it, the one record of it: the work (one branch of one
//! repository), its runs and each run's checks as they stream, and its review.
//!
//! Every write to a work is a `Write` its room (`room.rs`) runs, one at a time per work: the
//! statements and the bump of the work's sequence number in one batch, then the event to every
//! page open on the work, then the review derived again when the write can move it. So pages get
//! the events in the order of their sequence numbers, a page can tell which events its snapshot
//! already holds, and the review last committed is derived from the newest state.

use std::collections::BTreeMap;

use fearlezz_proof::asked::Shown;
use fearlezz_proof::early::Early;
use fearlezz_proof::events::{
    Change, Keys, Live, Run, RunCheck, RunState, Snapshot, Source, Work, WorkChange,
};
use fearlezz_proof::look::{Item, Look};
use fearlezz_proof::notes::{Note, NoteState, Region, Side};
use fearlezz_proof::review::{self, Actions, Review, Verdict};
use fearlezz_proof::unshown::Unshown;
use fearlezz_proof::{Check, Proof, Pull};
use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wasm_bindgen::JsValue;
use worker::{D1Database, D1PreparedStatement, D1Result, Env};

use crate::evidence::Saved;
use crate::room::Pages;
use crate::{Config, early, jobs, repository, review as reviews, room};

/// How many runs a page shows, newest first, besides the CI runs of the work's head: an agent's
/// many local runs never push the runs its review is of off the page.
const RUNS_SHOWN: f64 = 20.0;

/// How many CI runs of the work's head a page shows, newest first: far more than a head's legs and
/// reruns are, so a head proven every night for a year never makes its page heavy.
const HEAD_RUNS_SHOWN: f64 = 100.0;

/// Where a page of a work is: a branch, or the pull request the work has.
pub enum Place {
    Branch(String),
    Pull(u64),
}

/// What a branch's path segments must escape: the characters a URL path gives a meaning.
const SEGMENT: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}');

/// The host's page of a work: its pull request's when it has one, its branch's otherwise. The
/// host builds every URL; the CLI never does.
pub fn page_url(config: &Config, repository: &str, branch: &str, pull: Option<u64>) -> String {
    format!(
        "{}{}",
        config.app_origin,
        page_path(repository, branch, pull)
    )
}

/// The path of a work's page on the app origin, as `page_url` names it.
pub fn page_path(repository: &str, branch: &str, pull: Option<u64>) -> String {
    match pull {
        Some(number) => format!("/{repository}/pull/{number}"),
        None => {
            let branch = utf8_percent_encode(branch, SEGMENT);
            format!("/{repository}/work/{branch}")
        }
    }
}

/// The work at a place of a repository, by its id.
pub async fn find(db: &D1Database, repo: &str, place: &Place) -> worker::Result<Option<String>> {
    let statement = match place {
        Place::Branch(branch) => db
            .prepare("SELECT id FROM works WHERE repo = ?1 AND branch = ?2")
            .bind(&[repo.into(), branch.as_str().into()])?,
        Place::Pull(number) => db
            .prepare("SELECT id FROM works WHERE repo = ?1 AND pull = ?2 ORDER BY rowid DESC")
            .bind(&[repo.into(), (*number as f64).into()])?,
    };
    statement.first(Some("id")).await
}

/// A work as stored.
#[derive(Deserialize)]
pub struct WorkRow {
    pub id: String,
    pub repository: String,
    pub branch: String,
    pub pull: Option<f64>,
    pub pull_title: Option<String>,
    pub pull_url: Option<String>,
    /// Whether it is closed, from `closed_column` where a query reads it.
    #[serde(default)]
    pub(crate) closed: f64,
}

/// The column a query of `works` (named `works` in it, as `w` or the table itself) adds for
/// `WorkRow::closed`: whether the pull request the webhook last told of is closed, or GitHub
/// said its branch is deleted. Nothing waits on a closed work any more.
pub(crate) fn closed_column(works: &str) -> String {
    format!(
        "(COALESCE((SELECT closed FROM pulls WHERE pulls.repo = {works}.repo AND pulls.number = {works}.pull), 0) \
         OR {works}.gone IS NOT NULL) AS closed"
    )
}

impl WorkRow {
    pub fn work(&self) -> Work {
        Work {
            repository: self.repository.clone(),
            branch: self.branch.clone(),
            pull: self.pull.map(|number| Pull {
                number: number as u64,
                title: self.pull_title.clone().unwrap_or_default(),
                url: self.pull_url.clone(),
            }),
            closed: self.closed != 0.0,
        }
    }
}

/// One D1 statement as data, so a write can travel to its work's room, which runs it.
#[derive(Serialize, Deserialize)]
pub struct Statement {
    sql: String,
    params: Vec<Value>,
}

impl Statement {
    /// `sql` with its `?1`, `?2`, ... bound to `params` in order: strings, numbers or null.
    pub fn new(sql: impl Into<String>, params: impl IntoIterator<Item = Value>) -> Statement {
        Statement {
            sql: sql.into(),
            params: params.into_iter().collect(),
        }
    }

    pub fn prepare(&self, db: &D1Database) -> worker::Result<D1PreparedStatement> {
        let binds: Vec<JsValue> = self
            .params
            .iter()
            .map(|param| match param {
                Value::Null => JsValue::NULL,
                Value::Bool(b) => JsValue::from(*b),
                Value::Number(n) => JsValue::from(n.as_f64().unwrap_or_default()),
                Value::String(s) => JsValue::from(s.as_str()),
                other => JsValue::from(other.to_string()),
            })
            .collect();
        db.prepare(&self.sql).bind(&binds)
    }

    /// Whether this statement answers a row: a query, or a write with `RETURNING`, which it runs.
    pub(crate) async fn answers(&self, db: &D1Database) -> worker::Result<bool> {
        let rows = self.prepare(db)?.raw::<Value>().await?;
        Ok(!rows.is_empty())
    }
}

/// A write to one work, which the work's room runs while no other write to it runs.
#[derive(Serialize, Deserialize)]
pub struct Write {
    /// What it changes, committed in one batch, with the bump of the work's sequence number
    /// when it has an event.
    pub statements: Vec<Statement>,
    /// What pages hear of it, under the sequence number it bumped to.
    pub event: Option<Event>,
    /// Whether it can move the work's review.
    pub derive: Derive,
    /// When the work should be observed by at the latest (seconds since the epoch), its cadence
    /// starting over: a run opened, so GitHub has more to say (`reconcile.rs`).
    #[serde(default)]
    pub wake: Option<f64>,
}

/// What a write tells the work's pages, settled from D1 once it is committed.
#[derive(Serialize, Deserialize)]
pub enum Event {
    /// A change of one run. A look in it reaches pages only once every picture it names is
    /// held, with its pictures' keys.
    Run { run: String, change: Box<Change> },
    /// A change of the work as a whole.
    Work(Box<WorkChange>),
    /// The CI jobs that wait for a runner, as they stand once the write is in.
    Waiting,
    /// Whether its pull request is closed, as it stands once the write is in: settled from D1,
    /// so a close and an opening that race end with pages told the state D1 holds.
    Closed,
}

impl Event {
    pub fn run(run: impl Into<String>, change: Change) -> Event {
        Event::Run {
            run: run.into(),
            change: Box::new(change),
        }
    }

    pub fn work(change: WorkChange) -> Event {
        Event::Work(Box::new(change))
    }
}

/// Whether a write derives the work's review again.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Derive {
    No,
    Review,
}

/// Runs `write` on work `work` and sends what it changed to `pages`, the work's open pages,
/// and to the repository's page. Only the work's room calls it, one write at a time, so pages
/// get events in the order of their sequence numbers and a review is derived from the state
/// the writes before it left. It never asks GitHub: the room sends what the review asks of
/// GitHub after it (`outbox.rs`). A review that cannot be derived is logged: the write is in.
pub async fn apply(env: &Env, pages: &Pages, work: &str, write: Write) -> worker::Result<()> {
    let db = env.d1("DB")?;
    commit(env, &db, pages, work, write.statements, write.event).await?;
    if write.derive != Derive::No
        && let Err(error) = reviews::refresh(env, pages, work).await
    {
        worker::console_error!("the review of work {work} was not derived again: {error}");
    }
    Ok(())
}

/// Commits `statements` and, with an event, the bump of the work's sequence number in the same
/// batch, then sends the event, settled from D1, to the work's pages and the work as it now
/// stands to its repository's pages.
pub async fn commit(
    env: &Env,
    db: &D1Database,
    pages: &Pages,
    work: &str,
    statements: Vec<Statement>,
    event: Option<Event>,
) -> worker::Result<()> {
    let mut batch = statements
        .iter()
        .map(|s| s.prepare(db))
        .collect::<worker::Result<Vec<_>>>()?;
    let Some(event) = event else {
        if !batch.is_empty() {
            db.batch(batch).await?;
        }
        return Ok(());
    };
    // In milliseconds, so works that change within one second still list in order.
    let at = js_sys::Date::now() / 1000.0;
    batch.push(
        db.prepare("UPDATE works SET seq = seq + 1, active = ?2 WHERE id = ?1 RETURNING seq")
            .bind(&[work.into(), at.into()])?,
    );
    let results = db.batch(batch).await?;
    let seq = results
        .last()
        .map(|r| r.results::<SeqRow>())
        .transpose()?
        .and_then(|rows| rows.first().map(|row| row.seq as u64))
        .ok_or_else(|| worker::Error::RustError(format!("there is no work {work}")))?;
    let live = settle(db, work, seq, event).await?;
    let new = matches!(&live, Live::Work { change, .. } if matches!(**change, WorkChange::Said(_)));
    pages
        .send(&serde_json::to_string(&live)?, new.then_some(room::SAID))
        .await;
    repository::changed(env, work).await;
    Ok(())
}

/// The event as pages get it, read once the write is in.
async fn settle(db: &D1Database, work: &str, seq: u64, event: Event) -> worker::Result<Live> {
    Ok(match event {
        Event::Run { run, change } => {
            let change = match *change {
                Change::Finished {
                    check,
                    look: Some(mut look),
                    since,
                    ..
                } => {
                    let held = held(db, &run, &look.items).await?;
                    let saved = Saved::known(db, work, [&*look]).await;
                    saved.check(&mut look, &held);
                    let (look, keys) = shown(*look, &held).unzip();
                    Change::Finished {
                        check,
                        look: look.map(Box::new),
                        keys: keys.unwrap_or_default(),
                        since,
                    }
                }
                Change::Done {
                    checks,
                    mut looks,
                    unshown,
                    ..
                } => {
                    let held = held(db, &run, looks.iter().flat_map(|look| &look.items)).await?;
                    let saved = Saved::known(db, work, &looks).await;
                    for look in &mut looks {
                        saved.check(look, &held);
                    }
                    let keys = looks
                        .iter()
                        .map(|look| (look.check.clone(), review::keys(&look.items, &held)))
                        .collect();
                    Change::Done {
                        checks,
                        looks,
                        keys,
                        unshown,
                    }
                }
                change => change,
            };
            Live::Event {
                seq,
                run,
                change: Box::new(change),
            }
        }
        Event::Work(change) => Live::Work { seq, change },
        Event::Waiting => Live::Work {
            seq,
            change: Box::new(WorkChange::Waiting {
                waiting: jobs::waiting(db, work).await?,
            }),
        },
        Event::Closed => {
            let closed: Option<f64> = db
                .prepare(format!(
                    "SELECT {} FROM works WHERE id = ?1",
                    closed_column("works")
                ))
                .bind(&[work.into()])?
                .first(Some("closed"))
                .await?;
            Live::Work {
                seq,
                change: Box::new(WorkChange::Closed {
                    closed: closed.is_some_and(|c| c != 0.0),
                }),
            }
        }
    })
}

/// A run as a snapshot shows it.
#[derive(Deserialize)]
struct ShownRun {
    id: String,
    head: String,
    base: String,
    source: String,
    state: String,
    opened: f64,
    proof: Option<String>,
}

/// Every run with its work, the one join of a run to its repository: the columns of `RunRow`,
/// and a `WHERE` on `r` and `w` follows.
pub(crate) const RUNS: &str = "SELECT r.id, r.work, w.repo, w.repository, w.branch, w.pull, r.head, r.git_ref, r.source, r.state \
     FROM runs r JOIN works w ON w.id = r.work";

/// A run with its work's repository, as the calls about one run read it.
#[derive(Deserialize)]
pub(crate) struct RunRow {
    pub id: String,
    pub work: String,
    /// The repository, lowercased, as the host keys it.
    pub repo: String,
    /// The repository as GitHub names it.
    pub repository: String,
    pub branch: String,
    pub pull: Option<f64>,
    pub head: String,
    /// Who opened it: a CI token's ref, or `local:<login>` for a person's CLI, which writes
    /// it again only with the same.
    pub git_ref: String,
    pub source: String,
    pub state: String,
}

impl RunRow {
    /// The run `id`, CI's or local, whoever may see it.
    pub(crate) async fn find(db: &D1Database, id: &str) -> worker::Result<Option<RunRow>> {
        db.prepare(format!("{RUNS} WHERE r.id = ?1"))
            .bind(&[id.into()])?
            .first(None)
            .await
    }

    pub(crate) fn source(&self) -> worker::Result<Source> {
        read(&self.source)
    }

    /// Whether it is a local run, the agent's word: never reviewed, and it never moves the
    /// work's head, its review, the check run or the pull request comment.
    pub(crate) fn local(&self) -> worker::Result<bool> {
        Ok(matches!(self.source()?, Source::Local { .. }))
    }
}

#[derive(Deserialize)]
struct CheckRow {
    run: String,
    id: String,
    started: Option<f64>,
    entry: Option<String>,
    look: Option<String>,
    since: Option<String>,
}

#[derive(Deserialize)]
struct HeldRow {
    run: String,
    path: String,
    sha256: String,
}

/// The files of run `run` that `items` name as before or after and whose bytes the host holds:
/// their SHA-256 by path, what looks need, read without the rest of the run's files. A run
/// keeps a hundred files or more, and each picture it uploads asks this of every look naming it.
pub(crate) async fn held<'a>(
    db: &D1Database,
    run: &str,
    items: impl IntoIterator<Item = &'a Item>,
) -> worker::Result<Files> {
    let paths: Vec<&String> = items
        .into_iter()
        .flat_map(|item| [&item.before, &item.after])
        .flatten()
        .collect();
    Ok(db
        .prepare(format!(
            "{} WHERE f.path IN (SELECT value FROM json_each(?2)) ORDER BY f.rank",
            held_of("r.id = ?1")
        ))
        .bind(&[run.into(), serde_json::to_string(&paths)?.into()])?
        .all()
        .await?
        .results::<HeldRow>()?
        .into_iter()
        .map(|row| (row.path, row.sha256))
        .collect())
}

/// A run's held files, by path: what a look's pictures and their keys are read from.
pub type Files = BTreeMap<String, String>;

/// The files of the runs `picks` chooses (a condition on runs `r`), a row each: `run`,
/// `path`, `sha256`, `size` and `rank`. A run's files are those its checks named as they ended
/// (`checks.files`) and those its done named (`runs.files`), each a JSON object by path; done's
/// rank above, so read in rank order the later one wins at a path. A run keeps them on the rows
/// it writes anyway, since D1 bills each row and index row a file of its own would cost.
pub(crate) fn files_of(picks: &str) -> String {
    let fields = "j.key AS path, json_extract(j.value, '$.sha256') AS sha256, \
                  json_extract(j.value, '$.size') AS size";
    format!(
        "SELECT r.id AS run, {fields}, 0 AS rank FROM runs r JOIN checks c ON c.run = r.id, \
         json_each(c.files) j WHERE {picks} \
         UNION ALL SELECT r.id AS run, {fields}, 1 AS rank FROM runs r, json_each(r.files) j \
         WHERE {picks}"
    )
}

/// The files of the runs `picks` chooses whose bytes the host holds: `run`, `path` and
/// `sha256`, for a `WHERE` on `f` and an `ORDER BY f.rank` after it.
fn held_of(picks: &str) -> String {
    format!(
        "SELECT f.run, f.path, f.sha256 FROM ({}) f JOIN runs r ON r.id = f.run \
         JOIN works w ON w.id = r.work \
         JOIN blobs b ON b.repo = w.repo AND b.sha256 = f.sha256 AND b.held",
        files_of(picks)
    )
}

/// Whether every picture a look names is held: until then a page could only show it broken,
/// so pages get a look only once its files are all in.
pub fn complete(look: &Look, held: &Files) -> bool {
    look.items
        .iter()
        .flat_map(|item| [&item.before, &item.after])
        .flatten()
        .all(|path| held.contains_key(path))
}

/// A look as pages get it: only once complete, with the keys of its pictures.
pub fn shown(look: Look, held: &Files) -> Option<(Look, Keys)> {
    if !complete(&look, held) {
        return None;
    }
    let keys = review::keys(&look.items, held);
    Some((look, keys))
}

#[derive(Deserialize)]
struct SeqRow {
    seq: f64,
}

#[derive(Deserialize)]
struct HeadRow {
    head: Option<String>,
}

#[derive(Deserialize)]
struct ReviewRow {
    review: Option<String>,
    /// What was asked, as `review::refresh` last derived it.
    asked_shown: Option<String>,
}

#[derive(Deserialize)]
struct VerdictRow {
    check_id: String,
    picture: String,
    key: String,
    login: String,
    at: f64,
    run: String,
    head: String,
}

impl VerdictRow {
    fn verdict(self) -> Verdict {
        Verdict {
            check: self.check_id,
            picture: self.picture,
            key: self.key,
            by: self.login,
            at: self.at,
            run: self.run,
            head: self.head,
        }
    }
}

/// The work's verdicts, in the order given.
const VERDICTS: &str =
    "SELECT check_id, picture, key, login, at, run, head FROM verdicts WHERE work = ?1 ORDER BY at";

/// A note as stored.
#[derive(Deserialize)]
pub struct NoteRow {
    id: String,
    pub work: String,
    check_id: String,
    picture: String,
    run: String,
    head: String,
    side: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    time: Option<f64>,
    words: String,
    login: String,
    at: f64,
    state: String,
    resolved_by: Option<String>,
    link: Option<String>,
    /// The other pictures it is on, as a JSON array; none for a note on one picture.
    also: Option<String>,
}

impl NoteRow {
    pub fn note(self) -> Note {
        Note {
            id: self.id,
            check: self.check_id,
            picture: self.picture,
            run: self.run,
            head: self.head,
            side: match self.side.as_str() {
                "before" => Side::Before,
                "both" => Side::Both,
                _ => Side::After,
            },
            region: Region {
                x: self.x,
                y: self.y,
                w: self.w,
                h: self.h,
            },
            time: self.time,
            words: self.words,
            by: self.login,
            at: self.at,
            state: if self.state == "resolved" {
                NoteState::Resolved
            } else {
                NoteState::Open
            },
            resolved_by: self.resolved_by,
            link: self.link,
            also: self
                .also
                .and_then(|a| serde_json::from_str(&a).ok())
                .unwrap_or_default(),
        }
    }
}

/// Every column of a note, as `NoteRow` reads it.
pub(crate) const NOTE_COLUMNS: &str = "id, work, check_id, picture, run, head, side, x, y, w, h, time, words, login, at, state, resolved_by, link, also";

/// The work's open notes, oldest first.
fn open_notes(db: &D1Database, work: &str) -> worker::Result<D1PreparedStatement> {
    db.prepare(format!(
        "SELECT {NOTE_COLUMNS} FROM notes WHERE work = ?1 AND state = 'open' ORDER BY at, rowid"
    ))
    .bind(&[work.into()])
}

/// The work's open notes, oldest first, read by themselves.
pub(crate) async fn notes_now(db: &D1Database, work: &str) -> worker::Result<Vec<Note>> {
    notes_of(&open_notes(db, work)?.all().await?)
}

fn notes_of(result: &D1Result) -> worker::Result<Vec<Note>> {
    Ok(result
        .results::<NoteRow>()?
        .into_iter()
        .map(NoteRow::note)
        .collect())
}

/// The runs a `WHERE` picks, as three statements of a batch: the runs, their checks, and their
/// held files; `assemble` reads their results.
fn run_statements(
    db: &D1Database,
    picks: &str,
    binds: &[JsValue],
) -> worker::Result<Vec<D1PreparedStatement>> {
    let runs = format!(
        "SELECT id, head, base, source, state, opened, proof FROM runs WHERE {picks} ORDER BY opened DESC, rowid DESC"
    );
    let ids = format!("SELECT id FROM ({runs})");
    Ok(vec![
        db.prepare(&runs).bind(binds)?,
        db.prepare(format!(
            "SELECT c.run, c.id, c.started, c.entry, c.look, c.since FROM checks c WHERE c.run IN ({ids}) ORDER BY c.position"
        ))
        .bind(binds)?,
        db.prepare(format!(
            "{} ORDER BY f.rank",
            held_of(&format!("r.id IN ({ids})"))
        ))
        .bind(binds)?,
    ])
}

/// What `proof`, of a run from `source`, does not show, in the proof model's words, as the CLI
/// and the job summary say it. The proof of a gate comes without its legs' looks: one too old to
/// say whether a picture changed is not taken to say that nothing shows its claim.
pub(crate) fn unshown(source: &Source, proof: &Proof) -> Vec<fearlezz_proof::Item> {
    let unsure = matches!(source, Source::Ci { gate: true, .. }) && proof.seen.is_none();
    proof
        .unshown()
        .iter()
        .filter(|u| !(unsure && u.is_claim()))
        .map(Unshown::item)
        .collect()
}

/// Runs as `assemble` reads them, newest first, each with its proof once done.
struct Read {
    runs: Vec<(Run, Option<Proof>)>,
    /// Whether the films their evidence is checked against could not be read, so all of it is
    /// left out for now.
    unread: bool,
}

/// The runs of work `work` that `run_statements` read, newest first, each with its proof once
/// done, with only the evidence of a film that varies by itself that is of files the host knows.
async fn assemble(db: &D1Database, work: &str, results: &[D1Result]) -> worker::Result<Read> {
    let [runs, checks, held] = results else {
        return Err(worker::Error::RustError(
            "D1 answered another number of results".into(),
        ));
    };
    let checks = checks.results::<CheckRow>()?;
    let held = held.results::<HeldRow>()?;
    let mut read_back = runs
        .results::<ShownRun>()?
        .into_iter()
        .map(|run| {
            let files: Files = held
                .iter()
                .filter(|h| h.run == run.id)
                .map(|h| (h.path.clone(), h.sha256.clone()))
                .collect();
            let checks = checks
                .iter()
                .filter(|c| c.run == run.id)
                .map(|c| {
                    let look = c.look.as_deref().map(read::<Look>).transpose()?;
                    let (look, keys) = look.and_then(|l| shown(l, &files)).unzip();
                    Ok(RunCheck {
                        id: c.id.clone(),
                        started: c.started,
                        entry: c.entry.as_deref().map(read::<Check>).transpose()?,
                        look,
                        keys: keys.unwrap_or_default(),
                        since: c
                            .since
                            .as_deref()
                            .map(read)
                            .transpose()?
                            .unwrap_or_default(),
                    })
                })
                .collect::<worker::Result<Vec<_>>>()?;
            let proof = run.proof.as_deref().map(read::<Proof>).transpose()?;
            Ok((
                Run {
                    source: read(&run.source)?,
                    state: state(&run.state),
                    id: run.id,
                    head: run.head,
                    base: run.base,
                    opened: run.opened,
                    checks,
                    unshown: Vec::new(),
                },
                proof,
                files,
            ))
        })
        .collect::<worker::Result<Vec<_>>>()?;
    let looks = read_back.iter().flat_map(|(run, proof, _)| {
        let of_checks = run.checks.iter().filter_map(|c| c.look.as_ref());
        of_checks.chain(proof.iter().flat_map(|p| &p.looks))
    });
    let saved = Saved::known(db, work, looks).await;
    for (run, proof, files) in &mut read_back {
        for look in run.checks.iter_mut().filter_map(|c| c.look.as_mut()) {
            saved.check(look, files);
        }
        for look in proof.iter_mut().flat_map(|p| &mut p.looks) {
            saved.check(look, files);
        }
    }
    Ok(Read {
        runs: read_back
            .into_iter()
            .map(|(run, proof, _)| (run, proof))
            .collect(),
        unread: saved.unread,
    })
}

/// The proof of a gate, for what its legs' looks say of it.
pub(crate) struct Gate<'a> {
    pub run: &'a str,
    pub head: &'a str,
    pub proof: &'a mut Proof,
}

/// Lets each of `gates` of work `work` hear its legs (`Proof::hear_legs`), whose looks are read
/// for it: once for all of them, at most `HEAD_RUNS_SHOWN` CI runs of their heads, and only for a
/// gate whose word alone makes a warning. That is all it is for, so it never fails: what goes
/// wrong is logged and each gate keeps its word, as one with no leg among those runs does.
pub(crate) async fn hear_legs(db: &D1Database, work: &str, mut gates: Vec<Gate<'_>>) {
    gates.retain(|gate| {
        gate.proof.seen == Some(false) && gate.proof.unshown().iter().any(Unshown::is_claim)
    });
    if gates.is_empty() {
        return;
    }
    let mut heads: Vec<&str> = gates.iter().map(|gate| gate.head).collect();
    heads.sort_unstable();
    heads.dedup();
    let runs = match ci_runs(db, work, &heads).await {
        Ok(runs) => runs,
        Err(error) => {
            worker::console_error!(
                "a gate of work {work} is not judged by its legs, which could not be read: {error}"
            );
            return;
        }
    };
    for gate in gates {
        let older = runs.iter().map(|(run, _)| run);
        let older = older.skip_while(|run| run.id != gate.run).skip(1);
        gate.proof.hear_legs(gate.head, older);
    }
}

/// The newest `HEAD_RUNS_SHOWN` CI runs of `heads` of work `work`, newest first.
/// By the index of heads: the one of works, which SQLite would take for the order, reads every
/// run of the work, and an agent's local runs may be many.
async fn ci_runs(
    db: &D1Database,
    work: &str,
    heads: &[&str],
) -> worker::Result<Vec<(Run, Option<Proof>)>> {
    let statements = run_statements(
        db,
        "id IN (SELECT id FROM runs INDEXED BY runs_by_head WHERE work = ?1 \
         AND head IN (SELECT value FROM json_each(?2)) \
         AND json_extract(source, '$.kind') = 'ci' ORDER BY opened DESC, rowid DESC LIMIT ?3)",
        &[
            work.into(),
            serde_json::to_string(heads)?.into(),
            HEAD_RUNS_SHOWN.into(),
        ],
    )?;
    let read = assemble(db, work, &db.batch(statements).await?).await?;
    if read.unread {
        return Err(worker::Error::RustError(
            "the evidence in their looks could not be checked".into(),
        ));
    }
    Ok(read.runs)
}

/// Says of each of `runs`, those a page of work `work` shows, what its proof does not show. The
/// CI runs of its head `head` are all among them, but the legs of an earlier head's gate may be
/// older than the ones a page shows.
async fn say_unshown(
    db: &D1Database,
    work: &str,
    head: Option<&str>,
    runs: &mut [(Run, Option<Proof>)],
) {
    for at in 0..runs.len() {
        let (newer, older) = runs.split_at_mut(at + 1);
        if let Some((run, Some(proof))) = newer.last_mut() {
            proof.hear_legs(&run.head, older.iter().map(|(run, _)| run));
        }
    }
    if runs.len() as f64 >= RUNS_SHOWN {
        let earlier = runs
            .iter_mut()
            .filter(|(run, _)| Some(run.head.as_str()) != head);
        let gates = earlier.filter_map(|(run, proof)| {
            Some(Gate {
                run: &run.id,
                head: &run.head,
                proof: proof.as_mut()?,
            })
        });
        hear_legs(db, work, gates.collect()).await;
    }
    for (run, proof) in runs {
        if let Some(proof) = proof {
            run.unshown = unshown(&run.source, proof);
        }
    }
}

/// Everything a page needs of a work, read in one batch so it is one consistent moment: the
/// work, its newest runs with their checks, its review, verdicts and waiting jobs, and the
/// sequence number of the last event it holds.
pub async fn snapshot(db: &D1Database, work: &str) -> worker::Result<Option<Snapshot>> {
    let mut statements = vec![
        db.prepare(
            format!("SELECT id, repository, branch, pull, pull_title, pull_url, {}, seq, review, asked_shown, head FROM works WHERE id = ?1", closed_column("works")),
        )
        .bind(&[work.into()])?,
        db.prepare(VERDICTS).bind(&[work.into()])?,
        jobs::statement(db, work)?,
        open_notes(db, work)?,
        early::statement(db, work)?,
    ];
    statements.extend(run_statements(
        db,
        "id IN (SELECT id FROM runs WHERE work = ?1 ORDER BY opened DESC, rowid DESC LIMIT ?2) \
         OR id IN (SELECT id FROM runs WHERE work = ?1 AND head = (SELECT head FROM works WHERE id = ?1) \
         AND json_extract(source, '$.kind') = 'ci' ORDER BY opened DESC, rowid DESC LIMIT ?3)",
        &[work.into(), RUNS_SHOWN.into(), HEAD_RUNS_SHOWN.into()],
    )?);
    let results = db.batch(statements).await?;
    let [works, verdicts, waiting, notes, yeses, runs @ ..] = results.as_slice() else {
        return Err(worker::Error::RustError(
            "D1 answered another number of results".into(),
        ));
    };
    let Some(row) = works.results::<WorkRow>()?.into_iter().next() else {
        return Ok(None);
    };
    let seq = works
        .results::<SeqRow>()?
        .first()
        .map_or(0, |s| s.seq as u64);
    let (review, asked) = works
        .results::<ReviewRow>()?
        .into_iter()
        .next()
        .map(|r| (r.review, r.asked_shown))
        .unwrap_or_default();
    let review = review
        // Its title is derived again, so a review stored before the host sent one has it too.
        .map(|r| read::<Review>(&r).map(Review::titled))
        .transpose()?;
    let head = works
        .results::<HeadRow>()?
        .into_iter()
        .next()
        .and_then(|r| r.head);
    let verdicts = verdicts
        .results::<VerdictRow>()?
        .into_iter()
        .map(VerdictRow::verdict)
        .collect();
    let mut runs = assemble(db, work, runs).await?.runs;
    say_unshown(db, work, head.as_deref(), &mut runs).await;
    Ok(Some(Snapshot {
        seq,
        work: row.work(),
        runs: runs.into_iter().map(|(run, _)| run).collect(),
        review,
        what_for: asked
            .and_then(|a| told::<Option<Shown>>("what was asked", &a))
            .flatten(),
        verdicts,
        early: early::yeses(yeses)?,
        waiting: jobs::read(waiting)?,
        notes: notes_of(notes)?,
    }))
}

/// What a work's review is derived from: its runs of `head`, newest first, with their
/// proofs, what GitHub Actions said of their jobs, its verdicts and its open notes.
pub struct OfHead {
    pub runs: Vec<(Run, Option<Proof>)>,
    /// Whether evidence in them was left out only because it could not be checked ([`Read`]).
    pub unread: bool,
    /// The leg of each CI run GitHub named (`jobs::legs`), the attempts that ended and those
    /// of a proof workflow (`jobs::ended`), the names of each attempt's jobs (`jobs::names`),
    /// the base GitHub said the head conflicts with and whether its pull request is a draft
    /// (`reconcile::observe`).
    pub actions: Actions,
    pub verdicts: Vec<Verdict>,
    /// The early yeses on its stills, each with the CI runs it counts for (`early.rs`).
    pub early: Vec<Early>,
    pub notes: Vec<Note>,
}

#[derive(Deserialize)]
struct PullRow {
    /// The base branch its head conflicts with.
    conflict: Option<String>,
    draft: f64,
}

pub async fn of_head(db: &D1Database, work: &str, head: &str) -> worker::Result<OfHead> {
    let mut statements = vec![
        db.prepare(VERDICTS).bind(&[work.into()])?,
        open_notes(db, work)?,
        jobs::legs_statement(db, work, head)?,
        jobs::attempts_statement(db, work, head)?,
        jobs::jobs_statement(db, work, head)?,
        db.prepare(
            "SELECT CASE WHEN mergeable = 0 THEN base END AS conflict, draft FROM works \
             WHERE id = ?1 AND head = ?2",
        )
        .bind(&[work.into(), head.into()])?,
        early::statement(db, work)?,
    ];
    // The head's runs, the runs open notes were made on, to tell whether a picture changed
    // since its note, and the runs verdicts were given on, whose inputs a verdict holds on.
    statements.extend(run_statements(
        db,
        "work = ?1 AND (head = ?2 OR id IN (SELECT run FROM notes WHERE work = ?1 AND state = 'open') \
         OR id IN (SELECT run FROM verdicts WHERE work = ?1))",
        &[work.into(), head.into()],
    )?);
    let results = db.batch(statements).await?;
    let [
        verdicts,
        notes,
        legs,
        attempts,
        head_jobs,
        pull,
        yeses,
        runs @ ..,
    ] = results.as_slice()
    else {
        return Err(worker::Error::RustError(
            "D1 answered another number of results".into(),
        ));
    };
    let verdicts = verdicts
        .results::<VerdictRow>()?
        .into_iter()
        .map(VerdictRow::verdict)
        .collect();
    let pull = pull.results::<PullRow>()?.into_iter().next();
    let Read { runs, unread } = assemble(db, work, runs).await?;
    Ok(OfHead {
        runs,
        unread,
        actions: Actions {
            legs: jobs::legs(legs)?,
            attempts: jobs::attempts(attempts)?,
            jobs: jobs::jobs(head_jobs)?,
            draft: pull.as_ref().is_some_and(|p| p.draft != 0.0),
            conflict: pull.and_then(|p| p.conflict),
        },
        verdicts,
        early: early::yeses(yeses)?,
        notes: notes_of(notes)?,
    })
}

/// A run's state as stored.
pub fn state(word: &str) -> RunState {
    match word {
        "done" => RunState::Done,
        "cancelled" => RunState::Cancelled,
        _ => RunState::Running,
    }
}

/// JSON the host stored that only tells, so one that does not read back (another version wrote it)
/// is logged and left out: it never keeps a page from opening or a review from moving.
pub(crate) fn told<T: serde::de::DeserializeOwned>(what: &str, json: &str) -> Option<T> {
    read(json)
        .inspect_err(|error| worker::console_error!("{what} was left out: {error}"))
        .ok()
}

/// JSON the host stored, read back.
pub fn read<T: serde::de::DeserializeOwned>(json: &str) -> worker::Result<T> {
    serde_json::from_str(json)
        .map_err(|e| worker::Error::RustError(format!("a stored record does not read back: {e}")))
}
