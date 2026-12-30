//! CI jobs as GitHub's `workflow_job` webhook names them, matched to Fearlezz runs:
//!
//! - A job is a Fearlezz run's own when it is of the run's workflow run and attempt and the
//!   run's runner took it (`own`): its name need not be the run's job id (`GITHUB_JOB`), as a
//!   workflow may name it (`name: Proof`). The runner tells the legs of a matrix apart, as every
//!   leg has the same job id. Only when one runner took several jobs of the attempt (a self
//!   hosted one) does the name choose: the one that is the job id, alone or with a matrix's
//!   values after it (`proof (macos-latest)`); when that leaves it unclear, no job is the run's.
//! - A queued job has no runner yet: one whose name a Fearlezz run of the repository named, by
//!   the same reading of names, waits
//!   on the page of the work of its branch until a runner takes it.
//! - A completed job closes, as cancelled, its own run if that is still running: the job ended
//!   without the run saying done.
//! - A job's display name, once a runner took it, is the leg of its own run, and the review
//!   counts the newest run of each leg (`fearlezz_proof::review::review`).
//! - Where each attempt of a proof workflow stands, and the head's jobs with their ids, are what
//!   the review reads of GitHub Actions (`fearlezz_proof::review::Actions`): it matches a job to
//!   a leg in one place.
use std::collections::BTreeMap;

use fearlezz_proof::review::{ActionsJob, Attempt, Job};
use serde::Deserialize;
use worker::{D1Database, D1PreparedStatement, D1Result};

/// Whether a job named `name` is the job `job` (`GITHUB_JOB`) names, alone or in a matrix.
fn named(name: &str, job: &str) -> bool {
    name == job
        || name
            .strip_prefix(job)
            .is_some_and(|rest| rest.starts_with(" ("))
}

/// Which of `names`, the jobs of one workflow run attempt that a run's runner took, is the run's
/// own, `job` being its job id: the only one, or else the only one `job` names. None while
/// that stays unclear.
pub fn own<'a>(names: impl IntoIterator<Item = &'a str>, job: &str) -> Option<&'a str> {
    let names: Vec<&str> = names.into_iter().collect();
    if let [name] = names.as_slice() {
        return Some(name);
    }
    let mut named = names.into_iter().filter(|name| named(name, job));
    match (named.next(), named.next()) {
        (Some(name), None) => Some(name),
        _ => None,
    }
}

/// For each CI run of work `?1` at head `?2`, the names of the jobs of its workflow run and
/// attempt that its runner took.
const LEGS: &str = "SELECT r.id AS run, json_extract(r.source, '$.job') AS job, j.name FROM runs r \
     JOIN works w ON w.id = r.work \
     JOIN jobs j ON j.repo = w.repo AND j.workflow_run = json_extract(r.source, '$.run_id') \
       AND j.run_attempt = json_extract(r.source, '$.run_attempt') \
       AND j.runner = json_extract(r.source, '$.runner_name') \
     WHERE r.work = ?1 AND r.head = ?2 AND json_extract(r.source, '$.kind') = 'ci'";

/// The statement that reads `LEGS`.
pub fn legs_statement(
    db: &D1Database,
    work: &str,
    head: &str,
) -> worker::Result<D1PreparedStatement> {
    db.prepare(LEGS).bind(&[work.into(), head.into()])
}

/// What tells which CI runs of a head are live, in one text: each with its state, and the job
/// names GitHub gave them. A local run is no part of it.
pub(crate) struct Standing(String);

impl Standing {
    /// The query whose one row, `standing`, is that text for work `?1` at head `?2`.
    fn query() -> String {
        format!(
            "SELECT (SELECT json_group_array(json_array(id, state)) FROM \
             (SELECT id, state FROM runs WHERE work = ?1 AND head = ?2 \
              AND json_extract(source, '$.kind') = 'ci' ORDER BY rowid)) || \
             (SELECT json_group_array(json_array(run, name)) FROM ({LEGS} ORDER BY r.id, j.name)) \
             AS standing"
        )
    }

    pub(crate) async fn read(db: &D1Database, work: &str, head: &str) -> worker::Result<Standing> {
        let standing: Option<String> = db
            .prepare(Standing::query())
            .bind(&[work.into(), head.into()])?
            .first(Some("standing"))
            .await?;
        Ok(Standing(standing.unwrap_or_default()))
    }

    /// The condition, for a statement's own `WHERE`, that it is still so for work `?1` at head
    /// `?2`, with [`Standing::text`] as `?3`, and that the work is still at that head.
    pub(crate) fn still() -> String {
        format!(
            "EXISTS (SELECT 1 FROM ({}) WHERE standing = ?3) \
             AND EXISTS (SELECT 1 FROM works WHERE id = ?1 AND head = ?2)",
            Standing::query()
        )
    }

    /// What was read, for [`Standing::still`] to compare with.
    pub(crate) fn text(&self) -> &str {
        &self.0
    }
}

/// The leg of each run `legs_statement` read, by run id: the name of the job that is the run's
/// own (`own`). A run whose job no webhook named yet, or is unclear, has none.
pub fn legs(result: &D1Result) -> worker::Result<BTreeMap<String, String>> {
    #[derive(Deserialize)]
    struct LegRow {
        run: String,
        job: String,
        name: String,
    }
    let mut found: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    for row in result.results::<LegRow>()? {
        found
            .entry(row.run)
            .or_insert((row.job, Vec::new()))
            .1
            .push(row.name);
    }
    Ok(found
        .into_iter()
        .filter_map(|(run, (job, names))| {
            let name = own(names.iter().map(String::as_str), &job)?.to_owned();
            Some((run, name))
        })
        .collect())
}

/// The statement that reads the attempts of the proof workflows of work `work`'s repository at
/// `head`, as `workflow_run` left them.
pub(crate) fn attempts_statement(
    db: &D1Database,
    work: &str,
    head: &str,
) -> worker::Result<D1PreparedStatement> {
    db.prepare(
        "SELECT a.workflow_run, a.run_attempt, a.status, a.heard FROM attempts a JOIN works w ON w.repo = a.repo \
         WHERE w.id = ?1 AND a.head = ?2",
    )
    .bind(&[work.into(), head.into()])
}

/// The attempts `attempts_statement` read.
pub(crate) fn attempts(result: &D1Result) -> worker::Result<Vec<Attempt>> {
    #[derive(Deserialize)]
    struct AttemptRow {
        workflow_run: f64,
        run_attempt: f64,
        status: String,
        heard: Option<f64>,
    }
    Ok(result
        .results::<AttemptRow>()?
        .into_iter()
        .map(|row| Attempt {
            run_id: row.workflow_run as u64,
            run_attempt: row.run_attempt as u32,
            ended: row.status == "completed",
            heard: row.heard,
        })
        .collect())
}

/// The statement that reads the jobs of work `work`'s repository at `head`.
pub(crate) fn jobs_statement(
    db: &D1Database,
    work: &str,
    head: &str,
) -> worker::Result<D1PreparedStatement> {
    db.prepare(
        "SELECT j.id, j.workflow_run, j.run_attempt, j.name, j.conclusion FROM jobs j JOIN works w ON w.repo = j.repo \
         WHERE w.id = ?1 AND j.head = ?2 ORDER BY j.id",
    )
    .bind(&[work.into(), head.into()])
}

/// The jobs `jobs_statement` read.
pub(crate) fn jobs(result: &D1Result) -> worker::Result<Vec<ActionsJob>> {
    #[derive(Deserialize)]
    struct JobRow {
        id: f64,
        workflow_run: f64,
        run_attempt: f64,
        name: String,
        conclusion: Option<String>,
    }
    Ok(result
        .results::<JobRow>()?
        .into_iter()
        .map(|row| ActionsJob {
            id: row.id as u64,
            run_id: row.workflow_run as u64,
            run_attempt: row.run_attempt as u32,
            name: row.name,
            conclusion: row.conclusion,
        })
        .collect())
}

#[derive(Deserialize)]
struct Row {
    name: String,
    head: String,
    url: Option<String>,
    since: f64,
}

/// The statement that reads the jobs waiting for a runner on work `work`'s page: those whose job
/// id some run of the repository streamed as its own. A matrix job is named `<id> (<leg>)`, and
/// a job id holds no spaces, so the id is the name up to its first ` (`; matching on the id
/// lets `runs_by_job` find the runs instead of reading every run of the repository.
pub fn statement(db: &D1Database, work: &str) -> worker::Result<D1PreparedStatement> {
    db.prepare(
        "SELECT j.name, j.head, j.url, j.since FROM jobs j JOIN works w ON w.repo = j.repo AND w.branch = j.branch \
         WHERE w.id = ?1 AND j.state IN ('queued', 'waiting') AND EXISTS ( \
           SELECT 1 FROM runs r JOIN works o ON o.id = r.work \
           WHERE json_extract(r.source, '$.job') IN (j.name, substr(j.name, 1, instr(j.name, ' (') - 1)) \
             AND o.repo = j.repo) \
         ORDER BY j.since, j.id",
    )
    .bind(&[work.into()])
}

/// The jobs `statement` read.
pub fn read(result: &D1Result) -> worker::Result<Vec<Job>> {
    Ok(result
        .results::<Row>()?
        .into_iter()
        .map(|row| Job {
            name: row.name,
            head: row.head,
            url: row.url,
            since: row.since,
        })
        .collect())
}

/// The jobs waiting for a runner on work `work`'s page.
pub async fn waiting(db: &D1Database, work: &str) -> worker::Result<Vec<Job>> {
    read(&statement(db, work)?.all().await?)
}
