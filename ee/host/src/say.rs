//! What a person says on a work's page: a verdict on a picture (write access), an accept of a
//! head's weakenings (admin rights), which runs its failed proof job again, and who the page is
//! shown to, so it offers only what they may do.
//!
//! Only a person in a browser says these. A verdict or an accept takes the session cookie and
//! nothing else: a request that carries an `Authorization` header is refused, whatever token
//! it holds, so no token a program holds (CI's OIDC token, or the CLI's own token to come) can
//! ever give one. It must come from the app origin (`Origin`) as JSON, which a page on another
//! site cannot send with the cookie. Only CI runs are reviewed. A person may leave notes on a
//! local run's pictures (`notes.rs`) and say its stills look right early (`early.rs`).

use std::collections::{BTreeMap, BTreeSet};

use fearlezz_proof::events::Source;
use fearlezz_proof::floor::{self, Weakening};
use fearlezz_proof::look::{Item, Look};
use fearlezz_proof::notes::Note;
use fearlezz_proof::review::{self, Verdict, Word};
use fearlezz_proof::said::{self, Mine, Named, Refused, Said, Say, Saying, Taken, Undone};
use fearlezz_proof::{Proof, events::RunState};
use serde::{Deserialize, Serialize};
use serde_json::json;
use worker::{D1Database, Env, Request, Response};

use crate::access::{self, Action, Viewer};
use crate::evidence::Saved;
use crate::work::{self, Derive, Event, RunRow, Statement, Write, read};
use crate::{Answer, Config, Refusal, early, github, jobs, not_found, notes, now, room, session};

#[derive(Deserialize)]
struct Ask {
    check: String,
    picture: String,
    /// The picture of the same check the person looked at in this one's place, when one look
    /// answers for both. Only an early yes reads it.
    looked: Option<String>,
    /// Whether the person was shown that only their own yes is taken back (`Saying::own`). Only
    /// taking a verdict back reads it.
    #[serde(default)]
    own: bool,
}

/// The run `id`, CI's or local, when `viewer` may see it; a run they may not see is not
/// found.
pub(crate) async fn run(
    env: &Env,
    config: &Config,
    db: &D1Database,
    viewer: Viewer<'_>,
    id: &str,
) -> Result<RunRow, Refusal> {
    let row = RunRow::find(db, id).await?.ok_or_else(not_found)?;
    let read = Action::Read {
        work: Some(&row.work),
    };
    access::can(env, config, viewer, read, &row.repo)
        .await
        .map_err(Refusal::hidden)?;
    Ok(row)
}

/// The commit work `work` is at, as far as the host knows: what CI's runs and GitHub said.
async fn commit_of(db: &D1Database, work: &str) -> worker::Result<Option<String>> {
    db.prepare("SELECT head FROM works WHERE id = ?1")
        .bind(&[work.into()])?
        .first(Some("head"))
        .await
}

/// Refuses a local run, which is the agent's word and never reviewed: `what` is given on a CI
/// run.
pub(crate) fn reviewed(run: &RunRow, what: &str) -> Result<(), Refusal> {
    if !run.local()? {
        return Ok(());
    }
    Err(Refusal::new(
        409,
        format!(
            "this is a local run, which is unproven and never reviewed: {what} on a CI run; notes may be made here"
        ),
    ))
}

/// `POST /api/v2/runs/<run>/verdicts`: a person with write access says a picture of a CI run
/// looks right. It holds for that picture's content, so later runs showing the same keep it.
/// What should change is a note, never a verdict. On a local run it is an early yes, which is no
/// verdict: CI settles whether it counts (`early.rs`). On a CI run it is [`said`] of one picture.
pub async fn verdict(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let person = access::speaker(&req, env, config, "give a verdict").await?;
    let ask: Ask = req
        .json()
        .await
        .map_err(|_| Refusal::new(400, "send {\"check\", \"picture\"}"))?;
    let db = env.d1("DB")?;
    let viewer = Viewer::Person(&person);
    let run = run(env, config, &db, viewer, id).await?;
    access::can(env, config, viewer, Action::Verdict, &run.repository).await?;
    if run.local()? {
        let both = [Some(&ask.picture), ask.looked.as_ref()];
        let named = both
            .into_iter()
            .flatten()
            .map(|p| (ask.check.as_str(), p.as_str()));
        let pictures = Pictures::read(&db, &run, named).await?;
        let (item, _) = pictures.shown(&ask.check, &ask.picture)?;
        let looked = match ask.looked.as_ref().filter(|l| **l != ask.picture) {
            Some(looked) => Some(pictures.shown(&ask.check, looked)?.0),
            None => None,
        };
        let of = (ask.check.as_str(), item, looked);
        let early = early::give(env, config, &db, &person, &run, of).await?;
        return Ok(Response::from_json(&json!({ "early": early }))?.with_status(201));
    }
    let said = one(env, &db, &run, &person.login, ask, Say::LooksRight).await?;
    Ok(Response::from_json(&json!({
        "verdict": said.verdicts.first(),
        "resolved": said.resolved,
        "narrowed": said.narrowed,
    }))?
    .with_status(201))
}

/// `DELETE /api/v2/runs/<run>/verdicts`: a person with write access takes back every verdict
/// on a picture, as a note does, so it waits for a look again wherever it shows, also where a
/// verdict on other content held by the same inputs stood, and the early yes on it. The run may be
/// CI's or a local one. Taking back a verdict that is not there changes nothing.
/// On a film that varies by itself, which asks nobody, a person takes back only their own: nobody is
/// asked again in its place, so someone else's is not theirs to undo.
pub(crate) async fn withdraw(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let person = access::speaker(&req, env, config, "take back a verdict").await?;
    let ask: Ask = req
        .json()
        .await
        .map_err(|_not_json| Refusal::new(400, "send {\"check\", \"picture\"}"))?;
    let db = env.d1("DB")?;
    let viewer = Viewer::Person(&person);
    let run = run(env, config, &db, viewer, id).await?;
    access::can(env, config, viewer, Action::Verdict, &run.repository).await?;
    one(env, &db, &run, &person.login, ask, Say::TakeBack).await?;
    Ok(Response::from_json(&json!({}))?)
}

/// `POST /api/v2/runs/<run>/said`: what a person with write access said of pictures of a CI run,
/// in the order they said it, taken in one write: one read of the run, one event, one review. A
/// saying that no longer fits (the picture shows something else, or waits for no look) is refused
/// by itself and named in the answer; the rest hold. With `rest` they are everything that was left
/// to look at, and `409` once the work has a newer head; or that taken back, which is of the
/// person's own words on what the pictures show, and of nothing else on them.
pub(crate) async fn said(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let person = access::speaker(&req, env, config, "give a verdict").await?;
    let ask: said::Ask = req.json().await.map_err(|_not_json| {
        Refusal::new(
            400,
            "send {\"said\": [{\"check\", \"picture\", \"say\", \"key\"?}], \"rest\"?}",
        )
    })?;
    if ask.said.is_empty() || ask.said.len() > said::MOST {
        return Err(Refusal::new(
            400,
            format!("say it of 1 to {} pictures at once", said::MOST),
        ));
    }
    if ask.rest {
        let right = |s: &Saying| s.say == Say::LooksRight && s.key.is_some();
        let back = |s: &Saying| s.say == Say::TakeBack;
        if !ask.said.iter().all(right) && !ask.said.iter().all(back) {
            return Err(Refusal::new(
                400,
                "everything left to look at is said to look right, each with the key of what it showed, or all of it is taken back",
            ));
        }
    }
    fits(ask.id.as_deref(), &ask.after)?;
    let db = env.d1("DB")?;
    let viewer = Viewer::Person(&person);
    let run = run(env, config, &db, viewer, id).await?;
    reviewed(&run, "many pictures are judged at once")?;
    access::can(env, config, viewer, Action::Verdict, &run.repository).await?;
    let (_, refused) = take(env, &db, &run, &person.login, &ask).await?;
    Ok(Response::from_json(&said::Answer { refused })?)
}

/// `login` says `say` of the one picture `ask` names: what came of it, or why it was refused.
async fn one(
    env: &Env,
    db: &D1Database,
    run: &RunRow,
    login: &str,
    ask: Ask,
    say: Say,
) -> Result<Said, Refusal> {
    let ask = said::Ask {
        said: vec![Saying {
            check: ask.check,
            picture: ask.picture,
            say,
            key: None,
            own: ask.own,
            mine: false,
            notes: None,
        }],
        rest: false,
        id: None,
        after: Vec::new(),
    };
    let (said, refused) = take(env, db, run, login, &ask).await?;
    match refused.into_iter().next() {
        Some(refused) => Err(Refusal::new(409, refused.error)),
        None => Ok(said),
    }
}

/// Refuses ids of asks that are too long, or too many, to keep.
pub(crate) fn fits(id: Option<&str>, after: &[String]) -> Result<(), Refusal> {
    if after.len() > said::AFTER_MOST {
        return Err(Refusal::new(
            400,
            format!("name at most {} asks in `after`", said::AFTER_MOST),
        ));
    }
    let mut ids = id.into_iter().chain(after.iter().map(String::as_str));
    if ids.any(|id| id.is_empty() || id.len() > said::ID_MAX) {
        return Err(Refusal::new(
            400,
            format!("an ask's id has 1 to {} characters", said::ID_MAX),
        ));
    }
    Ok(())
}

/// How long what overtook an ask is kept, in seconds: far longer than a request is under way.
const OVERTAKEN_FOR: f64 = 24.0 * 60.0 * 60.0;

/// What `login` said of the pictures `named` of work `work` after their asks `after`, which
/// may arrive later than this write and then say nothing of them.
pub(crate) fn overtake(
    work: &str,
    login: &str,
    after: &[String],
    named: &[Named],
) -> Result<[Statement; 2], Refusal> {
    let at = now() as f64;
    Ok([
        Statement::new(
            "DELETE FROM overtaken WHERE at < ?1",
            [(at - OVERTAKEN_FOR).into()],
        ),
        Statement::new(
            "INSERT INTO overtaken (work, login, ask, check_id, picture, at) \
             SELECT ?1, ?2, a.value, json_extract(s.value, '$.check'), json_extract(s.value, '$.picture'), ?5 \
             FROM json_each(?3) a, json_each(?4) s WHERE true ON CONFLICT DO NOTHING",
            [
                work.into(),
                login.into(),
                serde_json::to_string(after)?.into(),
                serde_json::to_string(named)?.into(),
                at.into(),
            ],
        ),
    ])
}

/// The pictures of work `work` `login` said something of after their ask `id`, which arrived first.
async fn overtaken(
    db: &D1Database,
    work: &str,
    login: &str,
    id: &str,
) -> Result<BTreeSet<Named>, Refusal> {
    Ok(db
        .prepare(
            "SELECT check_id AS \"check\", picture FROM overtaken WHERE work = ?1 AND login = ?2 AND ask = ?3",
        )
        .bind(&[work.into(), login.into(), id.into()])?
        .all()
        .await?
        .results::<Named>()?
        .into_iter()
        .collect())
}

/// How often what is left is read again when something was said of the same pictures between the
/// reading and the write, before the person is asked to look again.
const TRIES: usize = 3;

/// Takes what `login` said of run `run`: what came of it, and the sayings refused.
async fn take(
    env: &Env,
    db: &D1Database,
    run: &RunRow,
    login: &str,
    ask: &said::Ask,
) -> Result<(Said, Vec<Refused>), Refusal> {
    let named = ask
        .said
        .iter()
        .map(|s| (s.check.as_str(), s.picture.as_str()));
    let pictures = Pictures::read(db, run, named).await?;
    let yours = pictures.yours(db, &run.work, login, ask).await?;
    let at = now() as f64;
    // Read only once the room says there is something: an ask is hardly ever overtaken.
    let mut later = BTreeSet::new();
    for _ in 0..TRIES {
        let open = work::notes_now(db, &run.work).await?;
        let left = if ask.rest {
            Some(Left::read(db, run, login, ask).await?)
        } else {
            None
        };
        let (mut taken, mut refused) = (Vec::new(), Vec::new());
        let mut on = Vec::new();
        // The notes as each saying finds them: one before it in this ask may have settled some.
        let mut standing = open.clone();
        for (place, saying) in ask.said.iter().enumerate() {
            let named = Named {
                check: saying.check.clone(),
                picture: saying.picture.clone(),
            };
            if later.contains(&named) {
                let error = format!(
                    "you said something else of {} of `{}` since",
                    named.picture, named.check
                );
                refused.push(Refused { at: place, error });
                continue;
            }
            let fits = pictures
                .now(saying, ask.rest, &yours)
                .and_then(|key| match &left {
                    Some(left) => left.waits(saying, &key, &open).map(|()| key),
                    None if saying.say == Say::LooksRight
                        && saying.unseen(&standing, login).is_some() =>
                    {
                        Err(format!(
                            "a note on {} of `{}` is new or has other words since you looked; read it first",
                            saying.picture, saying.check
                        ))
                    }
                    None => Ok(key),
                });
            match fits {
                Err(error) => refused.push(Refused { at: place, error }),
                Ok(key) => {
                    on.push(Showing {
                        check: &saying.check,
                        picture: &saying.picture,
                        key: key.clone(),
                        read: left.is_none()
                            && saying.say == Say::LooksRight
                            && saying.notes.is_some(),
                    });
                    if saying.say == Say::LooksRight {
                        fearlezz_proof::notes::looked_right(
                            &mut standing,
                            &saying.check,
                            &saying.picture,
                        );
                    }
                    match saying.say {
                        Say::LooksRight => taken.push(Taken::Right(Verdict {
                            check: saying.check.clone(),
                            picture: saying.picture.clone(),
                            key,
                            by: login.to_owned(),
                            at,
                            run: run.id.clone(),
                            head: run.head.clone(),
                        })),
                        Say::TakeBack if ask.rest => taken.push(Taken::Own(Undone {
                            check: named.check,
                            picture: named.picture,
                            key,
                            by: login.to_owned(),
                        })),
                        Say::TakeBack if saying.mine => {
                            // Each verdict it is known to take back by its content too, for a page
                            // opened before one could take back all of their own.
                            let known = yours.get(&named).into_iter().flatten();
                            taken.extend(known.cloned().map(Taken::Own));
                            taken.push(Taken::Mine(Mine {
                                check: named.check,
                                picture: named.picture,
                                by: login.to_owned(),
                            }));
                        }
                        Say::TakeBack => match yours.get(&named) {
                            Some(own) => taken.extend(own.iter().cloned().map(Taken::Own)),
                            None => taken.push(Taken::Back(named)),
                        },
                    }
                }
            }
        }
        let read = on.iter().any(|shows| shows.read);
        let noted = NoteRead::on(&open, &on);
        let said = Said::of(taken, open);
        if said.is_empty() {
            return Ok((said, refused));
        }
        let mut statements = statements(&run.work, login, &said)?;
        if !ask.after.is_empty() {
            let named: Vec<Named> = ask
                .said
                .iter()
                .map(|s| Named {
                    check: s.check.clone(),
                    picture: s.picture.clone(),
                })
                .collect();
            statements.extend(overtake(&run.work, login, &ask.after, &named)?);
        }
        let write = Write {
            statements,
            event: Some(Event::work(said.clone().change())),
            wake: None,
            derive: Derive::Review,
        };
        if left.is_none() && ask.id.is_none() && !read {
            room::write(env, &run.work, &write).await?;
            return Ok((said, refused));
        }
        // Asked in the room, so neither a note, a verdict, a push nor a later word comes between.
        let only = still(run, login, ask.id.as_deref(), left.as_ref(), &on, &noted)?;
        if room::write_if(env, &run.work, only, &write).await? {
            return Ok((said, refused));
        }
        if let Some(id) = &ask.id {
            later = overtaken(db, &run.work, login, id).await?;
        }
    }
    Err(Refusal::new(
        409,
        "others said something of these pictures just now; look at what is left again",
    ))
}

/// A picture something is said of, and what it shows.
#[derive(Serialize)]
struct Showing<'a> {
    check: &'a str,
    picture: &'a str,
    key: String,
    /// Whether it is said to look right by a person who read the notes on it.
    read: bool,
}

/// An open note on a picture whose notes the person read, as it was when what they said was held
/// against it.
#[derive(Serialize)]
struct NoteRead {
    id: String,
    words: String,
    also: Option<String>,
}

impl NoteRead {
    /// Those of `open` on a picture of `on` whose notes were read.
    fn on(open: &[Note], on: &[Showing<'_>]) -> Vec<NoteRead> {
        let read = |note: &&Note| on.iter().any(|s| s.read && note.on(s.check, s.picture));
        open.iter()
            .filter(read)
            .map(|note| NoteRead {
                id: note.id.clone(),
                words: note.words.clone(),
                also: notes::also_column(&note.also),
            })
            .collect()
    }
}

/// What stands of a work, as far as a looks right on all that is left of it, or taking that back,
/// asks.
struct Left<'a> {
    /// Who said each verdict of the work, by its check, picture and content.
    right: BTreeMap<(String, String, String), String>,
    /// Who takes a looks right on all that was left back, when that is what is said: only their
    /// own goes, on whatever head.
    back: Option<&'a str>,
}

impl<'a> Left<'a> {
    /// A looks right is refused once the work has a newer head than `run` proved: what waits there, nobody saw here.
    async fn read(
        db: &D1Database,
        run: &RunRow,
        login: &'a str,
        ask: &said::Ask,
    ) -> Result<Left<'a>, Refusal> {
        let taken_back = ask.said.iter().all(|s| s.say == Say::TakeBack);
        let back = taken_back.then_some(login);
        #[derive(Deserialize)]
        struct Row {
            check_id: String,
            picture: String,
            key: String,
            login: String,
        }
        let head = commit_of(db, &run.work).await?;
        if back.is_none() && head.is_some_and(|head| head != run.head) {
            return Err(Refusal::new(
                409,
                "a newer push came since you opened this; look at what is left of it",
            ));
        }
        let right = db
            .prepare("SELECT check_id, picture, key, login FROM verdicts WHERE work = ?1")
            .bind(&[run.work.as_str().into()])?
            .all()
            .await?
            .results::<Row>()?
            .into_iter()
            .map(|row| ((row.check_id, row.picture, row.key), row.login))
            .collect();
        Ok(Left { right, back })
    }

    /// Why `saying` does not fit its picture, which shows `key`: it is not among what is left, or
    /// another person's looks right is what would be taken back.
    fn waits(&self, saying: &Saying, key: &str, open: &[Note]) -> Result<(), String> {
        let Saying { check, picture, .. } = saying;
        let shown = (check.clone(), picture.clone(), key.to_owned());
        let by = self.right.get(&shown);
        if let Some(login) = self.back {
            return match by {
                Some(by) if by != login => Err(format!(
                    "{by} said {picture} of `{check}` looks right since"
                )),
                _ => Ok(()),
            };
        }
        if open.iter().any(|note| note.on(check, picture)) {
            return Err(format!("an open note is on {picture} of `{check}`"));
        }
        if by.is_some() {
            return Err(format!("{picture} of `{check}` looks right already"));
        }
        Ok(())
    }

    /// The condition under which what is said still fits the pictures it is on (`?3`): for a looks
    /// right no newer head, no open note on them and no verdict on what they show, and for one
    /// taken back no other person's verdict on that.
    fn holds(&self) -> &'static str {
        if self.back.is_some() {
            return "NOT EXISTS (SELECT 1 FROM json_each(?3) s JOIN verdicts v ON v.work = ?1 \
                 AND v.check_id = json_extract(s.value, '$.check') \
                 AND v.picture = json_extract(s.value, '$.picture') \
                 AND v.key = json_extract(s.value, '$.key') AND v.login <> ?4)";
        }
        "NOT EXISTS (SELECT 1 FROM works WHERE id = ?1 AND head <> ?2) \
         AND NOT EXISTS (SELECT 1 FROM notes n, json_each(?3) s WHERE n.work = ?1 AND n.state = 'open' \
         AND n.check_id = json_extract(s.value, '$.check') \
         AND (n.picture = json_extract(s.value, '$.picture') \
         OR EXISTS (SELECT 1 FROM json_each(n.also) a WHERE a.value = json_extract(s.value, '$.picture')))) \
         AND NOT EXISTS (SELECT 1 FROM json_each(?3) s JOIN verdicts v ON v.work = ?1 \
         AND v.check_id = json_extract(s.value, '$.check') \
         AND v.picture = json_extract(s.value, '$.picture') \
         AND v.key = json_extract(s.value, '$.key'))"
    }
}

/// The query that answers a row while what `login` says in ask `id` still fits each picture `on`:
/// they said nothing of it after that ask, `left` holds, and where the notes were read, those open
/// are among `noted` as they were.
fn still(
    run: &RunRow,
    login: &str,
    id: Option<&str>,
    left: Option<&Left<'_>>,
    on: &[Showing<'_>],
    noted: &[NoteRead],
) -> Result<Statement, Refusal> {
    let holds = left.map_or("true", Left::holds);
    Ok(Statement::new(
        format!(
            "SELECT 1 WHERE NOT EXISTS (SELECT 1 FROM overtaken o JOIN json_each(?3) s \
             ON o.check_id = json_extract(s.value, '$.check') AND o.picture = json_extract(s.value, '$.picture') \
             WHERE o.work = ?1 AND o.login = ?4 AND o.ask = ?5) \
             AND NOT EXISTS (SELECT 1 FROM notes n JOIN json_each(?3) s \
             ON json_extract(s.value, '$.read') AND n.check_id = json_extract(s.value, '$.check') \
             AND (n.picture = json_extract(s.value, '$.picture') \
             OR EXISTS (SELECT 1 FROM json_each(n.also) a WHERE a.value = json_extract(s.value, '$.picture'))) \
             WHERE n.work = ?1 AND n.state = 'open' \
             AND NOT EXISTS (SELECT 1 FROM json_each(?6) r WHERE json_extract(r.value, '$.id') = n.id \
             AND json_extract(r.value, '$.words') = n.words AND json_extract(r.value, '$.also') IS n.also)) \
             AND {holds}"
        ),
        [
            run.work.as_str().into(),
            run.head.as_str().into(),
            serde_json::to_string(on)?.into(),
            login.into(),
            id.into(),
            serde_json::to_string(noted)?.into(),
        ],
    ))
}

/// What `said` by `login` writes on work `work`: the same few statements however many pictures it
/// is of, and one per note that lets go of some.
fn statements(work: &str, login: &str, said: &Said) -> Result<Vec<Statement>, Refusal> {
    let mut statements = Vec::new();
    if !said.withdrawn.is_empty() {
        let withdrawn = serde_json::to_string(&said.withdrawn)?;
        statements.push(Statement::new(
            "DELETE FROM verdicts WHERE work = ?1 AND (check_id, picture) IN \
             (SELECT json_extract(s.value, '$.check'), json_extract(s.value, '$.picture') FROM json_each(?2) s)",
            [work.into(), withdrawn.as_str().into()],
        ));
        statements.push(early::take_back_all(work, &withdrawn));
    }
    if !said.undone.is_empty() {
        statements.push(Statement::new(
            "DELETE FROM verdicts WHERE work = ?1 AND login = ?2 AND (check_id, picture, key) IN \
             (SELECT json_extract(s.value, '$.check'), json_extract(s.value, '$.picture'), \
             json_extract(s.value, '$.key') FROM json_each(?3) s)",
            [
                work.into(),
                login.into(),
                serde_json::to_string(&said.undone)?.into(),
            ],
        ));
    }
    if !said.mine.is_empty() {
        // Whatever stands as it is written: a verdict another person gave in its place is theirs.
        let mine = serde_json::to_string(&said.mine)?;
        statements.push(Statement::new(
            "DELETE FROM verdicts WHERE work = ?1 AND login = ?2 AND (check_id, picture) IN \
             (SELECT json_extract(s.value, '$.check'), json_extract(s.value, '$.picture') FROM json_each(?3) s)",
            [work.into(), login.into(), mine.as_str().into()],
        ));
        statements.push(early::take_back_mine(work, login, &mine));
    }
    if !said.verdicts.is_empty() {
        statements.push(Statement::new(
            // `WHERE true` tells SQLite the `ON` after it is no join's.
            "INSERT INTO verdicts (work, check_id, picture, key, login, at, run, head) \
             SELECT ?1, json_extract(s.value, '$.check'), json_extract(s.value, '$.picture'), \
             json_extract(s.value, '$.key'), json_extract(s.value, '$.by'), json_extract(s.value, '$.at'), \
             json_extract(s.value, '$.run'), json_extract(s.value, '$.head') FROM json_each(?2) s WHERE true \
             ON CONFLICT (work, check_id, picture, key) DO UPDATE SET login = excluded.login, at = excluded.at, run = excluded.run, head = excluded.head",
            [work.into(), serde_json::to_string(&said.verdicts)?.into()],
        ));
    }
    if !said.resolved.is_empty() {
        let ids: Vec<&str> = said.resolved.iter().map(|note| note.id.as_str()).collect();
        statements.push(Statement::new(
            "UPDATE notes SET state = 'resolved', resolved_by = ?1 WHERE state = 'open' \
             AND id IN (SELECT s.value FROM json_each(?2) s)",
            [login.into(), serde_json::to_string(&ids)?.into()],
        ));
    }
    statements.extend(said.narrowed.iter().map(|note| {
        Statement::new(
            "UPDATE notes SET also = ?2 WHERE id = ?1 AND state = 'open'",
            [
                note.id.as_str().into(),
                notes::also_column(&note.also).into(),
            ],
        )
    }));
    Ok(statements)
}

/// The pictures of a run something is said of, with the files the host holds of them, read once
/// however many they are. The evidence that a film varies by itself is checked with them, so what
/// is said of one the host cannot tell of is refused.
struct Pictures {
    /// Each by its check and name: more than one where a look has the name twice.
    items: BTreeMap<(String, String), Vec<Item>>,
    held: work::Files,
    local: bool,
}

impl Pictures {
    async fn read<'a>(
        db: &D1Database,
        run: &RunRow,
        named: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Pictures, Refusal> {
        #[derive(Deserialize)]
        struct Row {
            id: String,
            look: String,
        }
        let named: BTreeSet<(&str, &str)> = named.into_iter().collect();
        let checks: BTreeSet<&str> = named.iter().map(|(check, _)| *check).collect();
        let rows: Vec<Row> = db
            .prepare(
                "SELECT id, look FROM checks WHERE run = ?1 AND look IS NOT NULL \
                 AND id IN (SELECT s.value FROM json_each(?2) s)",
            )
            .bind(&[
                run.id.as_str().into(),
                serde_json::to_string(&checks)?.into(),
            ])?
            .all()
            .await?
            .results()?;
        let mut looks = Vec::new();
        for row in rows {
            let mut look = read::<Look>(&row.look)?;
            look.items
                .retain(|item| named.contains(&(row.id.as_str(), item.name.as_str())));
            looks.push((row.id, look));
        }
        let held = work::held(db, &run.id, looks.iter().flat_map(|(_, l)| &l.items)).await?;
        let saved = Saved::of(db, &run.work, looks.iter().map(|(_, look)| look)).await?;
        let mut items: BTreeMap<(String, String), Vec<Item>> = BTreeMap::new();
        for (check, mut look) in looks {
            saved.check(&mut look, &held);
            for item in look.items {
                let of = (check.clone(), item.name.clone());
                items.entry(of).or_default().push(item);
            }
        }
        Ok(Pictures {
            items,
            held,
            local: run.local()?,
        })
    }

    /// The picture `picture` of check `check` and its content key, which a verdict is on: refused
    /// when the run has no such picture to look at, or not all its files yet.
    fn shown(&self, check: &str, picture: &str) -> Result<(&Item, String), Refusal> {
        self.which(check, picture, Item::to_look_at)
    }

    /// As [`Pictures::shown`], for a picture that is `of` the kind asked for.
    fn which(
        &self,
        check: &str,
        picture: &str,
        of: impl Fn(&Item) -> bool,
    ) -> Result<(&Item, String), Refusal> {
        let named = self.items.get(&(check.to_owned(), picture.to_owned()));
        let named = named.map_or(&[][..], Vec::as_slice);
        if named.len() > 1 && self.local {
            return Err(Refusal::new(
                409,
                format!(
                    "`{check}` has more than one picture named {picture} in this run, so which one you saw is not known"
                ),
            ));
        }
        let item = named.first().filter(|item| of(item)).ok_or_else(|| {
            Refusal::new(
                409,
                format!("no picture {picture} of `{check}` waits for a look in this run"),
            )
        })?;
        let key = review::key(item, |path| self.held.get(path).cloned())
            .ok_or_else(|| Refusal::new(409, "its pictures are not all in yet; wait for them"))?;
        Ok((item, key))
    }

    /// What the picture of `saying` shows, or why the saying does not fit it. On a film that varies
    /// by itself nobody says anything new, and a person takes back only `yours`.
    fn now(&self, saying: &Saying, rest: bool, yours: &Yours) -> Result<String, String> {
        let Saying { check, picture, .. } = saying;
        let back = saying.say == Say::TakeBack;
        // Only a picture a person looks at, or could have, is taken back.
        let of = |item: &Item| item.to_look_at() || (back && item.varies_by_itself());
        let (item, key) = self
            .which(check, picture, of)
            .map_err(|refusal| refusal.message)?;
        if !back && saying.key.as_ref().is_some_and(|saw| *saw != key) {
            return Err(format!(
                "{picture} of `{check}` shows something else than you saw; look at it again"
            ));
        }
        // All that was left, taken back, is of the person's own on any picture, as is their Undo of
        // what they said last, which changes nothing where nothing of theirs is left.
        if !back || rest || saying.mine {
            return Ok(key);
        }
        if !item.varies_by_itself() {
            // Taking back everyone's is not what they pressed.
            return if saying.own {
                Err(format!(
                    "{picture} of `{check}` no longer varies by itself, so taking back a looks right \
                     takes back everyone's: reload the page and look at it again"
                ))
            } else {
                Ok(key)
            };
        }
        let named = Named {
            check: check.clone(),
            picture: picture.clone(),
        };
        if yours.get(&named).is_none_or(Vec::is_empty) {
            return Err(format!(
                "{picture} of `{check}` varies by itself, so only a looks right of your own is yours \
                 to take back, and you gave none"
            ));
        }
        Ok(key)
    }

    /// The verdicts `login` gave on the pictures of which `ask` takes back only their own, a film that
    /// varies by itself or one said to be `mine`, on whatever content: an entry for each, also when
    /// there are none.
    async fn yours(
        &self,
        db: &D1Database,
        work: &str,
        login: &str,
        ask: &said::Ask,
    ) -> Result<Yours, Refusal> {
        let varies = |s: &&Saying| {
            self.which(&s.check, &s.picture, Item::varies_by_itself)
                .is_ok()
        };
        let mut yours: Yours = ask
            .said
            .iter()
            .filter(|s| s.say == Say::TakeBack && !ask.rest)
            .filter(|s| s.mine || varies(s))
            .map(|s| {
                let named = Named {
                    check: s.check.clone(),
                    picture: s.picture.clone(),
                };
                (named, Vec::new())
            })
            .collect();
        if yours.is_empty() {
            return Ok(yours);
        }
        let named: Vec<&Named> = yours.keys().collect();
        let given = db
            .prepare(
                "SELECT check_id AS \"check\", picture, key, login AS \"by\" FROM verdicts \
                 WHERE work = ?1 AND login = ?2 AND (check_id, picture) IN \
                 (SELECT json_extract(s.value, '$.check'), json_extract(s.value, '$.picture') FROM json_each(?3) s)",
            )
            .bind(&[
                work.into(),
                login.into(),
                serde_json::to_string(&named)?.into(),
            ])?
            .all()
            .await?
            .results::<Undone>()?;
        for own in given {
            let named = Named {
                check: own.check.clone(),
                picture: own.picture.clone(),
            };
            yours.entry(named).or_default().push(own);
        }
        Ok(yours)
    }
}

/// What the page showed the admin who accepts: the commit and everything it weakens.
#[derive(Deserialize)]
struct Shown {
    head: String,
    weakened: Vec<Weakening>,
}

/// A person's own verdicts on each picture of which they take back only their own.
type Yours = BTreeMap<Named, Vec<Undone>>;

/// `POST /api/v2/runs/<run>/accept`: an admin accepts exactly what a finished CI run's change
/// weakens at its head, which failed its proof job. The page says what it showed, and anything
/// else is refused: a review is of every live run of the head and may be older than this run, so
/// what was shown need not be what this run weakens. So is a run a newer CI run took the place of
/// (`review::word_of`): a page may be behind, and the accept would stand in for the newer one's.
/// And so is a run of a commit the work moved on from, whose job proves nothing now.
/// The host keeps it and runs that failed job
/// again as the app, so the job asks for the accept (`api::weakenings`) and passes with it: the
/// job stays the one gate. When GitHub does not run it again, the accept is kept and the answer
/// says to run the job again on GitHub.
pub(crate) async fn accept(mut req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    let person = access::speaker(&req, env, config, "accept a weakened proof").await?;
    let db = env.d1("DB")?;
    let viewer = Viewer::Person(&person);
    let run = run(env, config, &db, viewer, id).await?;
    reviewed(&run, "weakenings are accepted")?;
    access::can(env, config, viewer, Action::Accept, &run.repository).await?;
    let weakened = weakened(&db, &run).await?;
    let shown: Shown = req.json().await.map_err(|_not_shown| {
        Refusal::new(
            400,
            "send {\"head\", \"weakened\"} as the page showed them; load the page again to accept",
        )
    })?;
    if shown.head != run.head || !floor::same(&shown.weakened, &weakened) {
        return Err(Refusal::new(
            409,
            "this run weakens something else than was shown, so nothing was accepted; read what it weakens again, and push again when the page still shows the same",
        ));
    }
    let accept = accept_as(env, config, &run, weakened, &person.login).await?;
    Ok(Response::from_json(&json!({ "accept": accept }))?.with_status(201))
}

/// `login`, an admin, accepts `weakened`, what CI run `run` weakens at its head: kept in its
/// work's room, then the failed proof job runs again. `409`, nothing kept and nothing run, once the
/// work is at another commit or a newer CI run took its place, both asked again by the statement that
/// keeps it (`keep`). `502` when the accept is kept but GitHub did not run the job again.
async fn accept_as(
    env: &Env,
    config: &Config,
    run: &RunRow,
    weakened: Vec<Weakening>,
    login: &str,
) -> Result<review::Accept, Refusal> {
    let db = env.d1("DB")?;
    let accept = review::Accept {
        head: run.head.clone(),
        weakened,
        by: login.to_owned(),
        at: now() as f64,
    };
    // The accept is no event of its own: the review it moves is.
    let derive = Write {
        statements: Vec::new(),
        event: None,
        wake: None,
        derive: Derive::Review,
    };
    for _ in 0..ACCEPT_TRIES {
        // Read before the runs, so whatever changes after it keeps the write from holding.
        let standing = jobs::Standing::read(&db, &run.work, &run.head).await?;
        if commit_of(&db, &run.work).await?.as_ref() != Some(&run.head) {
            return Err(Refusal::new(
                409,
                "the work is at another commit now, so nothing was accepted; load the page again to see what waits there",
            ));
        }
        let of_head = work::of_head(&db, &run.work, &run.head).await?;
        let word = review::word_of(&run.id, &run.head, &of_head.runs, &of_head.actions.legs);
        let refused = match word {
            Word::Current => None,
            Word::Replaced => Some(
                "a newer CI run of this commit took this one's place, so nothing was accepted; once it is done, load the page again to see what it weakens, and push again when the page still shows the same",
            ),
            Word::Unclear => Some(
                "GitHub did not say which of two CI runs of this commit is newer, so nothing was accepted; push again for a new one, and let only one workflow prove a commit",
            ),
        };
        if let Some(why) = refused {
            return Err(Refusal::new(409, why));
        }
        let only = keep(&run.work, &accept, &standing)?;
        if room::write_if(env, &run.work, only, &derive).await? {
            rerun_or_say(config, run).await?;
            return Ok(accept);
        }
    }
    Err(Refusal::new(
        409,
        "the work or the CI runs of this commit kept changing, so nothing was accepted; try again",
    ))
}

/// How often an accept is tried when a CI run of its head opens, ends or gets its job's name, or
/// the work moves to another commit, while it is asked.
const ACCEPT_TRIES: usize = 3;

/// What CI run `run` weakens at its head: `409` unless it is done with weakenings.
async fn weakened(db: &D1Database, run: &RunRow) -> Result<Vec<Weakening>, Refusal> {
    // Read with its state, as the done that wrote it left both.
    #[derive(Deserialize)]
    struct Closed {
        state: String,
        proof: Option<String>,
    }
    let closed: Option<Closed> = db
        .prepare("SELECT state, proof FROM runs WHERE id = ?1")
        .bind(&[run.id.as_str().into()])?
        .first(None)
        .await?;
    let closed = closed.ok_or_else(not_found)?;
    let proof = closed.proof.as_deref().map(read::<Proof>).transpose()?;
    proof
        .filter(|p| work::state(&closed.state) == RunState::Done && !p.weakened.is_empty())
        .map(|p| p.weakened)
        .ok_or_else(|| Refusal::new(409, "this run weakens nothing to accept"))
}

/// The one statement that keeps `accept` of work `work`, over one kept before, and answers a row,
/// only while what `standing` read is still so and the work is still at that commit. One statement,
/// since a CI run that opens moves a work outside its room (`api::open`): between a check and a
/// write of its own the work could move on.
fn keep(
    work: &str,
    accept: &review::Accept,
    standing: &jobs::Standing,
) -> Result<Statement, Refusal> {
    Ok(Statement::new(
        format!(
            "INSERT INTO accepts (work, head, weakened, login, at) SELECT ?1, ?2, ?4, ?5, ?6 WHERE {} \
             ON CONFLICT (work, head) DO UPDATE SET weakened = excluded.weakened, login = excluded.login, at = excluded.at \
             RETURNING 1",
            jobs::Standing::still()
        ),
        [
            work.into(),
            accept.head.as_str().into(),
            standing.text().into(),
            serde_json::to_string(&accept.weakened)?.into(),
            accept.by.as_str().into(),
            accept.at.into(),
        ],
    ))
}

/// Runs the failed proof job of `run` again, or says to run it on GitHub: `502`, the accept
/// already kept.
async fn rerun_or_say(config: &Config, run: &RunRow) -> Result<(), Refusal> {
    if let Err(error) = rerun(config, run).await {
        worker::console_error!(
            "the proof job of {} did not run again: {error}",
            run.repository
        );
        return Err(Refusal::new(
            502,
            format!(
                "accepted, but GitHub did not run the proof job again ({error}); run it again on GitHub"
            ),
        ));
    }
    Ok(())
}

/// Runs the failed proof job of a CI run again, as the app: the one job of its workflow run's
/// attempt that is the run's own (`jobs::own`), when it failed. A leg of a split proof passes
/// and leaves what its change weakens to the gate, a job of its own that streams nothing, so
/// for one the workflow run's failed jobs run again, the gate among them.
async fn rerun(config: &Config, run: &RunRow) -> worker::Result<()> {
    let Source::Ci {
        job,
        run_id,
        run_attempt,
        runner_name,
        leg,
        ..
    } = run.source()?
    else {
        return Err(worker::Error::RustError("the run is not a CI run".into()));
    };
    let Some(token) = github::installation_token(config, &run.repository).await? else {
        return Err(worker::Error::RustError("the app is not installed".into()));
    };
    if leg.is_some() {
        return github::rerun_failed_jobs(&token, config, &run.repository, run_id).await;
    }
    let all = github::jobs(&token, config, &run.repository, run_id, run_attempt).await?;
    let on_runner: Vec<&github::ActionsJob> = all
        .iter()
        .filter(|j| j.runner.as_deref() == Some(runner_name.as_str()))
        .collect();
    let own = jobs::own(on_runner.iter().map(|j| j.name.as_str()), &job);
    let mine = on_runner
        .into_iter()
        .find(|j| Some(j.name.as_str()) == own && j.conclusion.as_deref() == Some("failure"))
        .ok_or_else(|| {
            worker::Error::RustError(format!(
                "no failed job {job} on {runner_name} in workflow run {run_id}"
            ))
        })?;
    github::rerun_job(&token, config, &run.repository, mine.id).await
}

/// `GET /api/v2/viewer/<owner>/<repo>`: who the page is shown to and what they may do there,
/// `{"login", "role": "admin" | "write" | "read"}`, or `{"login": null}` without a session.
pub async fn viewer(req: &Request, env: &Env, config: &Config, owner: &str, name: &str) -> Answer {
    let repo = crate::repo_key(owner, name);
    let person = session::read(req, env).await?;
    let read = Action::Read { work: None };
    access::can(env, config, Viewer::of(person.as_ref()), read, &repo).await?;
    let answer = match person {
        Some(person) => {
            let repository = format!("{owner}/{name}");
            let role = access::role(env, config, &person, &repository).await?;
            json!({"login": person.login, "role": role.word()})
        }
        None => json!({"login": null}),
    };
    Ok(Response::from_json(&answer)?)
}
