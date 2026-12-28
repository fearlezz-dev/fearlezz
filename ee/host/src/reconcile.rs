//! Keeping each work's picture of GitHub right without depending on a webhook arriving.
//!
//! Every work has a `due` time (`works.due`) at which its room observes it (`observe`): it asks
//! GitHub again for the work's pull request (open or closed, a draft or not, its head, title and
//! author, what its description says was asked, whether it merges into its base), or for a work
//! without one whether its branch is still there, then for the workflow runs of its branch, their
//! attempts and their jobs, and keeps what changed. A job that ended closes, as cancelled, its own
//! run if that never said done; a local run that said nothing for an hour is closed too, as it has
//! no job. Then the review is derived again from what GitHub said, and what it asks GitHub to show
//! is owed (`outbox.rs`).
//!
//! When it is due next (`schedule`): half a minute after it last moved, doubling to ten minutes
//! while its review waits on CI or a run still runs, or its pull request has no head the host knows
//! yet, or GitHub still computes whether it merges, or what its films' evidence is checked against
//! could not be read (which the room reads again whether or not GitHub answers); an hour once the
//! review stands while its pull request is open; a day otherwise, but a
//! closed work (its pull request closed or its branch gone) that owes GitHub nothing (each record
//! confirmed, or refused for good) is left alone a week after it closed. A webhook is only a hint
//! (`hint`): it makes its work due now and wakes its room, whose alarm observes it, so a webhook
//! lost or late changes only how soon the host knows. Hints that come while the room observes fold
//! into one more observing: each counts up `works.hinted`, and the due time observing stores holds
//! only while the count is the one it read before asking GitHub. What observing writes compares
//! rows, never times, since each isolate has its own clock. A CI run opening makes its work due now
//! too. A base branch that moved on makes the open pull requests into it due now (`hint_into`), since
//! only GitHub knows which of them conflict with it from then on.
//!
//! The rooms' alarms run the observing; the schedule (`watchdog`) only wakes the rooms of works
//! whose due time passed a while ago, as an alarm Cloudflare gave up on would leave them.
//!
//! Every query of the work's mirror of GitHub that observing needs is here, so the store under
//! it can move.

use std::collections::{BTreeMap, BTreeSet};

use fearlezz_proof::asked::Asked;
use fearlezz_proof::events::{Change, Source};
use fearlezz_proof::review::{Review, State};
use serde::Deserialize;
use serde_json::Value;
use worker::{D1Database, Env};

use crate::work::{Derive, Event, RUNS, RunRow, Statement, Write};
use crate::{Config, github, jobs, now, outbox, room};

/// The first and the longest step while a review waits on CI, then the step while a pull request
/// is open and otherwise, in seconds.
const FIRST_STEP: f64 = 30.0;
const LONGEST_STEP: f64 = 600.0;
const HOURLY: f64 = 3600.0;
const DAILY: f64 = 86_400.0;

/// How long a closed work is still observed, daily, after it closed: a week, in seconds.
const CLOSED_WATCH: f64 = 7.0 * DAILY;

/// How long a local run may stay silent before it is closed as cancelled, in seconds.
pub(crate) const SILENT_SECONDS: f64 = 3600.0;

/// How long past its due time a work's room must have stayed asleep before the schedule wakes
/// it, and how many it wakes at once.
const OVERSLEPT: f64 = 60.0;
const WOKEN_PER_RUN: f64 = 50.0;

/// The work as observing reads it.
#[derive(Deserialize)]
struct Watched {
    repo: String,
    repository: String,
    branch: String,
    pull: Option<u64>,
    head: Option<String>,
    gone: Option<f64>,
    /// The newest run of the work when observing began, by row.
    last_run: Option<f64>,
    closed: f64,
    mergeable: Option<f64>,
    draft: f64,
    base: Option<String>,
    pull_title: Option<String>,
    pull_url: Option<String>,
    author: Option<String>,
    /// What its pull request's description says was asked, as kept.
    asked: Option<String>,
}

/// A job as the host holds it.
#[derive(Deserialize)]
struct HeldJob {
    id: u64,
    workflow_run: u64,
    run_attempt: u32,
    state: String,
    runner: Option<String>,
}

/// An attempt as the host holds it.
#[derive(Deserialize)]
struct HeldAttempt {
    workflow_run: u64,
    run_attempt: u32,
    head: String,
    status: String,
}

/// A CI run's attempt and runner, as the run streamed them.
#[derive(Deserialize)]
struct Streamed {
    run_id: u64,
    run_attempt: u32,
    runner_name: String,
    state: String,
}

/// How far a job's state has come; GitHub never moves one back.
fn rank(state: &str) -> u8 {
    match state {
        "completed" => 3,
        "in_progress" => 2,
        "waiting" => 1,
        _ => 0,
    }
}

/// The SQL expression of `rank` over the column or value `of`.
fn rank_sql(of: &str) -> String {
    format!(
        "(CASE {of} WHEN 'completed' THEN 3 WHEN 'in_progress' THEN 2 WHEN 'waiting' THEN 1 ELSE 0 END)"
    )
}

/// What observing a work found.
#[derive(Default)]
pub(crate) struct Observed {
    /// The writes its room runs one after another: the runs it closes, then what GitHub said,
    /// which derives the review again.
    pub(crate) writes: Vec<Write>,
    /// Whether GitHub still computes if the open pull request merges into its base, as it does
    /// each time either moved: it answers when asked again soon.
    pub(crate) computing: bool,
}

impl Observed {
    /// Whether what was found derives the work's review again, which reads its films' evidence.
    pub(crate) fn derives(&self) -> bool {
        self.writes.iter().any(|w| w.derive == Derive::Review)
    }
}

/// Asks GitHub where work `work` stands. Nothing is written until the room runs the writes, so
/// a failure leaves the work as it was.
pub(crate) async fn observe(env: &Env, config: &Config, work: &str) -> worker::Result<Observed> {
    let db = env.d1("DB")?;
    let asked = now() as f64;
    let Some(watched) = db
        .prepare(
            "SELECT repo, repository, branch, pull, head, gone, mergeable, draft, base, pull_title, pull_url, author, \
             (SELECT MAX(rowid) FROM runs WHERE work = works.id) AS last_run, \
             COALESCE((SELECT closed FROM pulls WHERE pulls.repo = works.repo AND pulls.number = works.pull), 0) AS closed, \
             (SELECT asked FROM pulls WHERE pulls.repo = works.repo AND pulls.number = works.pull) AS asked \
             FROM works WHERE id = ?1",
        )
        .bind(&[work.into()])?
        .first::<Watched>(None)
        .await?
    else {
        return Ok(Observed::default());
    };
    let mut writes = silent(&db, work, asked).await?;
    // A work only local runs made has no pull request and no head GitHub knows: its branch may
    // never have been pushed.
    let mut computing = false;
    if watched.head.is_none() && watched.pull.is_none() {
        return Ok(Observed { writes, computing });
    }
    let Some(token) = github::installation_token(config, &watched.repository).await? else {
        return Ok(Observed { writes, computing });
    };
    let mut statements = Vec::new();
    let mut closed_moved = false;
    let mut head = watched.head.clone().unwrap_or_default();
    match watched.pull {
        Some(number) => {
            let said = github::pull(&token, config, &watched.repository, number).await?;
            if let Some(said) = said {
                closed_moved = pull(&watched, work, number, &said, asked, &mut statements);
                statements.extend(described(&watched, number, &said)?);
                computing = said.open && said.mergeable.is_none();
                if (said.open || head.is_empty()) && !said.head.is_empty() {
                    head = said.head;
                }
            }
        }
        None if watched.gone.is_none() => {
            let there =
                github::branch_exists(config, &watched.repository, &watched.branch, &token).await?;
            if there == Some(false) {
                // A run of the branch that opened after GitHub was asked keeps it open.
                statements.push(Statement::new(
                    "UPDATE works SET gone = ?2 WHERE id = ?1 AND gone IS NULL \
                     AND NOT EXISTS (SELECT 1 FROM runs WHERE work = ?1 AND rowid > COALESCE(?3, 0))",
                    [
                        work.into(),
                        asked.into(),
                        watched.last_run.map_or(Value::Null, Into::into),
                    ],
                ));
                closed_moved = true;
            }
        }
        None => {}
    }

    let (actions, cancels, jobs_moved) =
        actions(&db, config, &token, &watched, work, &head).await?;
    statements.extend(actions);
    writes.extend(cancels);
    if jobs_moved {
        writes.push(Write {
            statements: std::mem::take(&mut statements),
            event: Some(Event::Waiting),
            derive: Derive::No,
            wake: None,
        });
    }
    writes.push(Write {
        statements,
        event: closed_moved.then_some(Event::Closed),
        derive: Derive::Review,
        wake: None,
    });
    Ok(Observed { writes, computing })
}

/// Closes, as cancelled, the local runs of `work` that said nothing for an hour: they have no
/// CI job whose end would close them.
async fn silent(db: &D1Database, work: &str, asked: f64) -> worker::Result<Vec<Write>> {
    #[derive(Deserialize)]
    struct Silent {
        id: String,
    }
    let silent = db
        .prepare(
            "SELECT id FROM runs WHERE work = ?1 AND state = 'running' \
             AND json_extract(source, '$.kind') = 'local' AND touched < ?2",
        )
        .bind(&[work.into(), (asked - SILENT_SECONDS).into()])?
        .all()
        .await?
        .results::<Silent>()?;
    Ok(silent
        .into_iter()
        .map(|run| cancelled(&run.id, true))
        .collect())
}

/// The write that closes run `run`, still running, as cancelled; a CI run's review is derived
/// again.
pub(crate) fn cancelled(run: &str, local: bool) -> Write {
    Write {
        statements: vec![Statement::new(
            "UPDATE runs SET state = 'cancelled' WHERE id = ?1 AND state = 'running'",
            [run.into()],
        )],
        event: Some(Event::run(run, Change::Cancelled {})),
        derive: if local { Derive::No } else { Derive::Review },
        wake: None,
    }
}

/// Keeps what the description of pull request `number` says was asked of it, when that moved, also
/// once it closed, so words taken out of a description leave the page too. Kept by pull request,
/// so another one of the same branch never shows them. The description is anyone's words who may
/// edit it: only what `Asked::read` takes from it is kept, and nothing in it says where a part
/// stands.
fn described(
    watched: &Watched,
    number: u64,
    said: &github::Pull,
) -> worker::Result<Option<Statement>> {
    let Some(description) = &said.description else {
        return Ok(None);
    };
    let asked = Asked::read(description)
        .map(|asked| serde_json::to_string(&asked))
        .transpose()?;
    if asked == watched.asked {
        return Ok(None);
    }
    Ok(Some(Statement::new(
        "INSERT INTO pulls (repo, number, asked) VALUES (?1, ?2, ?3) \
         ON CONFLICT (repo, number) DO UPDATE SET asked = excluded.asked",
        [
            watched.repo.as_str().into(),
            (number as f64).into(),
            asked.map_or(Value::Null, Into::into),
        ],
    )))
}

/// Keeps what GitHub said of pull request `number` of the work: whether it is closed, its head
/// (unless a CI run moved the head since GitHub was asked), title and author, whether it is a
/// draft and whether its head merges into its base. Answers whether it closed or opened again.
fn pull(
    watched: &Watched,
    work: &str,
    number: u64,
    said: &github::Pull,
    asked: f64,
    statements: &mut Vec<Statement>,
) -> bool {
    let closed = !said.open;
    let moved = closed != (watched.closed != 0.0);
    if moved {
        statements.push(Statement::new(
            // Closed or open again, nobody waits for a merge withdrawn before.
            "INSERT INTO pulls (repo, number, closed, closed_at) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (repo, number) DO UPDATE SET closed = excluded.closed, closed_at = excluded.closed_at, \
             merge_withdrawn = NULL",
            [
                watched.repo.as_str().into(),
                (number as f64).into(),
                f64::from(u8::from(closed)).into(),
                if closed { asked.into() } else { Value::Null },
            ],
        ));
    }
    if !said.open {
        return moved;
    }
    let titled = !said.title.is_empty()
        && Some(said.title.as_str()) != watched.pull_title.as_deref()
        || said.url.is_some() && said.url != watched.pull_url
        || said.author.is_some() && said.author != watched.author;
    if titled {
        statements.push(Statement::new(
            "UPDATE works SET pull_title = COALESCE(NULLIF(?2, ''), pull_title), pull_url = COALESCE(?3, pull_url), \
             author = COALESCE(?4, author) \
             WHERE id = ?1",
            [
                work.into(),
                said.title.as_str().into(),
                said.url.clone().map_or(Value::Null, Into::into),
                said.author.clone().map_or(Value::Null, Into::into),
            ],
        ));
    }
    // Of the pull request, whatever its head: it turns with nothing pushed.
    if said.draft != (watched.draft != 0.0) {
        statements.push(Statement::new(
            "UPDATE works SET draft = ?2 WHERE id = ?1",
            [work.into(), f64::from(u8::from(said.draft)).into()],
        ));
    }
    if said.draft {
        statements.extend(outbox::withdraw_merge(
            &watched.repo,
            number,
            None,
            outbox::DRAFTED,
        ));
    }
    let new_head = !said.head.is_empty() && watched.head.as_deref() != Some(said.head.as_str());
    // What GitHub says of merging this head into its base: 0 conflicts, 1 merges, null while it
    // still computes it.
    let mergeable = match said.mergeable {
        Some(merges) => Value::from(f64::from(u8::from(merges))),
        None => Value::Null,
    };
    let base = Value::from(said.base.as_str());
    if new_head || watched.gone.is_some() {
        // A head a CI run brought after GitHub was asked is newer than this answer: the head
        // moves only from the one observing read.
        statements.push(Statement::new(
            "UPDATE works SET head = ?2, head_at = ?3, mergeable = ?4, base = ?5, gone = NULL \
             WHERE id = ?1 AND head IS ?6",
            [
                work.into(),
                said.head.as_str().into(),
                asked.into(),
                mergeable,
                base,
                watched.head.clone().map_or(Value::Null, Into::into),
            ],
        ));
    } else {
        let known = (watched.mergeable, watched.base.as_deref());
        let now = (mergeable.as_f64(), base.as_str());
        if known != now && said.mergeable.is_some() {
            statements.push(Statement::new(
                "UPDATE works SET mergeable = ?3, base = ?4 WHERE id = ?1 AND head = ?2",
                [work.into(), said.head.as_str().into(), mergeable, base],
            ));
        }
    }
    moved
}

/// What GitHub Actions says of the work's branch: the newest workflow runs, their attempts and
/// their jobs, kept where they moved; the writes that close the runs whose job ended without
/// them; and whether a job moved, which its pages hear. Only an attempt of a proof workflow (one
/// a CI run of the repository came from, or a workflow run such a run names) is kept, never a
/// fork's. An attempt the newest runs no longer list, of the work's head and still going, is
/// asked about by itself.
async fn actions(
    db: &D1Database,
    config: &Config,
    token: &str,
    watched: &Watched,
    work: &str,
    head: &str,
) -> worker::Result<(Vec<Statement>, Vec<Write>, bool)> {
    let repository = &watched.repository;
    let runs: Vec<github::WorkflowRun> =
        github::workflow_runs(token, config, repository, &watched.branch)
            .await?
            .into_iter()
            .filter(|run| {
                run.from
                    .as_deref()
                    .is_some_and(|f| f.eq_ignore_ascii_case(repository))
            })
            .collect();
    let Held {
        attempts,
        streamed,
        jobs: held_jobs,
    } = held(db, watched, work, head, &runs).await?;

    let mut statements = Vec::new();
    let mut asked: Vec<(u64, u32, String)> = Vec::new();
    for run in &runs {
        let key = (run.id, run.run_attempt);
        let held = attempts.get(&key);
        if held.is_none_or(|a| a.status != run.status && a.status != "completed") {
            statements.push(keep_attempt(
                &watched.repo,
                key,
                &run.head,
                &run.path,
                &run.status,
            ));
        }
        // Its jobs, while they may still move: those of an attempt still going, of a proof
        // workflow's attempt that just ended, or that the host holds as still going.
        let of_it = |j: &&HeldJob| (j.workflow_run, j.run_attempt) == key;
        let going_jobs = held_jobs
            .values()
            .filter(of_it)
            .any(|j| j.state != "completed");
        let ended_now = held.is_some_and(|a| a.status != "completed");
        let unseen = !held_jobs.values().any(|j| of_it(&j));
        if run.status != "completed" || ended_now || going_jobs || unseen {
            asked.push((run.id, run.run_attempt, run.status.clone()));
        }
    }
    statements.extend(unlisted(config, token, watched, head, &runs, &attempts).await?);

    // The jobs of a CI run's attempt while the run still runs, while the host knows no job of
    // its runner there (its leg), or while one it knows still goes.
    for streamed in &streamed {
        let (run, attempt) = (streamed.run_id, streamed.run_attempt);
        let of_it: Vec<&HeldJob> = held_jobs
            .values()
            .filter(|j| (j.workflow_run, j.run_attempt) == (run, attempt))
            .collect();
        let leg_known = of_it
            .iter()
            .any(|j| j.runner.as_deref() == Some(streamed.runner_name.as_str()));
        let going = of_it.iter().any(|j| j.state != "completed");
        let wanted = streamed.state == "running" || !leg_known || going;
        if wanted && !asked.iter().any(|(r, a, _)| (*r, *a) == (run, attempt)) {
            asked.push((run, attempt, String::new()));
        }
    }
    let mut cancels = Vec::new();
    let mut moved = false;
    for (run, attempt, _) in &asked {
        let listed = github::jobs(token, config, repository, *run, *attempt).await?;
        for job in &listed {
            let held = held_jobs.get(&job.id);
            let state = job.status.as_str();
            let newer = held.is_none_or(|h| {
                rank(state) > rank(&h.state) || (h.runner.is_none() && job.runner.is_some())
            });
            // A job the host already holds as ended may still leave its run open: the run's
            // done never came and the write that would have closed it was lost. Its run is
            // closed now, as when the job's end was first heard.
            let leaves_open = !newer
                && state == "completed"
                && streamed.iter().any(|s| {
                    (s.run_id, s.run_attempt) == (*run, *attempt)
                        && s.state == "running"
                        && job.runner.as_deref() == Some(s.runner_name.as_str())
                });
            if !newer && !leaves_open {
                continue;
            }
            if newer {
                moved = true;
                statements.push(keep_job(
                    &watched.repo,
                    &watched.branch,
                    *run,
                    *attempt,
                    job,
                ));
            }
            if state == "completed" {
                cancels
                    .extend(ended(db, &watched.repo, work, (*run, *attempt), job, &listed).await?);
            }
        }
    }
    Ok((statements, cancels, moved))
}

/// What the host holds of the branch's Actions: the attempts of the heads of `runs` and the
/// work's, the attempts its CI runs came from, and the jobs of its branch.
struct Held {
    attempts: BTreeMap<(u64, u32), HeldAttempt>,
    streamed: Vec<Streamed>,
    jobs: BTreeMap<u64, HeldJob>,
}

/// Reads what the host holds of the Actions of the branch of `watched`, work `work` at `head`.
async fn held(
    db: &D1Database,
    watched: &Watched,
    work: &str,
    head: &str,
    runs: &[github::WorkflowRun],
) -> worker::Result<Held> {
    let mut heads: BTreeSet<&str> = runs.iter().map(|r| r.head.as_str()).collect();
    heads.insert(head);
    let heads = serde_json::to_string(&heads)?;
    let held = db
        .batch(vec![
            db.prepare(
                "SELECT workflow_run, run_attempt, head, status FROM attempts \
                 WHERE repo = ?1 AND head IN (SELECT value FROM json_each(?2))",
            )
            .bind(&[watched.repo.as_str().into(), heads.as_str().into()])?,
            // The attempts the work's CI runs came from, of its head or still running: a job of
            // one may have ended without its run saying done, and a run's job names its leg.
            db.prepare(
                "SELECT DISTINCT json_extract(source, '$.run_id') AS run_id, \
                 json_extract(source, '$.run_attempt') AS run_attempt, \
                 json_extract(source, '$.runner_name') AS runner_name, state FROM runs \
                 WHERE work = ?1 AND json_extract(source, '$.kind') = 'ci' \
                 AND (state = 'running' OR head = ?2)",
            )
            .bind(&[work.into(), head.into()])?,
            db.prepare("SELECT id, workflow_run, run_attempt, state, runner FROM jobs WHERE repo = ?1 AND branch = ?2")
                .bind(&[
                    watched.repo.as_str().into(),
                    watched.branch.as_str().into(),
                ])?,
        ])
        .await?;
    let [attempts, streamed, held_jobs] = held.as_slice() else {
        return Err(worker::Error::RustError(
            "D1 answered another number of results".into(),
        ));
    };
    let attempts = attempts
        .results::<HeldAttempt>()?
        .into_iter()
        .map(|a| ((a.workflow_run, a.run_attempt), a))
        .collect();
    let streamed = streamed.results::<Streamed>()?;
    let jobs = held_jobs
        .results::<HeldJob>()?
        .into_iter()
        .map(|j| (j.id, j))
        .collect();
    Ok(Held {
        attempts,
        streamed,
        jobs,
    })
}

/// The writes for each attempt of `head` still going that the newest `runs` no longer list and
/// no newer attempt of its workflow run replaced: GitHub is asked about it by itself.
async fn unlisted(
    config: &Config,
    token: &str,
    watched: &Watched,
    head: &str,
    runs: &[github::WorkflowRun],
    attempts: &BTreeMap<(u64, u32), HeldAttempt>,
) -> worker::Result<Vec<Statement>> {
    let mut statements = Vec::new();
    for ((run, attempt), held) in attempts {
        let listed = runs
            .iter()
            .any(|r| r.id == *run && r.run_attempt >= *attempt);
        let replaced = attempts.keys().any(|(r, a)| r == run && a > attempt);
        let going = !matches!(held.status.as_str(), "completed" | "action_required");
        if held.head != head || !going || listed || replaced {
            continue;
        }
        let status = github::attempt(token, config, &watched.repository, *run, *attempt).await?;
        if status != held.status {
            statements.push(Statement::new(
                "UPDATE attempts SET status = ?4, heard = ?5 \
                 WHERE repo = ?1 AND workflow_run = ?2 AND run_attempt = ?3 AND status != 'completed'",
                [
                    watched.repo.as_str().into(),
                    (*run as f64).into(),
                    f64::from(*attempt).into(),
                    status.into(),
                    (now() as f64).into(),
                ],
            ));
        }
    }
    Ok(statements)
}

/// The statement that keeps where attempt `key` of a workflow run stands, if it is of a proof
/// workflow of `repo`, never moving a completed one.
fn keep_attempt(repo: &str, key: (u64, u32), head: &str, path: &str, status: &str) -> Statement {
    Statement::new(
        "INSERT INTO attempts (repo, workflow_run, run_attempt, head, path, status, heard) \
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7 WHERE EXISTS ( \
           SELECT 1 FROM works w JOIN runs r ON r.work = w.id \
           WHERE w.repo = ?1 AND json_extract(r.source, '$.workflow') = ?5) \
         OR EXISTS ( \
           SELECT 1 FROM runs r JOIN works w ON w.id = r.work \
           WHERE json_extract(r.source, '$.run_id') = ?2 AND w.repo = ?1) \
         ON CONFLICT (repo, workflow_run, run_attempt) \
           DO UPDATE SET status = excluded.status, heard = excluded.heard \
           WHERE attempts.status != 'completed'",
        [
            repo.into(),
            (key.0 as f64).into(),
            f64::from(key.1).into(),
            head.into(),
            path.into(),
            status.into(),
            (now() as f64).into(),
        ],
    )
}

/// The statement that keeps `job` of attempt `attempt` of workflow run `run`, never moving it
/// back to a state it passed: an older answer never overwrites a newer one.
fn keep_job(
    repo: &str,
    branch: &str,
    run: u64,
    attempt: u32,
    job: &github::ActionsJob,
) -> Statement {
    Statement::new(
        format!(
            "INSERT INTO jobs (repo, id, workflow_run, run_attempt, runner, name, head, branch, state, url, since, conclusion) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
             ON CONFLICT (repo, id) DO UPDATE SET state = excluded.state, head = excluded.head, \
             runner = COALESCE(excluded.runner, jobs.runner), url = COALESCE(excluded.url, jobs.url), \
             conclusion = COALESCE(excluded.conclusion, jobs.conclusion) \
             WHERE {} >= {}",
            rank_sql("excluded.state"),
            rank_sql("jobs.state")
        ),
        [
            repo.into(),
            (job.id as f64).into(),
            (run as f64).into(),
            f64::from(attempt).into(),
            job.runner.clone().map_or(Value::Null, Into::into),
            job.name.as_str().into(),
            job.head.as_str().into(),
            job.branch.as_deref().unwrap_or(branch).into(),
            job.status.as_str().into(),
            job.url.clone().map_or(Value::Null, Into::into),
            (now() as f64).into(),
            job.conclusion.clone().map_or(Value::Null, Into::into),
        ],
    )
}

/// The writes that close, as cancelled, the CI run of `work` still running that the completed
/// `job` was (`jobs::own`): the job ended without the run saying done. `listed` are the jobs of
/// its attempt, as GitHub listed them.
async fn ended(
    db: &D1Database,
    repo: &str,
    work: &str,
    (run, attempt): (u64, u32),
    job: &github::ActionsJob,
    listed: &[github::ActionsJob],
) -> worker::Result<Vec<Write>> {
    let Some(runner) = &job.runner else {
        return Ok(Vec::new());
    };
    // Every job of the attempt this runner took.
    let names = listed
        .iter()
        .filter(|j| j.runner.as_deref() == Some(runner.as_str()))
        .map(|j| j.name.as_str());
    let names: Vec<&str> = names.collect();
    let rows = db
        .prepare(format!(
            "{RUNS} WHERE r.work = ?5 AND w.repo = ?1 AND r.state = 'running' AND json_extract(r.source, '$.kind') = 'ci' \
             AND json_extract(r.source, '$.run_id') = ?2 AND json_extract(r.source, '$.run_attempt') = ?3 \
             AND json_extract(r.source, '$.runner_name') = ?4"
        ))
        .bind(&[
            repo.into(),
            (run as f64).into(),
            f64::from(attempt).into(),
            runner.as_str().into(),
            work.into(),
        ])?
        .all()
        .await?
        .results::<RunRow>()?;
    let mut writes = Vec::new();
    for row in rows {
        let own = match row.source()? {
            Source::Ci { job: id, .. } => {
                jobs::own(names.iter().copied(), &id) == Some(job.name.as_str())
            }
            Source::Local { .. } => false,
        };
        if own {
            writes.push(cancelled(&row.id, false));
        }
    }
    Ok(writes)
}

/// How an observing ended, for when the work is due next.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    /// GitHub was not read: it is tried again at the next due time.
    Failed,
    /// GitHub said where the work stands.
    Settled,
    /// It said so, but still computes whether the pull request merges (`Observed::computing`).
    Computing,
}

/// Stores when work `work` is due next from where it now stands and how observing it `ended`,
/// and answers it (seconds since the epoch; None when nothing is left to watch). A hint or a run
/// that made it due again while it was observed (its `hinted` count moved from `hinted`) keeps
/// the time it set.
pub(crate) async fn schedule(
    db: &D1Database,
    work: &str,
    hinted: f64,
    ended: Ended,
) -> worker::Result<Option<f64>> {
    #[derive(Deserialize)]
    struct Standing {
        head: Option<String>,
        pull: Option<f64>,
        review: Option<String>,
        due: Option<f64>,
        due_step: Option<f64>,
        hinted: f64,
        closed: f64,
        closed_at: Option<f64>,
        owed: f64,
        running: f64,
        silent_at: Option<f64>,
        unread: f64,
    }
    let Some(standing) = db
        .prepare(
            "SELECT head, pull, review, due, due_step, hinted, unread, \
             (COALESCE((SELECT closed FROM pulls WHERE pulls.repo = works.repo AND pulls.number = works.pull), 0) \
               OR gone IS NOT NULL) AS closed, \
             COALESCE((SELECT closed_at FROM pulls WHERE pulls.repo = works.repo AND pulls.number = works.pull), gone) AS closed_at, \
             EXISTS (SELECT 1 FROM outbox WHERE work = works.id AND blocked IS NULL AND desired != '' \
               AND (sent_hash IS NULL OR sent_hash != desired_hash)) AS owed, \
             EXISTS (SELECT 1 FROM runs WHERE work = works.id AND state = 'running') AS running, \
             (SELECT MIN(touched) FROM runs WHERE work = works.id AND state = 'running' \
               AND json_extract(source, '$.kind') = 'local') AS silent_at \
             FROM works WHERE id = ?1",
        )
        .bind(&[work.into()])?
        .first::<Standing>(None)
        .await?
    else {
        return Ok(None);
    };
    if standing.hinted != hinted {
        return Ok(standing.due);
    }
    let now = now() as f64;
    // A silent local run is closed an hour after it last spoke.
    let silent = standing.silent_at.map(|at| at + SILENT_SECONDS + 1.0);
    let review = standing
        .review
        .as_deref()
        .and_then(|r| serde_json::from_str::<Review>(r).ok());
    // A stuck review is watched as one waiting on CI, so the sweep looks again within 10
    // minutes, as the pages promise a person who may not Check again.
    let waits_on_ci = standing.running != 0.0
        || review
            .as_ref()
            .is_some_and(|r| matches!(r.state, State::Ci | State::Running) || r.stuck.is_some());
    let mut step = standing.due_step.unwrap_or(FIRST_STEP);
    // A work with neither a head nor a pull request only local runs made: nothing on GitHub to
    // watch. One whose pull request GitHub has not yet told its head of is watched as one
    // waiting on CI, so a first observing that failed is tried again soon.
    let open = standing.closed == 0.0;
    // Nothing it still owes GitHub: every record confirmed, or refused for good. A week after
    // it closed no CI job of it still runs (GitHub stops one within days), so a review still
    // waiting on CI then waits on nothing, as one whose pull request closed before CI ran does.
    let settled = standing.owed == 0.0;
    let due = if standing.head.is_none() && standing.pull.is_none() {
        silent
    } else if ended == Ended::Computing && open {
        let due = now + step;
        step = (step * 2.0).clamp(FIRST_STEP, LONGEST_STEP);
        Some(due)
    } else if (waits_on_ci || standing.head.is_none() || standing.unread != 0.0) && open {
        step = (step * 2.0).clamp(FIRST_STEP, LONGEST_STEP);
        Some(now + step)
    } else if standing.pull.is_some() && open {
        Some(now + HOURLY)
    } else if !open
        && settled
        && standing
            .closed_at
            .is_some_and(|at| at + CLOSED_WATCH <= now)
    {
        // Closed a week ago, its review final and GitHub told: only a hint wakes it again.
        None
    } else {
        Some(now + DAILY)
    };
    let due = match (due, silent) {
        (Some(due), Some(silent)) => Some(due.min(silent)),
        (due, _) => due,
    };
    let mut writes = vec![
        // Nor over the time a write set meanwhile that found films it could not read (`again`).
        db.prepare("UPDATE works SET due = ?2, due_step = ?3 WHERE id = ?1 AND hinted = ?4 AND unread = ?5")
            .bind(&[
                work.into(),
                due.map_or(wasm_bindgen::JsValue::NULL, Into::into),
                step.into(),
                hinted.into(),
                standing.unread.into(),
            ])?,
    ];
    // Only an observing that read GitHub counts for Check again; a failed one is tried again
    // at the next due time and Check again says GitHub has not answered.
    if ended != Ended::Failed {
        writes.push(
            db.prepare("UPDATE works SET observed = ?2, observed_hinted = MAX(COALESCE(observed_hinted, 0), ?3) WHERE id = ?1")
                .bind(&[work.into(), now.into(), hinted.into()])?,
        );
    }
    db.batch(writes).await?;
    // A hint that came between reading and storing keeps the time it set.
    Ok(self::due(db, work).await?.0)
}

/// Whether what the films of work `work` are checked against could not be read when its review was
/// last derived.
pub(crate) async fn unread(db: &D1Database, work: &str) -> worker::Result<bool> {
    let unread: Option<f64> = db
        .prepare("SELECT unread FROM works WHERE id = ?1")
        .bind(&[work.into()])?
        .first(Some("unread"))
        .await?;
    Ok(unread.is_some_and(|unread| unread != 0.0))
}

/// When work `work` is due, as stored, and how many hints and run openings made it due so far.
pub(crate) async fn due(db: &D1Database, work: &str) -> worker::Result<(Option<f64>, f64)> {
    #[derive(Deserialize)]
    struct Due {
        due: Option<f64>,
        hinted: f64,
    }
    let due = db
        .prepare("SELECT due, hinted FROM works WHERE id = ?1")
        .bind(&[work.into()])?
        .first::<Due>(None)
        .await?;
    Ok(due.map_or((None, 0.0), |d| (d.due, d.hinted)))
}

/// The statement that makes work `work` due by `at` at the latest, its cadence starting over:
/// a run opened, so GitHub has more to say soon. It counts as a hint only when it makes the work
/// due sooner (a local run's wake an hour on usually does not).
pub(crate) fn wake_by(work: &str, at: f64) -> Statement {
    Statement::new(
        "UPDATE works SET hinted = hinted + (due IS NULL OR ?2 < due), \
         due = MIN(COALESCE(due, ?2), ?2), due_step = ?3 WHERE id = ?1",
        [work.into(), at.into(), FIRST_STEP.into()],
    )
}

/// The statement that makes work `work` due on its cadence, within ten minutes, or sooner when it
/// already is, since something its review needs could not be read. It is no hint: GitHub has
/// nothing new to say, so an observing that goes on still counts for Check again, and
/// `schedule` keeps the cadence from there.
pub(crate) fn again(work: &str) -> Statement {
    Statement::new(
        "UPDATE works SET due = MIN(COALESCE(due, ?2 + COALESCE(due_step, ?3)), \
         ?2 + COALESCE(due_step, ?3)) WHERE id = ?1",
        [work.into(), (now() as f64).into(), FIRST_STEP.into()],
    )
}

/// A webhook's hint that GitHub has news of work `work`: it is due now, and its room wakes to
/// observe it.
pub(crate) async fn hint(env: &Env, work: &str) -> worker::Result<()> {
    env.d1("DB")?
        .prepare("UPDATE works SET due = ?2, due_step = ?3, hinted = hinted + 1 WHERE id = ?1")
        .bind(&[work.into(), (now() as f64).into(), FIRST_STEP.into()])?
        .run()
        .await?;
    room::wake(env, work).await
}

/// How long Check again waits for the room to observe its work before it answers that the page
/// will show what GitHub says, in milliseconds, and how often it looks meanwhile.
const CHECK_WAIT_MS: u64 = 20_000;
const CHECK_STEP_MS: u64 = 250;

/// Check again: work `work` is observed now, as the sweep observes it (`hint`), and this waits
/// until its room did, so the answer says where review stands after. True once observed, false
/// when the room did not finish in time (it still does, and the work's pages hear of it). Running
/// it twice only observes twice: what observing writes compares rows, so a second time changes
/// nothing GitHub did not change.
pub(crate) async fn check(env: &Env, work: &str) -> worker::Result<bool> {
    let db = env.d1("DB")?;
    hint(env, work).await?;
    let (_, hinted) = due(&db, work).await?;
    let mut waited = 0;
    while waited < CHECK_WAIT_MS {
        worker::Delay::from(std::time::Duration::from_millis(CHECK_STEP_MS)).await;
        waited += CHECK_STEP_MS;
        let observed: Option<f64> = db
            .prepare("SELECT observed_hinted FROM works WHERE id = ?1")
            .bind(&[work.into()])?
            .first(Some("observed_hinted"))
            .await?;
        if observed.is_some_and(|count| count >= hinted) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The hint for the work of branch `branch` of `repo` (lowercased), if there is one.
pub(crate) async fn hint_branch(env: &Env, repo: &str, branch: &str) -> worker::Result<()> {
    let work: Option<String> = env
        .d1("DB")?
        .prepare("SELECT id FROM works WHERE repo = ?1 AND branch = ?2")
        .bind(&[repo.into(), branch.into()])?
        .first(Some("id"))
        .await?;
    match work {
        Some(work) => hint(env, &work).await,
        None => Ok(()),
    }
}

/// How many pull requests into a base are observed at once when it moves; the others are on their
/// hourly cadence.
const HINTED_AT_ONCE: f64 = 50.0;

/// The hint that base branch `base` of `repo` (lowercased) moved on: whether each open pull request
/// into it still merges is GitHub's to say again, so their works are due now, those that changed
/// last first. A room that does not wake is logged, and the others still are.
pub(crate) async fn hint_into(env: &Env, repo: &str, base: &str) -> worker::Result<()> {
    #[derive(Deserialize)]
    struct Moved {
        id: String,
    }
    let works = env
        .d1("DB")?
        .prepare(
            "UPDATE works SET due = ?3, due_step = ?4, hinted = hinted + 1 WHERE id IN ( \
               SELECT w.id FROM works w WHERE w.repo = ?1 AND w.base = ?2 AND w.pull IS NOT NULL AND w.gone IS NULL \
               AND NOT COALESCE((SELECT closed FROM pulls p WHERE p.repo = w.repo AND p.number = w.pull), 0) \
               ORDER BY w.active DESC LIMIT ?5) \
             RETURNING id",
        )
        .bind(&[
            repo.into(),
            base.into(),
            (now() as f64).into(),
            FIRST_STEP.into(),
            HINTED_AT_ONCE.into(),
        ])?
        .all()
        .await?
        .results::<Moved>()?;
    for work in works {
        if let Err(error) = room::wake(env, &work.id).await {
            worker::console_error!("the room of work {} did not wake: {error}", work.id);
        }
    }
    Ok(())
}

/// The schedule's watchdog: wakes the rooms of works whose due time passed a while ago, as an
/// alarm Cloudflare gave up on leaves them, the most overdue first. A room that does not wake
/// is logged, and the others still are.
pub(crate) async fn watchdog(env: &Env) -> worker::Result<()> {
    #[derive(Deserialize)]
    struct Overdue {
        id: String,
    }
    let overdue = env
        .d1("DB")?
        .prepare("SELECT id FROM works WHERE due IS NOT NULL AND due < ?1 ORDER BY due LIMIT ?2")
        .bind(&[(now() as f64 - OVERSLEPT).into(), WOKEN_PER_RUN.into()])?
        .all()
        .await?
        .results::<Overdue>()?;
    for work in overdue {
        if let Err(error) = room::wake(env, &work.id).await {
            worker::console_error!("the room of work {} did not wake: {error}", work.id);
        }
    }
    Ok(())
}
