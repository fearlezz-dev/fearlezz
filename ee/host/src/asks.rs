//! What a work the host proves asks of people, in their own spaces: a look at its pictures, an
//! accept of a weaker proof, a merge, and a review stuck past the sweep. These come from the
//! work, never from an agent.
//!
//! Where review of a head stands says what the work asks (`wanted`): a look while a picture
//! waits for one, an accept while what it weakens waits for an admin, a merge once its proof
//! passed, every picture looks right and GitHub says it merges (and while a merge it was given
//! is owed GitHub, or GitHub refused it, which the ask says in plain words), and something by
//! hand once its review stayed stuck after the sweep looked again (`Stuck::past_sweep`). Nothing
//! once its pull request merged or closed.
//!
//! Whose space it goes to: each person with write access whose sessions work on its repository
//! and branch (`places`, as their companion said in the board's window), else its pull
//! request's author when they use the host; and of those, each ask only to who may answer it (an
//! accept to an admin, the rest to write access), as GitHub lists the repository's collaborators
//! to the app. A person it asked before and no longer asks is told so.
//!
//! The work's room hands it out (`fan_out`) on its alarm, after every write that can move its
//! review and whenever it observes the work, so the sweep repairs one that failed. What each
//! space took is kept (`asked`): asking the same again sends nothing, and a space settles the
//! same asks twice to the same waits. A space whose session marked full send works on the
//! branch answers the asks itself; the room carries out what it took, as the person's answer
//! is carried out (`answer`): a look gives the looks right verdicts, an accept accepts and runs
//! the proof job again, a merge is owed GitHub (`outbox::merge`). A merge closes its wait only
//! once GitHub merged it.

use std::collections::BTreeMap;

use fearlezz_proof::review::{Review, Role, State};
use fearlezz_track::{Answer as Reply, Signal, Wait, WaitKind, WorkAsk};
use serde::Deserialize;
use worker::{D1Database, Env, Method};

use crate::access::{self, Action, Person, Viewer};
use crate::space::{self, Ask, Asks, Settled};
use crate::work::{self, Derive, RunRow, Statement, Write, read};
use crate::{Answer, Config, Refusal, admin, now, outbox, room, say};

/// How long a session naming a place keeps its person asked about the work there: the board's
/// window, in milliseconds.
const LINKED_MS: f64 = 8.0 * 24.0 * 60.0 * 60.0 * 1000.0;

/// A work as the asks read it.
#[derive(Deserialize)]
struct Facts {
    repo: String,
    repository: String,
    branch: String,
    pull: Option<f64>,
    pull_title: Option<String>,
    head: Option<String>,
    review: Option<String>,
    mergeable: Option<f64>,
    author: Option<String>,
    closed: f64,
}

async fn facts(db: &D1Database, work: &str) -> worker::Result<Option<Facts>> {
    db.prepare(
        "SELECT repo, repository, branch, pull, pull_title, head, review, mergeable, author, \
         (COALESCE((SELECT closed FROM pulls p WHERE p.repo = works.repo AND p.number = works.pull), 0) \
           OR gone IS NOT NULL) AS closed \
         FROM works WHERE id = ?1",
    )
    .bind(&[work.into()])?
    .first(None)
    .await
}

/// The work as it stands and what it asks, each ask with the role it needs.
type Wanted = (WorkAsk, Vec<(Ask, Role)>);

/// What work `work` asks now; none when it asks nothing: no open pull request, or no review
/// of its head yet.
fn wanted(
    work: &str,
    facts: &Facts,
    merge: Option<&outbox::Merge>,
    now: f64,
) -> worker::Result<Option<Wanted>> {
    let (Some(pull), Some(head), Some(review)) = (facts.pull, &facts.head, &facts.review) else {
        return Ok(None);
    };
    let review: Review = read(review)?;
    if facts.closed != 0.0 || review.head != *head {
        return Ok(None);
    }
    let merge = merge.filter(|m| m.head == *head);
    if merge.is_some_and(|m| m.merged) {
        return Ok(None);
    }
    let pull = pull as u64;
    let title = facts.pull_title.clone().unwrap_or_default();
    let ask = |kind, words: String| Ask {
        kind,
        words,
        refused: None,
    };
    let mut asks = Vec::new();
    if let Some(stuck) = review.stuck.as_ref().filter(|s| s.past_sweep(now)) {
        let words = format!(
            "Review of #{pull} is stuck: {}. Check again on its page, or run its proof again.",
            stuck.said
        );
        asks.push((ask(WaitKind::ByHand, words), Role::Write));
    }
    if review.weakenings_wait() {
        let words =
            format!("The proof of #{pull} is weaker than its base requires: accept it or not.");
        asks.push((ask(WaitKind::Accept, words), Role::Admin));
    }
    if review.state == State::Waits {
        let n = review.waiting().count();
        let pictures = if n == 1 { "picture" } else { "pictures" };
        let words = format!("{n} {pictures} of #{pull} wait for a look on its page.");
        asks.push((ask(WaitKind::Look, words), Role::Write));
    }
    // A merge it was given and GitHub refused is shown while its review still passes, so the
    // refusal is said; a yes merges only while GitHub also says it merges.
    let approved = review.state == State::Approved;
    if approved && (facts.mergeable == Some(1.0) || merge.is_some()) {
        let mut merging = ask(WaitKind::Merge, format!("Merge #{pull}: {title}"));
        merging.refused = merge.and_then(|m| m.refused.clone());
        asks.push((merging, Role::Write));
    }
    let asked = WorkAsk {
        work: work.to_owned(),
        repository: facts.repository.clone(),
        branch: facts.branch.clone(),
        pull,
        title,
        head: head.clone(),
        path: work::page_path(&facts.repository, &facts.branch, Some(pull)),
    };
    Ok(Some((asked, asks)))
}

/// What a room carries out for full send once the spaces took it: the writes to run in the
/// room, and the CI runs whose failed proof job runs again after.
#[derive(Default)]
pub(crate) struct Acted {
    pub writes: Vec<Write>,
    pub reruns: Vec<RunRow>,
    /// The waits the writes carry out, each with its person, opened again if they fail.
    pub taken: Vec<(u64, u64)>,
}

/// A person a work may ask: their GitHub user id, login and role on the repository.
struct Asked {
    id: u64,
    login: String,
    role: Role,
}

/// Hands what work `work` asks to the spaces of the people it asks, and to those it asked before
/// and no longer asks, sending each only what changed for it; answers what full send took there
/// for the room to carry out. Only the work's room calls it, on its alarm. A space that could
/// not be told is told on the next alarm.
pub(crate) async fn fan_out(env: &Env, config: &Config, work: &str) -> worker::Result<Acted> {
    #[derive(Deserialize)]
    struct Sent {
        user_id: f64,
        sent: Option<String>,
    }
    let db = env.d1("DB")?;
    let Some(facts) = facts(&db, work).await? else {
        return Ok(Acted::default());
    };
    let sent: BTreeMap<u64, Option<String>> = db
        .prepare("SELECT user_id, sent FROM asked WHERE work = ?1")
        .bind(&[work.into()])?
        .all()
        .await?
        .results::<Sent>()?
        .into_iter()
        .map(|s| (s.user_id as u64, s.sent))
        .collect();
    let merge = match facts.pull {
        Some(pull) => outbox::merge_of(&db, &facts.repo, pull as u64).await?,
        None => None,
    };
    let at = now() as f64;
    let (asked, asks) = match wanted(work, &facts, merge.as_ref(), at)? {
        Some((asked, asks)) => (Some(asked), asks),
        None => (None, Vec::new()),
    };
    if asks.is_empty() && sent.is_empty() {
        return Ok(Acted::default());
    }
    let people = if asks.is_empty() {
        Vec::new()
    } else {
        people(env, config, &db, &facts).await?
    };
    // Each person's asks; a person asked before gets none when the work no longer asks them.
    let mut each: BTreeMap<u64, (String, Vec<Ask>)> = sent
        .keys()
        .map(|id| (*id, (String::new(), Vec::new())))
        .collect();
    for person in &people {
        let theirs = asks
            .iter()
            .filter(|(_, needs)| person.role >= *needs)
            .map(|(ask, _)| ask.clone())
            .collect();
        each.insert(person.id, (person.login.clone(), theirs));
    }
    let mut acted = Acted::default();
    for (id, (login, theirs)) in each {
        // A work that asks nothing names itself as it last stood to close its waits.
        let Some(work_asked) = asked.clone().or_else(|| closing(work, &facts)) else {
            continue;
        };
        let merged = merge
            .as_ref()
            .is_some_and(|m| m.merged && m.head == work_asked.head);
        let payload = Asks {
            work: work_asked,
            each: theirs,
            merged,
        };
        let text = serde_json::to_string(&payload)?;
        if sent.get(&id).cloned().flatten().as_deref() == Some(text.as_str()) {
            continue;
        }
        let settled = match tell(env, &db, work, id, &payload, text).await {
            Ok(Some(settled)) => settled,
            Ok(None) => continue,
            Err(error) => {
                worker::console_error!(
                    "the space of {id} did not take what work {work} asks: {error}"
                );
                continue;
            }
        };
        for wait in &settled.taken {
            let before = acted.writes.len();
            match carry_out(&db, work, &facts, wait, &login, &mut acted).await {
                Ok(()) if acted.writes.len() > before => acted.taken.push((id, wait.id)),
                Ok(()) => {
                    reopen(
                        env,
                        id,
                        wait.id,
                        "full send found nothing of its head to carry out",
                    )
                    .await;
                }
                Err(why) => reopen(env, id, wait.id, &why).await,
            }
        }
    }
    Ok(acted)
}

/// Hands person `id` what the work asks of them now, `payload` as `text`, and keeps it as sent;
/// what it changed in their space, or none when their space did not take it.
async fn tell(
    env: &Env,
    db: &D1Database,
    work: &str,
    id: u64,
    payload: &Asks,
    text: String,
) -> worker::Result<Option<Settled>> {
    let mut answer = space::call(env, id, Method::Post, "/asks", Some(text.clone())).await?;
    if answer.status_code() != 200 {
        worker::console_error!(
            "the space of {id} did not take what work {work} asks: {}",
            answer.text().await?
        );
        return Ok(None);
    }
    let settled: Settled = answer.json().await?;
    let keep = if payload.each.is_empty() {
        Statement::new(
            "DELETE FROM asked WHERE work = ?1 AND user_id = ?2",
            [work.into(), (id as f64).into()],
        )
    } else {
        Statement::new(
            "INSERT INTO asked (work, user_id, sent) VALUES (?1, ?2, ?3) \
             ON CONFLICT (work, user_id) DO UPDATE SET sent = excluded.sent",
            [work.into(), (id as f64).into(), text.into()],
        )
    };
    keep.prepare(db)?.run().await?;
    Ok(Some(settled))
}

/// Opens wait `wait` of person `user` again, saying `why`: full send took it, and what it took
/// could not be carried out, so it waits for the person.
pub(crate) async fn reopen(env: &Env, user: u64, wait: u64, why: &str) {
    let body = serde_json::json!({ "why": why }).to_string();
    let path = format!("/refuse?id={wait}");
    if let Err(error) = space::call(env, user, Method::Post, &path, Some(body)).await {
        worker::console_error!("wait {wait} of {user} did not open again: {error}");
    }
}

/// The work as its waits name it when it asks nothing any more, from what the host holds.
fn closing(work: &str, facts: &Facts) -> Option<WorkAsk> {
    let pull = facts.pull? as u64;
    Some(WorkAsk {
        work: work.to_owned(),
        repository: facts.repository.clone(),
        branch: facts.branch.clone(),
        pull,
        title: facts.pull_title.clone().unwrap_or_default(),
        head: facts.head.clone().unwrap_or_default(),
        path: work::page_path(&facts.repository, &facts.branch, Some(pull)),
    })
}

/// Who the work asks, with their role: those with write access whose sessions work on its
/// branch, else its pull request's author when they use the host.
async fn people(
    env: &Env,
    config: &Config,
    db: &D1Database,
    facts: &Facts,
) -> Result<Vec<Asked>, worker::Error> {
    #[derive(Deserialize)]
    struct Linked {
        user_id: f64,
        login: String,
    }
    let roles = admin::roles(env, config, &facts.repository)
        .await
        .map_err(|r| worker::Error::RustError(format!("who may review: {}", r.message)))?;
    let role = |login: &str| {
        let has = |role: &str| {
            roles
                .get(role)
                .and_then(serde_json::Value::as_array)
                .is_some_and(|l| {
                    l.iter()
                        .any(|v| v.as_str().is_some_and(|v| v.eq_ignore_ascii_case(login)))
                })
        };
        if has("admin") {
            Role::Admin
        } else if has("write") {
            Role::Write
        } else {
            Role::Less
        }
    };
    let since = now() as f64 * 1000.0 - LINKED_MS;
    let linked: Vec<Asked> = db
        .prepare("SELECT user_id, login FROM places WHERE repo = ?1 AND branch = ?2 AND last > ?3")
        .bind(&[
            facts.repo.as_str().into(),
            facts.branch.as_str().into(),
            since.into(),
        ])?
        .all()
        .await?
        .results::<Linked>()?
        .into_iter()
        .map(|l| Asked {
            id: l.user_id as u64,
            role: role(&l.login),
            login: l.login,
        })
        .filter(|a| a.role >= Role::Write)
        .collect();
    if !linked.is_empty() {
        return Ok(linked);
    }
    let Some(author) = &facts.author else {
        return Ok(Vec::new());
    };
    let id: Option<f64> = db
        .prepare(
            "SELECT user_id FROM sessions WHERE login = ?1 COLLATE NOCASE AND user_id IS NOT NULL \
             UNION ALL SELECT user_id FROM cli_tokens WHERE login = ?1 COLLATE NOCASE AND user_id IS NOT NULL \
             LIMIT 1",
        )
        .bind(&[author.as_str().into()])?
        .first(Some("user_id"))
        .await?;
    Ok(id
        .map(|id| Asked {
            id: id as u64,
            role: role(author),
            login: author.clone(),
        })
        .into_iter()
        .collect())
}

/// Carries out what full send took for `login` in their space: the writes go to `acted`. Why
/// it could not, in plain words.
async fn carry_out(
    db: &D1Database,
    work: &str,
    facts: &Facts,
    wait: &Wait,
    login: &str,
    acted: &mut Acted,
) -> Result<(), String> {
    let Some(asked) = wait.work() else {
        return Ok(());
    };
    let failed = |e: worker::Error| format!("full send could not carry it out: {e}");
    match wait.kind {
        WaitKind::Merge => {
            acted.writes.push(Write {
                statements: vec![merge_statement(work, facts, asked).await.map_err(failed)?],
                event: None,
                wake: None,
                derive: Derive::No,
            });
        }
        WaitKind::Accept => {
            let run = admin::accepted_run(db, work, &asked.head)
                .await
                .map_err(failed)?
                .ok_or("no finished CI run of its head to accept")?;
            let run = RunRow::find(db, &run)
                .await
                .map_err(failed)?
                .ok_or("no finished CI run of its head to accept")?;
            let (_, write) = say::accept_write(db, &run, login)
                .await
                .map_err(|refusal| refusal.message)?;
            acted.writes.push(write);
            acted.reruns.push(run);
        }
        WaitKind::Look => {
            let review: Option<Review> = facts
                .review
                .as_deref()
                .map(read)
                .transpose()
                .map_err(failed)?;
            if let Some(review) = review.filter(|r| r.head == asked.head) {
                acted.writes.extend(
                    say::looks_right_writes(db, work, &review, login)
                        .await
                        .map_err(failed)?,
                );
            }
        }
        WaitKind::Question | WaitKind::Permission | WaitKind::ByHand | WaitKind::FullSend => {}
    }
    Ok(())
}

/// The statement that owes GitHub the merge `asked` is of.
async fn merge_statement(work: &str, facts: &Facts, asked: &WorkAsk) -> worker::Result<Statement> {
    let of = outbox::Of {
        work,
        repo: &facts.repo,
        repository: &facts.repository,
        branch: &facts.branch,
        pull: asked.pull,
    };
    outbox::merge(&of, &asked.head, &asked.title).await
}

/// A person's answer to wait `id` in their space, as JSON in `body`. A work's merge or accept
/// is checked first (the person's rights, the head unchanged since the ask, still ready), then
/// taken in the space, where the first answer wins, then carried out; one that cannot be
/// carried out opens the wait again saying why. A look is given on the work's page. Anything
/// else is the space's to answer.
pub(crate) async fn answer(
    env: &Env,
    config: &Config,
    person: &Person,
    id: &str,
    body: String,
) -> Answer {
    #[derive(Deserialize)]
    struct Said {
        #[serde(flatten)]
        answer: Reply,
    }
    let id = space::id(id)?;
    let path = format!("/answer?id={id}");
    let user = person.id(env, config).await?;
    let mut found = space::call(env, user, Method::Get, &format!("/wait?id={id}"), None).await?;
    let wait: Option<Wait> = match found.status_code() {
        200 => Some(found.json().await?),
        _ => None,
    };
    let said = serde_json::from_str::<Said>(&body).ok().map(|s| s.answer);
    let marks = wait.as_ref().is_some_and(|w| w.kind == WaitKind::FullSend);
    let Some((wait, asked)) = wait.and_then(|w| w.work().cloned().map(|a| (w, a))) else {
        let answer = space::forward(env, config, person, Method::Post, &path, Some(body)).await?;
        if marks {
            marked(env, config, person).await;
        }
        return Ok(answer);
    };
    if !wait.is_open() || said != Some(Reply::Yes) {
        return space::forward(env, config, person, Method::Post, &path, Some(body)).await;
    }
    let merging = match wait.kind {
        WaitKind::Look => {
            return Err(Refusal::new(
                409,
                format!(
                    "a look is given on the work's page, picture by picture: open {}",
                    asked.path
                ),
            ));
        }
        WaitKind::Merge => true,
        WaitKind::Accept => false,
        WaitKind::Question | WaitKind::Permission | WaitKind::ByHand | WaitKind::FullSend => {
            return space::forward(env, config, person, Method::Post, &path, Some(body)).await;
        }
    };
    let action = if merging {
        Action::Merge
    } else {
        Action::Accept
    };
    let viewer = Viewer::Person(person);
    access::can(env, config, viewer, action, &asked.repository).await?;
    let db = env.d1("DB")?;
    let facts = facts(&db, &asked.work)
        .await?
        .ok_or_else(crate::not_found)?;
    let head = facts.head.clone().unwrap_or_default();
    if head != asked.head {
        let why = format!(
            "the pull request's head moved since this ask, from {} to {}: its new head waits for its own proof",
            short(&asked.head),
            short(&head)
        );
        return refuse(env, user, id, why).await;
    }
    let merge = outbox::merge_of(&db, &facts.repo, asked.pull).await?;
    let still = wanted(&asked.work, &facts, merge.as_ref(), now() as f64)?
        .is_some_and(|(_, asks)| asks.iter().any(|(a, _)| a.kind == wait.kind))
        && (!merging || facts.mergeable == Some(1.0));
    if !still {
        let why = if merging {
            "it is not ready to merge any more: look at its page"
        } else {
            "its proof no longer waits for an accept: look at its page"
        };
        return Err(Refusal::new(409, why));
    }
    let taken = space::forward(env, config, person, Method::Post, &path, Some(body)).await?;
    if taken.status_code() != 200 {
        return Ok(taken);
    }
    let carried = if merging {
        queue_merge(env, &facts, &asked).await
    } else {
        accept(env, config, &db, &asked, &person.login).await
    };
    match carried {
        Ok(()) => Ok(taken),
        // The wait waits for the person again, saying why.
        Err(refusal) => refuse(env, user, id, refusal.message).await,
    }
}

/// Owes GitHub the merge `asked` is of, and wakes the work's room to send it.
async fn queue_merge(env: &Env, facts: &Facts, asked: &WorkAsk) -> Result<(), Refusal> {
    let write = Write {
        statements: vec![merge_statement(&asked.work, facts, asked).await?],
        event: None,
        wake: None,
        derive: Derive::No,
    };
    room::write(env, &asked.work, &write).await?;
    // The merge is owed now; a room that does not wake sends it on its next alarm.
    if let Err(error) = room::wake(env, &asked.work).await {
        worker::console_error!("the room of work {} did not wake: {error}", asked.work);
    }
    Ok(())
}

/// `login` accepts the weakenings of the head `asked` is of, on its newest finished CI run.
/// GitHub not running the proof job again leaves the accept kept: the review shows it.
async fn accept(
    env: &Env,
    config: &Config,
    db: &D1Database,
    asked: &WorkAsk,
    login: &str,
) -> Result<(), Refusal> {
    let run = admin::accepted_run(db, &asked.work, &asked.head)
        .await?
        .ok_or_else(|| Refusal::new(409, "no finished CI run of its head to accept"))?;
    let run = RunRow::find(db, &run).await?.ok_or_else(crate::not_found)?;
    match say::accept_as(env, config, db, &run, login).await {
        Ok(_) => Ok(()),
        Err(refusal) if refusal.status == 502 => {
            worker::console_error!("{}", refusal.message);
            Ok(())
        }
        Err(refusal) => Err(refusal),
    }
}

/// Opens wait `id` of the person `user` again, saying `why`, and refuses the answer with it.
async fn refuse(env: &Env, user: u64, id: u64, why: String) -> Answer {
    let body = serde_json::json!({ "why": why }).to_string();
    space::call(
        env,
        user,
        Method::Post,
        &format!("/refuse?id={id}"),
        Some(body),
    )
    .await?;
    Err(Refusal::new(409, why))
}

/// The first seven characters of a commit.
fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// After `person` marked a session full send: the works where their marked sessions work are
/// asked again, so full send answers what they ask. A failure is logged; the next time each
/// work's room hands out its asks it is asked again anyway once its asks change.
pub(crate) async fn marked(env: &Env, config: &Config, person: &Person) {
    let again = async {
        let user = person.id(env, config).await?;
        let mut places = space::call(env, user, Method::Get, "/marked", None).await?;
        let places: Vec<(String, String)> = places.json().await?;
        let db = env.d1("DB")?;
        for (repo, branch) in places {
            let works: Option<String> = db
                .prepare(
                    "UPDATE asked SET sent = NULL WHERE user_id = ?3 AND work IN \
                     (SELECT id FROM works WHERE repo = ?1 AND branch = ?2) RETURNING work",
                )
                .bind(&[
                    repo.as_str().into(),
                    branch.as_str().into(),
                    (user as f64).into(),
                ])?
                .first(Some("work"))
                .await?;
            if let Some(work) = works {
                room::wake(env, &work).await?;
            }
        }
        Ok::<(), Refusal>(())
    };
    if let Err(refusal) = again.await {
        worker::console_error!("the works of a full send were not asked again: {refusal:?}");
    }
}

/// Keeps where the sessions of `batch` work for the person with GitHub user id `user` and
/// login `login`, and wakes the room of a work at a place they name for the first time, so its
/// asks reach them now.
pub(crate) async fn worked(
    env: &Env,
    user: u64,
    login: &str,
    batch: &fearlezz_track::Batch,
) -> worker::Result<()> {
    #[derive(Deserialize)]
    struct New {
        repo: String,
        branch: String,
    }
    let mut places: BTreeMap<(String, String), i64> = BTreeMap::new();
    for Signal { place, at, .. } in &batch.signals {
        let Some(place) = place else { continue };
        let (Some(repository), Some(branch)) = (&place.repository, &place.branch) else {
            continue;
        };
        let last = places
            .entry((repository.to_lowercase(), branch.clone()))
            .or_insert(*at);
        *last = (*last).max(*at);
    }
    if places.is_empty() {
        return Ok(());
    }
    let db = env.d1("DB")?;
    let mut batch = Vec::new();
    let since = now() as f64 * 1000.0 - LINKED_MS;
    for ((repo, branch), at) in &places {
        let (user, repo, branch): (
            wasm_bindgen::JsValue,
            wasm_bindgen::JsValue,
            wasm_bindgen::JsValue,
        ) = (
            (user as f64).into(),
            repo.as_str().into(),
            branch.as_str().into(),
        );
        // A place new to the person, or one they come back to after it aged out, is named.
        batch.push(
            db.prepare(
                "SELECT ?2 AS repo, ?3 AS branch WHERE NOT EXISTS ( \
                   SELECT 1 FROM places WHERE user_id = ?1 AND repo = ?2 AND branch = ?3 AND last > ?4)",
            )
            .bind(&[user.clone(), repo.clone(), branch.clone(), since.into()])?,
        );
        batch.push(
            db.prepare(
                "INSERT INTO places (user_id, repo, branch, login, last) VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT (user_id, repo, branch) DO UPDATE \
                 SET login = excluded.login, last = max(last, excluded.last)",
            )
            .bind(&[user, repo, branch, login.into(), (*at as f64).into()])?,
        );
    }
    let results = db.batch(batch).await?;
    for result in results.iter().step_by(2) {
        for new in result.results::<New>()? {
            let work: Option<String> = db
                .prepare("SELECT id FROM works WHERE repo = ?1 AND branch = ?2")
                .bind(&[new.repo.as_str().into(), new.branch.as_str().into()])?
                .first(Some("id"))
                .await?;
            if let Some(work) = work {
                room::wake(env, &work).await?;
            }
        }
    }
    Ok(())
}
