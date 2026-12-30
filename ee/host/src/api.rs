//! The protocol, version 2: CI, or a signed in CLI, asks whether its repository is installed,
//! opens a run before any check runs, says when each check starts and ends with the files it
//! made, sends the blobs the host lacks, asks whether an admin accepted what its change weakens,
//! and closes the run with `proof.json`. Every write is a `work::Write` the work's room runs,
//! one at a time, landing in D1 and then going to the pages open on the work.
//!
//! CI writes with its OIDC token, which acts for one repository and ref. A person's CLI writes
//! with its host token (`cli.rs`), and only that person's local runs of repositories they may
//! write: a local run is the agent's word, so it never moves the work's head, its review, the
//! GitHub check run or the pull request comment.

use fearlezz_proof::events::{
    Accepted, Change, Closed, Done, Files, Keys, Missing, Open, Opened, Run, RunCheck, RunState,
    Source, Step, Weakened,
};
use fearlezz_proof::look::Look;
use fearlezz_proof::{Check, Ran, SCHEMA};
use serde::Deserialize;
use serde_json::{Value, json};
use wasm_bindgen::JsValue;
use worker::{D1Database, Data, Env, Request, Response};

use crate::access::{self, Action, Person, Viewer};
use crate::oidc::{self, Token};
use crate::work::{self, Derive, Event, RUNS, RunRow, Statement, WorkRow, Write};
use crate::{
    Answer, Config, Refusal, cli, crypto, early, evidence, files, github, now, reconcile, review,
    room, shown,
};

/// Who writes a run.
enum Writer {
    /// A CI job, by its OIDC token: one repository and ref.
    Ci(Token),
    /// A person's CLI, by its host token: their own local runs.
    Local(Person),
}

impl Writer {
    /// The writer of the request: a CLI token when it carries one, CI's OIDC token otherwise.
    async fn of(req: &Request, env: &Env, config: &Config) -> Result<Writer, Refusal> {
        if cli::carries(req)? {
            return Ok(Writer::Local(cli::person(req, env, config).await?));
        }
        Ok(Writer::Ci(oidc::check(req, env, config).await?))
    }

    /// What a run it opens is kept under (`runs.git_ref`): only a writer with the same writes
    /// it again. A CI token's ref, or the person's login for a local run.
    fn git_ref(&self) -> String {
        match self {
            Writer::Ci(token) => token.git_ref.clone(),
            Writer::Local(person) => format!("local:{}", person.login.to_lowercase()),
        }
    }
}

/// Refuses a person who may not send local runs of `repository`.
async fn may_write(
    env: &Env,
    config: &Config,
    person: &Person,
    repository: &str,
) -> Result<(), Refusal> {
    let viewer = Viewer::Person(person);
    access::can(env, config, viewer, Action::LocalRun, repository).await
}

pub async fn installed(req: &Request, env: &Env, config: &Config) -> Answer {
    let repo = match Writer::of(req, env, config).await? {
        Writer::Ci(token) => token.repo(),
        // A CLI token speaks for a person, who names the repository they would send.
        Writer::Local(person) => {
            let url = req.url()?;
            let repository = url
                .query_pairs()
                .find(|(name, _)| name == "repository")
                .map(|(_, value)| value.into_owned())
                .filter(|r| r.split('/').count() == 2)
                .ok_or_else(|| Refusal::new(400, "name the repository: ?repository=owner/name"))?;
            may_write(env, config, &person, &repository).await?;
            repository.to_lowercase()
        }
    };
    let answer = match github::installation(config, &repo).await? {
        Some(_) => json!({"installed": true}),
        None => json!({"installed": false, "install": config.install_url}),
    };
    Ok(Response::from_json(&answer)?)
}

/// Whether CI opened a run of the commit a run names (`excluded.head`) before, in the write that
/// opens it: opening a run moves a work only to a commit CI had not run yet, so running an older one
/// again never takes it back. A local run is the developer's word and says nothing here.
const CI_RAN: &str = "EXISTS (SELECT 1 FROM runs WHERE work = works.id AND head = excluded.head \
     AND json_extract(source, '$.kind') = 'ci')";

pub async fn open(mut req: Request, env: &Env, config: &Config) -> Answer {
    cli::takes(&req, config)?;
    let writer = Writer::of(&req, env, config).await?;
    let mut open: Open = req
        .json()
        .await
        .map_err(|e| Refusal::new(400, format!("send the run as protocol 2 opens it: {e}")))?;
    let repository = match &writer {
        Writer::Ci(token) => {
            ci_may_open(token, &open)?;
            // Which workflow run is newer decides whose accept counts: only GitHub says it.
            if let Source::Ci { turn, .. } = &mut open.source {
                turn.clone_from(&token.turn);
            }
            token.repository.clone()
        }
        Writer::Local(person) => {
            if !matches!(open.source, Source::Local { .. }) {
                return Err(Refusal::new(400, "a CLI token opens only a local run"));
            }
            if open.pull.is_some() {
                return Err(Refusal::new(
                    400,
                    "a local run names no pull request; its work is found by its branch",
                ));
            }
            if open.repository.split('/').count() != 2 {
                return Err(Refusal::new(400, "name the repository as owner/name"));
            }
            may_write(env, config, person, &open.repository).await?;
            // Who ran it is the token's word, not the run's.
            open.source = Source::Local {
                login: person.login.clone(),
            };
            open.repository.clone()
        }
    };
    let repo = repository.to_lowercase();
    if github::installation(config, &repo).await?.is_none() {
        return Err(Refusal::new(
            403,
            format!(
                "the Fearlezz app is not installed on {repository}: {}",
                config.install_url
            ),
        ));
    }

    let db = env.d1("DB")?;
    let local = matches!(writer, Writer::Local(_));
    let pull = open.pull.as_ref();
    // A work is one branch; the pull request it gets is kept once a run names one. A local run
    // finds or makes the work and changes nothing of it but this: its head is what CI and GitHub
    // say. Any run of the branch opens its work again if GitHub said the branch was deleted. What
    // GitHub said of merging the head before says nothing of a new one.
    let statement = if local {
        db.prepare(
            "INSERT INTO works (id, repo, repository, branch) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (repo, branch) DO UPDATE SET gone = NULL \
             RETURNING id, repository, branch, pull, pull_title, pull_url",
        )
        .bind(&[
            crypto::random_id()?.into(),
            repo.as_str().into(),
            repository.as_str().into(),
            open.branch.as_str().into(),
        ])?
    } else {
        db.prepare(format!(
            "INSERT INTO works (id, repo, repository, branch, pull, pull_title, pull_url, head, head_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
             ON CONFLICT (repo, branch) DO UPDATE SET repository = excluded.repository, \
             asked_shown = CASE WHEN works.pull IS COALESCE(excluded.pull, works.pull) THEN works.asked_shown ELSE 'null' END, \
             pull = COALESCE(excluded.pull, works.pull), pull_title = COALESCE(excluded.pull_title, works.pull_title), \
             pull_url = COALESCE(excluded.pull_url, works.pull_url), gone = NULL, \
             head_at = CASE WHEN works.head IS NOT excluded.head AND NOT {CI_RAN} \
               THEN excluded.head_at ELSE works.head_at END, \
             mergeable = CASE WHEN works.head IS NOT excluded.head AND NOT {CI_RAN} \
               THEN NULL ELSE works.mergeable END, \
             head = CASE WHEN works.head IS NULL OR NOT {CI_RAN} \
               THEN excluded.head ELSE works.head END \
             RETURNING id, repository, branch, pull, pull_title, pull_url",
        ))
        .bind(&[
            crypto::random_id()?.into(),
            repo.as_str().into(),
            repository.as_str().into(),
            open.branch.as_str().into(),
            pull.map_or(JsValue::NULL, |p| (p.number as f64).into()),
            pull.map_or(JsValue::NULL, |p| p.title.as_str().into()),
            pull.and_then(|p| p.url.as_deref())
                .map_or(JsValue::NULL, JsValue::from),
            open.head.as_str().into(),
            (now() as f64).into(),
        ])?
    };
    let work: WorkRow = statement
        .first(None)
        .await?
        .ok_or_else(|| worker::Error::RustError("D1 kept no work".into()))?;

    let id = crypto::random_id()?;
    let opened = now() as f64;
    let source = serde_json::to_string(&open.source)?;
    let mut planned: Vec<&String> = Vec::new();
    for check in &open.checks {
        if !planned.contains(&check) {
            planned.push(check);
        }
    }
    // The event and commit CI's token names, which showcase pictures ask for; none for a local run.
    let (event, sha) = match &writer {
        Writer::Ci(token) => (token.event.as_str().into(), token.sha.as_str().into()),
        Writer::Local(_) => (Value::Null, Value::Null),
    };
    let mut statements = vec![Statement::new(
        "INSERT INTO runs (id, work, git_ref, head, base, source, state, opened, touched, event, sha) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'running', ?7, ?7, ?8, ?9)",
        [
            id.as_str().into(),
            work.id.as_str().into(),
            writer.git_ref().into(),
            open.head.as_str().into(),
            open.base.as_str().into(),
            source.into(),
            opened.into(),
            event,
            sha,
        ],
    )];
    // Again with the run: the room may have kept meanwhile that the branch was gone, as GitHub said
    // before it was pushed again (`reconcile::observe`), and never asks about a branch that is.
    statements.push(Statement::new(
        "UPDATE works SET gone = NULL WHERE id = ?1",
        [work.id.as_str().into()],
    ));
    for (position, check) in planned.iter().enumerate() {
        statements.push(Statement::new(
            "INSERT INTO checks (run, id, position) VALUES (?1, ?2, ?3)",
            [id.as_str().into(), check.as_str().into(), position.into()],
        ));
    }

    let run = Run {
        id: id.clone(),
        head: open.head,
        base: open.base,
        source: open.source,
        state: RunState::Running,
        opened,
        checks: planned
            .into_iter()
            .map(|check| RunCheck {
                id: check.clone(),
                started: None,
                entry: None,
                look: None,
                keys: Keys::new(),
                since: Default::default(),
            })
            .collect(),
        unshown: Vec::new(),
    };
    let change = Change::Opened {
        work: work.work(),
        run,
    };
    let write = Write {
        statements,
        event: Some(Event::run(id.as_str(), change)),
        // GitHub has more to say of a CI run now (its job names its leg); a local run is closed
        // once it goes silent.
        wake: Some(
            opened
                + if local {
                    reconcile::SILENT_SECONDS + 1.0
                } else {
                    0.0
                },
        ),
        derive: if local { Derive::No } else { Derive::Review },
    };
    room::write(env, &work.id, &write).await?;
    let url = work::page_url(
        config,
        &work.repository,
        &work.branch,
        work.pull.map(|n| n as u64),
    );
    let answer = Opened { run: id, url };
    Ok(Response::from_json(&answer)?.with_status(201))
}

/// Refuses a run CI's token may not open: one of another repository or ref, or not CI's.
fn ci_may_open(token: &Token, open: &Open) -> Result<(), Refusal> {
    if open.repository.to_lowercase() != token.repo() {
        return Err(Refusal::new(403, "the token is for another repository"));
    }
    if !matches!(open.source, Source::Ci { .. }) {
        return Err(Refusal::new(400, "an OIDC token opens only a CI run"));
    }
    let allowed = match &open.pull {
        Some(pull) => token.is_for_pull(pull.number, &open.branch),
        None => token.is_for_branch(&open.branch),
    };
    if !allowed {
        let what = match &open.pull {
            Some(pull) => format!("pull request {} from {}", pull.number, open.branch),
            None => format!("a push of {}", open.branch),
        };
        return Err(Refusal::new(
            403,
            format!("the token is for {}, not {what}", token.git_ref),
        ));
    }
    of_its_attempt(token, &open.source)
}

/// Refuses a token of another workflow run or attempt than `source` names: a ref has many, and
/// each speaks only for itself. One that names none is refused with `401`.
fn of_its_attempt(token: &Token, source: &Source) -> Result<(), Refusal> {
    let attempt = token
        .attempt
        .ok_or_else(|| oidc::refused("it names no workflow run and attempt"))?;
    if attempt.ran(source) {
        return Ok(());
    }
    Err(Refusal::new(
        403,
        format!(
            "the token is for attempt {} of workflow run {}, not the one this run is of",
            attempt.run_attempt, attempt.run_id
        ),
    ))
}

/// The run `id`, when the writer may write it. Only a CI token of the run's own repository
/// finds a CI run, and only one for the same ref (the same pull request, or the same pushed
/// branch), workflow run and attempt may write it; a person's CLI finds only their own local
/// runs, while they may write the repository. A closed run takes nothing more.
async fn writable(
    env: &Env,
    config: &Config,
    db: &D1Database,
    writer: &Writer,
    id: &str,
) -> Result<RunRow, Refusal> {
    let row = owned(env, config, db, writer, id).await?;
    if let Writer::Ci(token) = writer {
        of_its_attempt(token, &row.source()?)?;
    }
    if work::state(&row.state) != RunState::Running {
        return Err(closed());
    }
    Ok(row)
}

fn closed() -> Refusal {
    Refusal::new(409, "the run is closed; open another")
}

/// Answers a row while CI run `id` still runs: it may end between what `writable` read and a
/// write, and what it ended with is never changed after. A local run is held to more (`shown.rs`).
fn running(id: &str) -> Statement {
    Statement::new(
        "SELECT 1 FROM runs WHERE id = ?1 AND state = 'running'",
        [id.into()],
    )
}

/// Runs `write` to run `run` only when `keeps` answers a row in the work's room.
async fn write_keeping(
    env: &Env,
    run: &RunRow,
    keeps: Statement,
    write: &Write,
) -> Result<(), Refusal> {
    if room::write_if(env, &run.work, keeps, write).await? {
        Ok(())
    } else if run.local()? {
        Err(Refusal::new(
            409,
            "the run is closed, or this says other than what it already showed, which a person may be looking at; open another",
        ))
    } else {
        Err(closed())
    }
}

/// The run `id`, when the writer may read what it says, open or closed: what `writable` finds
/// before it asks whether the writer is of its workflow run and attempt and whether the run
/// still takes writes.
async fn owned(
    env: &Env,
    config: &Config,
    db: &D1Database,
    writer: &Writer,
    id: &str,
) -> Result<RunRow, Refusal> {
    let select = format!("{RUNS} WHERE r.id = ?1");
    let row: Option<RunRow> = match writer {
        Writer::Ci(token) => {
            db.prepare(format!("{select} AND w.repo = ?2"))
                .bind(&[id.into(), token.repo().as_str().into()])?
                .first(None)
                .await?
        }
        Writer::Local(_) => {
            db.prepare(format!("{select} AND r.git_ref = ?2"))
                .bind(&[id.into(), writer.git_ref().as_str().into()])?
                .first(None)
                .await?
        }
    };
    let row = row.ok_or_else(|| Refusal::new(404, "no such run for this repository"))?;
    match writer {
        Writer::Ci(token) if row.git_ref != token.git_ref => {
            return Err(Refusal::new(
                403,
                format!(
                    "the token is for {}, not {}, which opened this run",
                    token.git_ref, row.git_ref
                ),
            ));
        }
        Writer::Ci(_) => {}
        Writer::Local(person) => may_write(env, config, person, &row.repository).await?,
    }
    Ok(row)
}

/// The statement that notes a run just said something, for the rule that closes a silent
/// local run: every write for a run counts, a blob upload too (`touch_naming`).
fn touch(run: &str) -> Statement {
    Statement::new(
        "UPDATE runs SET touched = ?2 WHERE id = ?1",
        [run.into(), now().into()],
    )
}

/// Notes that the writer's open runs of `repo` whose checks name the blob `sha256` just said
/// something: a run sending large films for an hour is busy, not silent. A run touched within
/// the last minute is left as it is: an hour of silence is the rule, and each upload of a run's
/// many pictures would otherwise write it twice.
async fn touch_naming(
    db: &D1Database,
    writer: &Writer,
    repo: &str,
    sha256: &str,
) -> worker::Result<()> {
    // Starts from the runs still running and silent for a minute (`runs_by_state`), few at
    // any time; CROSS JOIN keeps that order.
    db.prepare(
        "UPDATE runs SET touched = ?3 WHERE id IN (SELECT r.id FROM runs r \
         CROSS JOIN works w ON w.id = r.work \
         WHERE r.state = 'running' AND r.touched < ?3 - 60 AND r.git_ref = ?1 AND w.repo = ?2 \
         AND EXISTS (SELECT 1 FROM checks c, json_each(c.files) j WHERE c.run = r.id \
         AND json_extract(j.value, '$.sha256') = ?4))",
    )
    .bind(&[
        writer.git_ref().as_str().into(),
        repo.into(),
        (now() as f64).into(),
        sha256.into(),
    ])?
    .run()
    .await?;
    Ok(())
}

pub async fn step(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let writer = Writer::of(&req, env, config).await?;
    let step: Step = req
        .json()
        .await
        .map_err(|e| Refusal::new(400, format!("send a check's start or end: {e}")))?;
    let db = env.d1("DB")?;
    let run = writable(env, config, &db, &writer, id).await?;
    // A check the run did not plan joins at the end.
    let place = "(SELECT COALESCE(MAX(position), -1) + 1 FROM checks WHERE run = ?1)";
    let (mut statements, change, files, keeps) = match step {
        Step::Started { check } => {
            refuse_empty(&check)?;
            let at = now() as f64;
            let statement = Statement::new(
                format!(
                    "INSERT INTO checks (run, id, position, started) VALUES (?1, ?2, {place}, ?3) \
                     ON CONFLICT (run, id) DO UPDATE SET started = excluded.started"
                ),
                [id.into(), check.as_str().into(), at.into()],
            );
            (
                vec![statement],
                Change::Started { check, at },
                Files::new(),
                running(id),
            )
        }
        Step::Finished {
            check,
            files,
            look,
            since,
        } => {
            refuse_empty(&check.id)?;
            refuse_bad_files(&files)?;
            refuse_bad_paths(look.as_deref())?;
            if let Some(look) = &look
                && look.check != check.id
            {
                return Err(Refusal::new(
                    400,
                    format!("the look is of {}, not of {}", look.check, check.id),
                ));
            }
            let keeps = if run.local()? {
                shown::check_keeps(id, &check.id, look.as_deref(), &files)?
            } else {
                running(id)
            };
            let mut statements = vec![finished(id, &check, &files)?];
            statements.extend(want(&run.repo, &files)?);
            if let Some(look) = &look {
                statements.push(record_look(id, look)?);
            }
            if !since.is_empty() {
                statements.push(Statement::new(
                    "UPDATE checks SET since = ?3 WHERE run = ?1 AND id = ?2",
                    [
                        id.into(),
                        check.id.as_str().into(),
                        serde_json::to_string(&since)?.into(),
                    ],
                ));
            }
            let change = Change::Finished {
                check: *check,
                look,
                keys: Keys::new(),
                since,
            };
            (statements, change, files, keeps)
        }
    };
    statements.push(touch(id));
    // A look moves the review once its pictures are all in, which the room tells. A failure
    // moves where what was asked stands, before its run ends.
    let moves = matches!(&change, Change::Finished { check, look, .. }
        if look.is_some() || check.outcome == Ran::Failed);
    let write = Write {
        statements,
        event: Some(Event::run(id, change)),
        wake: None,
        derive: if moves && !run.local()? {
            Derive::Review
        } else {
            Derive::No
        },
    };
    write_keeping(env, &run, keeps, &write).await?;
    let missing = lacks(&db, &run.repo, &files).await?;
    Ok(Response::from_json(&Missing { missing })?)
}

/// `POST /api/v2/runs/<run>/weakenings`: a CI run asks, before it judges what its change
/// weakens, whether an admin accepted exactly that at its head. `200 {"accepted": <accept> |
/// null}`; a local run is refused, since it is never reviewed. It only reads, so a closed run
/// answers too: the gate of a split proof asks through a leg's run, which said done.
pub async fn weakenings(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let writer = Writer::of(&req, env, config).await?;
    let ask: Weakened = req
        .json()
        .await
        .map_err(|e| Refusal::new(400, format!("send {{\"weakened\": [...]}}: {e}")))?;
    let db = env.d1("DB")?;
    let run = owned(env, config, &db, &writer, id).await?;
    if run.local()? {
        return Err(Refusal::new(
            409,
            "a local run is never reviewed, so nothing it weakens is accepted",
        ));
    }
    let accepted = review::accept(&db, &run.work, &run.head)
        .await?
        .filter(|a| a.covers(&run.head, &ask.weakened));
    Ok(Response::from_json(&Accepted { accepted })?)
}

/// `GET /api/v2/runs/<run>/approved`: the pictures a person said something about in the run's
/// work, by check and picture name ([`review::Approved`](fearlezz_proof::review::Approved)),
/// which the run compares its own pictures with. Each key is a file the run fetches from
/// `/api/v2/runs/<run>/blobs/<key>`; a gone picture's key names none.
pub(crate) async fn approved(req: &Request, env: &Env, config: &Config, id: &str) -> Answer {
    let writer = Writer::of(req, env, config).await?;
    let db = env.d1("DB")?;
    let run = owned(env, config, &db, &writer, id).await?;
    let of = work::of_head(&db, &run.work, &run.head).await?;
    let approved = fearlezz_proof::review::approved(&of.runs, &of.verdicts, &of.notes);
    Ok(Response::from_json(&approved)?)
}

/// `GET /api/v2/runs/<run>/blobs/<sha256>`: a file the run's repository holds, by its SHA-256,
/// for the run to compare a picture with one a person approved. Only a token of the run's
/// repository and ref may ask, and only for that repository's files; `404` for any other.
pub(crate) async fn approved_blob(
    req: &Request,
    env: &Env,
    config: &Config,
    id: &str,
    sha256: &str,
) -> Answer {
    let writer = Writer::of(req, env, config).await?;
    let db = env.d1("DB")?;
    let run = owned(env, config, &db, &writer, id).await?;
    if !is_sha256(sha256) {
        return Err(Refusal::new(404, "no such file"));
    }
    let body = files::body(env, &files::blob_key(&run.repo, sha256), None).await?;
    let headers = worker::Headers::new();
    headers.set("Content-Type", "application/octet-stream")?;
    headers.set("Cache-Control", "no-store")?;
    Ok(Response::from_body(body)?.with_headers(headers))
}

/// The statement that records a check's entry, adding the check when the run did not plan it.
fn entry(run: &str, check: &Check) -> worker::Result<Statement> {
    let place = "(SELECT COALESCE(MAX(position), -1) + 1 FROM checks WHERE run = ?1)";
    Ok(Statement::new(
        format!(
            "INSERT INTO checks (run, id, position, entry) VALUES (?1, ?2, {place}, ?3) \
             ON CONFLICT (run, id) DO UPDATE SET entry = excluded.entry"
        ),
        [
            run.into(),
            check.id.as_str().into(),
            serde_json::to_string(check)?.into(),
        ],
    ))
}

/// The statement that records a check's look, adding the check when the run did not plan it.
fn record_look(run: &str, look: &Look) -> worker::Result<Statement> {
    let place = "(SELECT COALESCE(MAX(position), -1) + 1 FROM checks WHERE run = ?1)";
    Ok(Statement::new(
        format!(
            "INSERT INTO checks (run, id, position, look) VALUES (?1, ?2, {place}, ?3) \
             ON CONFLICT (run, id) DO UPDATE SET look = excluded.look"
        ),
        [
            run.into(),
            look.check.as_str().into(),
            serde_json::to_string(look)?.into(),
        ],
    ))
}

/// The statement that records a check's entry and the files it made, adding the check when
/// the run did not plan it. Its files are one JSON object on its row, which the entry writes
/// anyway: a row per file cost D1 a write per file and per index, for every picture of every run.
fn finished(run: &str, check: &Check, files: &Files) -> worker::Result<Statement> {
    let place = "(SELECT COALESCE(MAX(position), -1) + 1 FROM checks WHERE run = ?1)";
    Ok(Statement::new(
        format!(
            "INSERT INTO checks (run, id, position, entry, files) VALUES (?1, ?2, {place}, ?3, ?4) \
             ON CONFLICT (run, id) DO UPDATE SET entry = excluded.entry, files = excluded.files"
        ),
        [
            run.into(),
            check.id.as_str().into(),
            serde_json::to_string(check)?.into(),
            serde_json::to_string(files)?.into(),
        ],
    ))
}

/// The statement that notes the blobs of `files` that `repo` has no row of yet, as not held,
/// at the size named: what lets their bytes be sent. Bytes the repository holds or already
/// waits for write nothing. None for no files.
fn want(repo: &str, files: &Files) -> worker::Result<Option<Statement>> {
    if files.is_empty() {
        return Ok(None);
    }
    Ok(Some(Statement::new(
        "INSERT INTO blobs (repo, sha256, size, held) \
         SELECT ?1, json_extract(value, '$.sha256'), json_extract(value, '$.size'), 0 \
         FROM json_each(?2) WHERE true ON CONFLICT (repo, sha256) DO NOTHING",
        [repo.into(), serde_json::to_string(files)?.into()],
    )))
}

/// The blobs among `files` the repository does not hold yet, sorted, once each.
async fn lacks(db: &D1Database, repo: &str, files: &Files) -> worker::Result<Vec<String>> {
    #[derive(Deserialize)]
    struct Row {
        sha256: String,
    }
    if files.is_empty() {
        return Ok(Vec::new());
    }
    Ok(db
        .prepare(
            "SELECT DISTINCT json_extract(f.value, '$.sha256') AS sha256 FROM json_each(?2) f \
             WHERE NOT EXISTS (SELECT 1 FROM blobs b WHERE b.repo = ?1 \
             AND b.sha256 = json_extract(f.value, '$.sha256') AND b.held) ORDER BY 1",
        )
        .bind(&[repo.into(), serde_json::to_string(files)?.into()])?
        .all()
        .await?
        .results::<Row>()?
        .into_iter()
        .map(|row| row.sha256)
        .collect())
}

/// The version a `proof.json` says it is, read before the rest, which another version may
/// shape otherwise.
#[derive(Deserialize)]
struct Version {
    schema: u32,
}

pub async fn done(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let writer = Writer::of(&req, env, config).await?;
    let body: Value = req
        .json()
        .await
        .map_err(|_| Refusal::new(400, "send {\"proof\": <proof.json>, \"files\": {...}}"))?;
    let version: Version = serde_json::from_value(body["proof"].clone())
        .map_err(|_| Refusal::new(400, "proof is not a proof.json"))?;
    if version.schema != SCHEMA {
        return Err(Refusal::new(
            400,
            format!(
                "proof.json schema {} is unknown here; this host reads {SCHEMA}",
                version.schema
            ),
        ));
    }
    let done: Done = serde_json::from_value(body)
        .map_err(|e| Refusal::new(400, format!("proof is not a proof.json: {e}")))?;
    refuse_bad_files(&done.files)?;
    refuse_bad_paths(&done.proof.looks)?;
    let db = env.d1("DB")?;
    let run = writable(env, config, &db, &writer, id).await?;
    if let Some(repository) = &done.proof.repository
        && repository.to_lowercase() != run.repo
    {
        return Err(Refusal::new(403, "the proof is of another repository"));
    }
    if let Some(want) = want(&run.repo, &done.files)? {
        want.prepare(&db)?.run().await?;
    }
    let missing = run_lacks(&db, &run.repo, id, &done.files).await?;
    if !missing.is_empty() {
        let answer = json!({
            "error": format!("{} files are still missing; send them, then done again", missing.len()),
            "missing": missing,
        });
        return Ok(Response::from_json(&answer)?.with_status(409));
    }
    let keeps = if run.local()? {
        shown::done_keeps(id, &done.proof.looks, &done.files)?
    } else {
        running(id)
    };
    let mut statements = vec![Statement::new(
        "UPDATE runs SET state = 'done', proof = ?2, files = ?3 WHERE id = ?1",
        [
            id.into(),
            serde_json::to_string(&done.proof)?.into(),
            serde_json::to_string(&done.files)?.into(),
        ],
    )];
    // The proof's entries are the final word: red before green and instability come last.
    for check in &done.proof.checks {
        statements.push(entry(id, check)?);
    }
    for look in &done.proof.looks {
        statements.push(record_look(id, look)?);
    }
    statements.push(touch(id));
    statements.extend(early::counted(config, &db, &run, &done.proof, &done.files).await);
    let proof = evidence::checked(&db, &run, *done.proof, &done.files).await;
    // The looks as checked, so a page asks about a film wherever `unshown` counts on that.
    let (checks, looks) = (proof.checks.clone(), proof.looks.clone());
    let change = Change::Done {
        checks,
        looks,
        keys: Default::default(),
        unshown: work::unshown(&run.source()?, &proof),
    };
    let write = Write {
        statements,
        event: Some(Event::run(id, change)),
        wake: None,
        derive: if run.local()? {
            Derive::No
        } else {
            Derive::Review
        },
    };
    write_keeping(env, &run, keeps, &write).await?;
    let url = work::page_url(
        config,
        &run.repository,
        &run.branch,
        run.pull.map(|n| n as u64),
    );
    Ok(Response::from_json(&Closed { url })?)
}

/// Every blob the run's files name, `files` that done names and its checks' at the paths done
/// does not name (done's word wins at a path), which the repository does not hold yet, sorted,
/// once each.
async fn run_lacks(
    db: &D1Database,
    repo: &str,
    run: &str,
    files: &Files,
) -> worker::Result<Vec<String>> {
    #[derive(Deserialize)]
    struct Row {
        sha256: String,
    }
    Ok(db
        .prepare(format!(
            "SELECT DISTINCT n.sha256 FROM (SELECT json_extract(value, '$.sha256') AS sha256 \
             FROM json_each(?3) UNION SELECT f.sha256 FROM ({}) f \
             WHERE f.path NOT IN (SELECT key FROM json_each(?3))) n \
             WHERE NOT EXISTS (SELECT 1 FROM blobs b WHERE b.repo = ?2 \
             AND b.sha256 = n.sha256 AND b.held) ORDER BY n.sha256",
            work::files_of("r.id = ?1")
        ))
        .bind(&[
            run.into(),
            repo.into(),
            serde_json::to_string(files)?.into(),
        ])?
        .all()
        .await?
        .results::<Row>()?
        .into_iter()
        .map(|row| row.sha256)
        .collect())
}

pub async fn blob(req: Request, env: &Env, config: &Config, sha256: &str) -> Answer {
    #[derive(Deserialize)]
    struct Wanted {
        size: Option<f64>,
        held: f64,
    }
    let writer = Writer::of(&req, env, config).await?;
    if !is_sha256(sha256) {
        return Err(Refusal::new(
            400,
            "a blob is named by its sha256 in lowercase hex",
        ));
    }
    let db = env.d1("DB")?;
    let repo = match &writer {
        Writer::Ci(token) => token.repo(),
        Writer::Local(person) => {
            let (repo, repository) = local_blob_repo(&db, &writer.git_ref(), sha256).await?;
            may_write(env, config, person, &repository).await?;
            repo
        }
    };
    // Only a run of this repository makes room for a blob, so a token from a repository
    // without the app stores nothing.
    // The size from the `files` row of a run of the repository is for the deploy that brought
    // `blobs.size`: a run the worker before named these bytes to has no `blobs` row of them.
    // Remove it with the migration that drops `files`.
    let wanted: Option<Wanted> = db
        .prepare(
            "SELECT COALESCE(b.size, (SELECT f.size FROM files f JOIN runs r ON r.id = f.run \
             JOIN works w ON w.id = r.work WHERE w.repo = ?1 AND f.sha256 = ?2 LIMIT 1)) AS size, \
             COALESCE(b.held, 0) AS held \
             FROM (SELECT 1) LEFT JOIN blobs b ON b.repo = ?1 AND b.sha256 = ?2",
        )
        .bind(&[repo.as_str().into(), sha256.into()])?
        .first(None)
        .await?;
    let Some((size, held)) = wanted.and_then(|w| Some((w.size?, w.held != 0.0))) else {
        return Err(Refusal::new(
            409,
            "no run of this repository names this blob",
        ));
    };
    let length = req
        .headers()
        .get("Content-Length")?
        .and_then(|l| l.parse::<f64>().ok());
    if length != Some(size) {
        return Err(Refusal::new(
            400,
            format!("send the blob's {size} bytes with Content-Length"),
        ));
    }
    // Touched as the bytes start and once they are stored, so a long upload counts all along.
    touch_naming(&db, &writer, &repo, sha256).await?;
    let body = match req.inner().body() {
        Some(stream) => Data::ReadableStream(stream),
        None => Data::Empty,
    };
    let expected = hex::decode(sha256).map_err(|e| worker::Error::RustError(e.to_string()))?;
    // R2 checks the bytes against the hash and keeps nothing when they differ.
    let key = files::blob_key(&repo, sha256);
    if let Err(error) = env
        .bucket("BLOBS")?
        .put(key, body)
        .sha256(expected)
        .execute()
        .await
    {
        let message = error.to_string();
        if message.contains("checksum") || message.contains("match") {
            return Err(Refusal::new(
                400,
                "the bytes do not hash to the blob's name",
            ));
        }
        return Err(error.into());
    }
    if !held {
        db.prepare(
            "INSERT INTO blobs (repo, sha256, size, held) VALUES (?1, ?2, ?3, 1) \
             ON CONFLICT (repo, sha256) DO UPDATE SET held = 1",
        )
        .bind(&[repo.as_str().into(), sha256.into(), size.into()])?
        .run()
        .await?;
    }
    touch_naming(&db, &writer, &repo, sha256).await?;
    if !held {
        show_completed_looks(env, &db, &repo, sha256).await?;
    }
    Ok(Response::empty()?.with_status(204))
}

/// The repository a person's blob is for, as a CLI token names none: one whose open local run
/// of theirs names the blob, one that still lacks it first. `409` when no such run names it.
async fn local_blob_repo(
    db: &D1Database,
    git_ref: &str,
    sha256: &str,
) -> Result<(String, String), Refusal> {
    #[derive(Deserialize)]
    struct Row {
        repo: String,
        repository: String,
    }
    let row: Option<Row> = db
        .prepare(
            "SELECT w.repo, w.repository FROM runs r CROSS JOIN works w ON w.id = r.work \
             CROSS JOIN blobs b ON b.repo = w.repo AND b.sha256 = ?2 \
             WHERE r.state = 'running' AND r.git_ref = ?1 ORDER BY b.held LIMIT 1",
        )
        .bind(&[git_ref.into(), sha256.into()])?
        .first(None)
        .await?;
    let row = row.ok_or_else(|| Refusal::new(409, "no run of yours names this blob"))?;
    Ok((row.repo, row.repository))
}

/// Sends pages each look the blob `sha256` just completed: every look of a run of `repo` that
/// names a file of these bytes and now holds every file it names. Its caller asks only for
/// bytes held for the first time, so a look naming them was not complete before; the run's
/// other looks are not sent again, each of which would write the work and derive its review.
async fn show_completed_looks(
    env: &Env,
    db: &D1Database,
    repo: &str,
    sha256: &str,
) -> worker::Result<()> {
    #[derive(Deserialize)]
    struct Row {
        run: String,
        work: String,
        source: String,
        entry: String,
        look: String,
        since: Option<String>,
    }
    // Starts from the runs still running (`runs_by_state`), the only ones still waiting for
    // bytes, as done waits for every file; CROSS JOIN keeps that order: started from the
    // repository instead, it read every check of every run the repository ever had.
    let rows = db
        .prepare(
            "SELECT c.run, r.work, r.source, c.entry, c.look, c.since FROM runs r \
             CROSS JOIN works w ON w.id = r.work \
             CROSS JOIN checks c ON c.run = r.id \
             WHERE r.state = 'running' AND w.repo = ?1 \
             AND c.look IS NOT NULL AND c.entry IS NOT NULL \
             AND EXISTS (SELECT 1 FROM json_each(c.files) j \
             WHERE json_extract(j.value, '$.sha256') = ?2)",
        )
        .bind(&[repo.into(), sha256.into()])?
        .all()
        .await?
        .results::<Row>()?;
    for row in rows {
        let look: Look = work::read(&row.look)?;
        let held = work::held(db, &row.run, &look.items).await?;
        let names = held.values().any(|held| held == sha256);
        if !names || !work::complete(&look, &held) {
            continue;
        }
        let change = Change::Finished {
            check: work::read(&row.entry)?,
            look: Some(Box::new(look)),
            keys: Keys::new(),
            since: row
                .since
                .as_deref()
                .map(work::read)
                .transpose()?
                .unwrap_or_default(),
        };
        let write = Write {
            statements: Vec::new(),
            event: Some(Event::run(row.run, change)),
            wake: None,
            derive: if matches!(work::read(&row.source)?, Source::Local { .. }) {
                Derive::No
            } else {
                Derive::Review
            },
        };
        room::write(env, &row.work, &write).await?;
    }
    Ok(())
}

fn refuse_empty(check: &str) -> Result<(), Refusal> {
    if check.trim().is_empty() {
        return Err(Refusal::new(400, "a check needs its id"));
    }
    Ok(())
}

fn refuse_bad_files(files: &Files) -> Result<(), Refusal> {
    files.keys().try_for_each(|path| refuse_bad_path(path))?;
    match files.iter().find(|(_, file)| !is_sha256(&file.sha256)) {
        Some((path, _)) => Err(Refusal::new(
            400,
            format!("{path}: sha256 is not 64 lowercase hex digits"),
        )),
        None => Ok(()),
    }
}

fn refuse_bad_paths<'a>(looks: impl IntoIterator<Item = &'a Look>) -> Result<(), Refusal> {
    looks
        .into_iter()
        .flat_map(|look| &look.items)
        .flat_map(|item| [&item.before, &item.after, &item.webp])
        .flatten()
        .try_for_each(|path| refuse_bad_path(path))
}

/// A path with a `.`, `..` or empty segment: a browser asks for another file than the one it
/// names, so a page would show other content than the host reads at it. Nor a control character,
/// which a layer between may cut a path at.
fn refuse_bad_path(path: &str) -> Result<(), Refusal> {
    if path.chars().any(char::is_control)
        || path.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(Refusal::new(
            400,
            format!(
                "{path:?} is no plain path: it has an empty, . or .. segment, or a control character"
            ),
        ));
    }
    Ok(())
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
