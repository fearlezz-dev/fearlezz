//! Early yeses (`fearlezz_proof::early`): a person says a still of a finished local run looks
//! right, before CI took it, and CI settles whether that counts.
//!
//! A local run is the agent's word, so nothing of it proves anything: the yes is kept in a table
//! of its own, never among the verdicts, and moves no review. As a CI run of the same work ends,
//! `counted` names it on each yes whose picture the run took itself with exactly the same before,
//! after and comparison, by the content the host holds, when the run is of this repository's own
//! code and GitHub, asked then and never from the cache, says the same person may still write the
//! repository. Each CI run is settled by itself. What the host cannot tell, because GitHub fails
//! or a file is missing, does not count, and the picture waits for a look as without it.
//!
//! Taking it back deletes it, and so does a note on its picture: neither leaves anything that
//! counts.

use std::collections::BTreeMap;

use fearlezz_proof::Proof;
use fearlezz_proof::early::{Early, Seen};
use fearlezz_proof::events::{Files, RunState, WorkChange};
use fearlezz_proof::look::Item;
use serde::Deserialize;
use worker::{D1Database, D1PreparedStatement, D1Result, Env};

use crate::access::Person;
use crate::work::{self, Derive, Event, RunRow, Statement, Write, read};
use crate::{Config, Refusal, crypto, github, now};

/// The events whose CI runs this repository's own code: a push of the branch, and its pull
/// request once GitHub says it is from no fork. Any other may check out other code while its token
/// names a branch here.
const PUSH: &str = "push";
const PULL_REQUEST: &str = "pull_request";

/// An early yes and what it was about, as stored.
#[derive(Deserialize)]
struct Row {
    id: String,
    check_id: String,
    picture: String,
    seen: String,
    user_id: f64,
    login: String,
    at: f64,
    run: String,
    head: String,
    /// The CI runs it counts for, as a JSON array.
    counted: String,
}

/// The work's early yeses, oldest first, each with the runs it counts for.
pub(crate) fn statement(db: &D1Database, work: &str) -> worker::Result<D1PreparedStatement> {
    db.prepare(
        "SELECT id, check_id, picture, seen, user_id, login, at, run, head, \
         (SELECT json_group_array(run) FROM early_counted WHERE early = early_yes.id) AS counted \
         FROM early_yes WHERE work = ?1 ORDER BY at, rowid",
    )
    .bind(&[work.into()])
}

/// What `statement` answered.
pub(crate) fn yeses(result: &D1Result) -> worker::Result<Vec<Early>> {
    result
        .results::<Row>()?
        .into_iter()
        .map(|row| {
            Ok(Early {
                key: read::<Seen>(&row.seen)?.key(),
                counted: read(&row.counted)?,
                check: row.check_id,
                picture: row.picture,
                by: row.login,
                at: row.at,
                run: row.run,
                head: row.head,
            })
        })
        .collect()
}

/// The statement that takes back the early yes on a picture of a work, if it has one.
pub(crate) fn take_back(work: &str, check: &str, picture: &str) -> Statement {
    Statement::new(
        "DELETE FROM early_yes WHERE work = ?1 AND check_id = ?2 AND picture = ?3",
        [work.into(), check.into(), picture.into()],
    )
}

/// `person`, who gives verdicts on the repository, says picture `item` of check `check` in local
/// run `run` looks right. `409` while the run goes (it may still send other pictures at the same
/// name), for anything but a still that was compared, and while an open note is on the picture;
/// `403` unless GitHub says now that they may write.
pub(crate) async fn give(
    env: &Env,
    config: &Config,
    db: &D1Database,
    person: &Person,
    run: &RunRow,
    (check, item): (&str, &Item),
) -> Result<(Early, Write), Refusal> {
    if work::state(&run.state) != RunState::Done {
        return Err(Refusal::new(
            409,
            "this local run has not finished, so its pictures may still change; say it once it has",
        ));
    }
    let held = work::held(db, &run.id, [item]).await?;
    let seen = Seen::of(item, |path| held.get(path).cloned()).ok_or_else(|| {
        Refusal::new(
            409,
            "on a local run only a still that was compared can be said to look right; anything else waits for CI",
        )
    })?;
    let id = person.id(env, config).await?;
    let writes = match github::installation_token(config, &run.repo).await? {
        Some(token) => github::writes(&token, config, &run.repo, &person.login, id).await?,
        None => false,
    };
    if !writes {
        return Err(Refusal::new(
            403,
            format!(
                "GitHub does not say now that @{} may write {}",
                person.login, run.repository
            ),
        ));
    }
    if noted(db, &run.work, check, &item.name).await? {
        return Err(Refusal::new(
            409,
            "an open note is on this picture; resolve it first",
        ));
    }
    let early = Early {
        check: check.to_owned(),
        picture: item.name.clone(),
        key: seen.key(),
        by: person.login.clone(),
        at: now() as f64,
        run: run.id.clone(),
        head: run.head.clone(),
        counted: Vec::new(),
    };
    // The note is asked for again in the write itself: one made meanwhile keeps the yes out.
    let insert = Statement::new(
        format!(
            "INSERT INTO early_yes (id, work, check_id, picture, seen, user_id, login, at, run, head) \
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10 WHERE NOT EXISTS ({})",
            open_note("?2", "?3", "?4")
        ),
        [
            crypto::random_id()?.into(),
            run.work.as_str().into(),
            early.check.as_str().into(),
            early.picture.as_str().into(),
            serde_json::to_string(&seen)?.into(),
            (id as f64).into(),
            early.by.as_str().into(),
            early.at.into(),
            early.run.as_str().into(),
            early.head.as_str().into(),
        ],
    );
    let write = Write {
        statements: vec![take_back(&run.work, &early.check, &early.picture), insert],
        event: Some(Event::work(WorkChange::Early {
            early: early.clone(),
        })),
        wake: None,
        // One given again no longer counts where the one before it did.
        derive: Derive::Review,
    };
    Ok((early, write))
}

/// An open note on the picture the three parameters name (work, check, picture).
fn open_note(work: &str, check: &str, picture: &str) -> String {
    format!(
        "SELECT 1 FROM notes n WHERE n.work = {work} AND n.check_id = {check} AND n.state = 'open' \
         AND (n.picture = {picture} OR EXISTS (SELECT 1 FROM json_each(n.also) WHERE value = {picture}))"
    )
}

async fn noted(db: &D1Database, work: &str, check: &str, picture: &str) -> worker::Result<bool> {
    let open: Option<f64> = db
        .prepare(format!(
            "SELECT EXISTS ({}) AS open",
            open_note("?1", "?2", "?3")
        ))
        .bind(&[work.into(), check.into(), picture.into()])?
        .first(Some("open"))
        .await?;
    Ok(open.is_some_and(|o| o != 0.0))
}

/// The statements that name CI run `run`, ending with `proof` and `files`, on each early yes of
/// its work that counts for it. Settling never fails the run: what goes wrong is logged, and
/// nothing counts.
pub(crate) async fn counted(
    config: &Config,
    db: &D1Database,
    run: &RunRow,
    proof: &Proof,
    files: &Files,
) -> Vec<Statement> {
    match settle(config, db, run, proof, files).await {
        Ok(statements) => statements,
        Err(error) => {
            worker::console_error!(
                "no early yes counts for run {}, which could not be settled: {error}",
                run.id
            );
            Vec::new()
        }
    }
}

async fn settle(
    config: &Config,
    db: &D1Database,
    run: &RunRow,
    proof: &Proof,
    files: &Files,
) -> worker::Result<Vec<Statement>> {
    if run.local()? {
        return Ok(Vec::new());
    }
    let rows: Vec<Row> = statement(db, &run.work)?.all().await?.results()?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let same = same(db, run, proof, files, rows).await?;
    if same.is_empty() {
        return Ok(Vec::new());
    }
    let Some(token) = github::installation_token(config, &run.repo).await? else {
        return Ok(Vec::new());
    };
    if !own_code(&token, config, db, run).await? {
        return Ok(Vec::new());
    }
    // Each person is asked about once, however many pictures they said it of.
    let mut may: BTreeMap<(u64, String), bool> = BTreeMap::new();
    let mut statements = Vec::new();
    for row in same {
        let who = (row.user_id as u64, row.login);
        let writes = match may.get(&who) {
            Some(writes) => *writes,
            None => {
                let asked = github::writes(&token, config, &run.repo, &who.1, who.0).await;
                let writes = asked.unwrap_or_else(|error| {
                    worker::console_error!(
                        "whether the person of an early yes may still write {} is not known: {error}",
                        run.repository
                    );
                    false
                });
                may.insert(who, writes);
                writes
            }
        };
        if writes {
            // Only while the yes is still there: one taken back meanwhile counts for nothing.
            statements.push(Statement::new(
                "INSERT INTO early_counted (early, run) SELECT id, ?2 FROM early_yes WHERE id = ?1 \
                 ON CONFLICT DO NOTHING",
                [row.id.into(), run.id.as_str().into()],
            ));
        }
    }
    Ok(statements)
}

/// The early yeses among `rows` whose picture `run` took exactly as the person saw it, from the
/// looks its proof ends with and the content the host holds of its files.
async fn same(
    db: &D1Database,
    run: &RunRow,
    proof: &Proof,
    files: &Files,
    rows: Vec<Row>,
) -> worker::Result<Vec<Row>> {
    let items: Vec<(&str, &Item)> = proof
        .looks
        .iter()
        .flat_map(|look| look.items.iter().map(|item| (look.check.as_str(), item)))
        .filter(|(check, item)| {
            rows.iter()
                .any(|row| row.check_id == *check && row.picture == item.name)
        })
        .collect();
    let held = work::held(db, &run.id, items.iter().map(|(_, item)| *item)).await?;
    // What done names wins over what a check named at the same path, and is all held by now.
    let sha = |path: &str| match files.get(path) {
        Some(file) => Some(file.sha256.clone()),
        None => held.get(path).cloned(),
    };
    let mut same = Vec::new();
    for row in rows {
        let seen: Seen = read(&row.seen)?;
        let mut shown = items
            .iter()
            .filter(|(check, item)| row.check_id == *check && row.picture == item.name)
            .peekable();
        if shown.peek().is_some()
            && shown.all(|(_, item)| Seen::of(item, sha).as_ref() == Some(&seen))
        {
            same.push(row);
        }
    }
    Ok(same)
}

/// Whether CI run `run` is of this repository's own code: a push of its branch, or a pull request
/// GitHub, asked now with installation token `token`, says comes from this repository.
async fn own_code(
    token: &str,
    config: &Config,
    db: &D1Database,
    run: &RunRow,
) -> worker::Result<bool> {
    let event: Option<String> = db
        .prepare("SELECT COALESCE(event, '') AS event FROM runs WHERE id = ?1")
        .bind(&[run.id.as_str().into()])?
        .first(Some("event"))
        .await?;
    match event.as_deref() {
        Some(PUSH) => Ok(true),
        Some(PULL_REQUEST) => {
            // The ref is the token's word on which pull request it is.
            let number = run
                .git_ref
                .strip_prefix("refs/pull/")
                .and_then(|r| r.strip_suffix("/merge"))
                .and_then(|n| n.parse::<u64>().ok());
            let Some(number) = number else {
                return Ok(false);
            };
            let pull = github::pull(token, config, &run.repo, number).await?;
            Ok(pull
                .and_then(|pull| pull.from)
                .is_some_and(|from| from.eq_ignore_ascii_case(&run.repo)))
        }
        _ => Ok(false),
    }
}
